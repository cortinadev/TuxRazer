// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer's own DPI cycling while a Cobra HyperSpeed's DPI button is in
//! driver mode (where its firmware no longer cycles DPI) and the applied
//! profile leaves DPI click unassigned, as MacRazer does.
//!
//! Reads the hidraw node of the interface that reports the button,
//! read-only (the uaccess ACL lets the logged-in user read it): HID input
//! report 4 lists the private keys held, and 0x52 appears when a short
//! press is released. Each new 0x52 advances to the next DPI stage through
//! the normal provider path.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::sync::broadcast;
use tuxrazer_core::validate::validate_change;
use tuxrazer_core::{
    DeviceEvent, DeviceProvider, DpiStages, ErrorKind, SettingChange, TuxError, TuxResult,
};
use tuxrazer_remap::devices::{PRIVATE_KEY_DPI_CLICK, REPORT_PRIVATE_KEYS};

#[cfg(any(target_arch = "mips", target_arch = "mips64"))]
const O_NONBLOCK: i32 = 0x80;
#[cfg(target_arch = "sparc64")]
const O_NONBLOCK: i32 = 0x4000;
#[cfg(not(any(target_arch = "mips", target_arch = "mips64", target_arch = "sparc64")))]
const O_NONBLOCK: i32 = 0o4000;

/// Turns successive private-key reports into DPI-click presses.
#[derive(Debug, Default)]
pub struct ClickTracker {
    held: bool,
}

impl ClickTracker {
    /// Whether `report` starts a DPI click: report 4 holding 0x52 when the
    /// previous one did not. Other reports change nothing.
    pub fn feed(&mut self, report: &[u8]) -> bool {
        let Some((&id, keys)) = report.split_first() else {
            return false;
        };
        if id != REPORT_PRIVATE_KEYS {
            return false;
        }
        let held = keys.contains(&PRIVATE_KEY_DPI_CLICK);
        let click = held && !self.held;
        self.held = held;
        click
    }
}

/// The stages with the next one active (after the last, the first).
/// `None` with fewer than two stages.
pub fn next_stage(s: &DpiStages) -> Option<DpiStages> {
    let n = u8::try_from(s.stages.len()).ok()?;
    if n < 2 {
        return None;
    }
    let active = if s.active == 0 || s.active > n {
        1
    } else {
        s.active % n + 1
    };
    Some(DpiStages {
        active,
        stages: s.stages.clone(),
    })
}

/// Advances `id` to its next DPI stage.
pub async fn cycle(provider: &dyn DeviceProvider, id: &str) -> TuxResult<()> {
    let state = provider.device_state(id).await?;
    let stages = state
        .dpi_stages
        .as_ref()
        .and_then(next_stage)
        .ok_or_else(|| {
            TuxError::new(
                ErrorKind::Unsupported,
                "This mouse has fewer than two DPI stages to cycle through",
            )
        })?;
    let device = provider
        .list_devices()
        .await?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| TuxError::new(ErrorKind::Disconnected, "The mouse is gone"))?;
    let change = SettingChange::DpiStages { stages };
    validate_change(&device.capabilities, &change)?;
    provider.apply(id, &change).await
}

/// A hidraw node (or, in tests, a FIFO) read without blocking a thread.
pub struct ReportReader {
    fd: AsyncFd<File>,
}

impl ReportReader {
    /// Opens `path` read-only. Must run inside a tokio runtime.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(path)?;
        // SAFETY: the `File` owns its descriptor, which stays open and
        // unchanged until the `AsyncFd` (which owns the `File`) is dropped.
        let fd = unsafe { AsyncFd::register_with_interest(file, Interest::READABLE) }?;
        Ok(Self { fd })
    }

    /// The next report; `None` at end of file.
    pub async fn next(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut buf = [0u8; 64];
        loop {
            let mut guard = self.fd.readable().await?;
            match guard.try_io(|inner| inner.get_ref().read(&mut buf)) {
                Ok(Ok(0)) => return Ok(None),
                Ok(Ok(n)) => return Ok(Some(buf[..n].to_vec())),
                Ok(Err(e)) => return Err(e),
                Err(_would_block) => continue,
            }
        }
    }
}

/// Why cycling stopped, shown with the device's remap state.
pub type Note = Arc<Mutex<Option<String>>>;

pub fn unreadable_note(path: &Path, e: &io::Error) -> String {
    format!(
        "TuxRazer cannot read the DPI button from {} ({e}), so it cannot cycle DPI stages on a \
         short press while this profile runs. Assign DPI click, or stop remapping to give the \
         button back to the mouse.",
        path.display()
    )
}

/// Reads reports until end of file or an error (e.g. the mouse went away,
/// which is then written to `note`), cycling DPI on every click and
/// sending the re-read state to `events`.
pub async fn run(
    mut reader: ReportReader,
    path: std::path::PathBuf,
    provider: Arc<dyn DeviceProvider>,
    id: String,
    note: Note,
    events: broadcast::Sender<DeviceEvent>,
) {
    let mut clicks = ClickTracker::default();
    loop {
        match reader.next().await {
            Ok(Some(report)) => {
                if !clicks.feed(&report) {
                    continue;
                }
                match cycle(provider.as_ref(), &id).await {
                    Ok(()) => {
                        if let Ok(state) = provider.device_state(&id).await {
                            let _ = events.send(DeviceEvent::StateChanged {
                                id: id.clone(),
                                state,
                            });
                        }
                    }
                    Err(e) => {
                        tracing::warn!("Cannot cycle the DPI stage of {id}: {}", e.message)
                    }
                }
            }
            Ok(None) => return,
            Err(e) => {
                tracing::warn!("Stopped watching the DPI button of {id}: {e}");
                *note.lock().unwrap_or_else(|p| p.into_inner()) = Some(unreadable_note(&path, &e));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tuxrazer_core::Dpi;

    fn report(keys: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; 16];
        r[0] = 0x04;
        r[1..=keys.len()].copy_from_slice(keys);
        r
    }

    #[test]
    fn clicks_are_edges_of_0x52_in_report_4() {
        let mut t = ClickTracker::default();
        assert!(t.feed(&report(&[0x52])));
        assert!(!t.feed(&report(&[0x52]))); // still held
        assert!(!t.feed(&report(&[])));
        assert!(!t.feed(&report(&[0xD2]))); // a hold is not a click
        assert!(t.feed(&report(&[0xD2, 0x52])));
        assert!(!t.feed(&report(&[])));
        let mut other = report(&[0x52]);
        other[0] = 0x05;
        assert!(!t.feed(&other));
        assert!(!t.feed(&[]));
    }

    fn stages(active: u8, n: u32) -> DpiStages {
        DpiStages {
            active,
            stages: (1..=n)
                .map(|i| Dpi {
                    x: i * 800,
                    y: i * 800,
                })
                .collect(),
        }
    }

    #[test]
    fn next_stage_wraps() {
        assert_eq!(next_stage(&stages(1, 3)).unwrap().active, 2);
        assert_eq!(next_stage(&stages(3, 3)).unwrap().active, 1);
        assert_eq!(next_stage(&stages(9, 3)).unwrap().active, 1);
        assert_eq!(next_stage(&stages(0, 3)).unwrap().active, 1);
        assert_eq!(next_stage(&stages(1, 1)), None);
        assert_eq!(
            next_stage(&stages(1, 3)).unwrap().stages,
            stages(1, 3).stages
        );
    }

    async fn active(p: &dyn DeviceProvider, id: &str) -> u8 {
        p.device_state(id).await.unwrap().dpi_stages.unwrap().active
    }

    async fn wait_active(p: &dyn DeviceProvider, id: &str, want: u8) {
        for _ in 0..200 {
            if active(p, id).await == want {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("DPI stage never became {want}");
    }

    /// A FIFO stands in for the hidraw node; the mock for OpenRazer.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn short_presses_on_the_node_cycle_the_stages() {
        use std::io::Write;
        use tuxrazer_mock::{MockProvider, fixtures::COBRA_ID};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hidraw9");
        let ok = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            eprintln!("SKIP: mkfifo not available");
            return;
        }
        // Read+write never blocks on a FIFO and keeps a writer open.
        let mut writer = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let reader = ReportReader::open(&path).unwrap();
        let mock = Arc::new(MockProvider::new());
        let provider: Arc<dyn DeviceProvider> = mock.clone();
        let st = provider
            .device_state(COBRA_ID)
            .await
            .unwrap()
            .dpi_stages
            .unwrap();
        let n = st.stages.len() as u8;
        assert!(n >= 2);
        let note: Note = Arc::default();
        let (events, mut rx) = broadcast::channel(16);
        let task = tokio::spawn(run(
            reader,
            path.clone(),
            provider.clone(),
            COBRA_ID.into(),
            note.clone(),
            events,
        ));
        let mut want = st.active;
        for _ in 0..n {
            writer.write_all(&report(&[0x52])).unwrap();
            want = want % n + 1;
            wait_active(provider.as_ref(), COBRA_ID, want).await;
            // Each cycle reports the new stage right away.
            let ev = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(&ev, DeviceEvent::StateChanged { id, state }
                if id == COBRA_ID && state.dpi_stages.as_ref().unwrap().active == want));
            writer.write_all(&report(&[])).unwrap();
            // A hold changes nothing.
            writer.write_all(&report(&[0xD2])).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            writer.write_all(&report(&[])).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            assert_eq!(active(provider.as_ref(), COBRA_ID).await, want);
        }
        assert_eq!(want, st.active, "wrapped around");
        assert!(rx.try_recv().is_err(), "holds sent nothing");
        drop(writer);
        tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(*note.lock().unwrap(), None);
    }

    #[tokio::test]
    async fn unreadable_node_is_reported() {
        let path = Path::new("/nonexistent/hidraw7");
        let e = ReportReader::open(path).err().unwrap();
        let note = unreadable_note(path, &e);
        assert!(note.contains("/nonexistent/hidraw7") && note.contains("DPI click"));
    }
}
