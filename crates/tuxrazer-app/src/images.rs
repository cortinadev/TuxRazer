// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in product images: download each device's official image once, from
//! the URL the backend reports, and keep it in the user's cache.
//!
//! - No network access at all unless the user turned the preference on.
//! - Only `https://` URLs on `ALLOWED_IMAGE_HOSTS`; no redirects.
//! - At most `MAX_IMAGE_BYTES`, within `FETCH_TIMEOUT`, and only PNG, JPEG or
//!   WebP, checked by `Content-Type` *and* magic bytes.
//! - Cache: `$XDG_CACHE_HOME/tuxrazer/images/<sha256(url)>.<ext>`.
//! - Preference: `$XDG_CONFIG_HOME/tuxrazer/images.json`.
//!
//! Images reach the webview as `data:` URIs: the CSP already allows
//! `img-src data:`, so neither an external host nor the asset protocol (and
//! a filesystem scope for it) has to be opened up.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tuxrazer_core::images::{
    DeviceImage, ImageFormat, ImagePrefs, MAX_IMAGE_BYTES, check_image, validate_image_url,
};
use tuxrazer_core::validate::validate_device_id;
use tuxrazer_core::{DeviceProvider, ErrorKind, TuxError, TuxResult};

/// Whole-request bound for one image download.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(15);

/// A raw HTTP response body and its `Content-Type`.
pub struct Fetched {
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// Blocking HTTP GET; swapped for a fake in tests.
pub trait Fetcher: Send + Sync + 'static {
    fn get(&self, url: &str) -> Result<Fetched, String>;
}

/// The real fetcher: ureq over rustls (ring), Mozilla roots, https only, no
/// redirects, a generic User-Agent and no other optional headers.
pub struct UreqFetcher {
    agent: ureq::Agent,
}

impl Default for UreqFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl UreqFetcher {
    // rustls deprecates its ring provider (no post-quantum key exchange).
    // The default, aws-lc-rs, carries the OpenSSL licence, which does not mix
    // with GPL-3.0; a public product picture needs no post-quantum secrecy.
    #[allow(deprecated)]
    pub fn new() -> Self {
        use ureq::config::AutoHeaderValue;
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::WebPki)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(true)
            .timeout_global(Some(FETCH_TIMEOUT))
            .user_agent(format!("TuxRazer/{}", env!("CARGO_PKG_VERSION")))
            .accept(AutoHeaderValue::None)
            .accept_encoding(AutoHeaderValue::None)
            .build()
            .new_agent();
        Self { agent }
    }
}

impl Fetcher for UreqFetcher {
    fn get(&self, url: &str) -> Result<Fetched, String> {
        let mut resp = self.agent.get(url).call().map_err(|e| e.to_string())?;
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = resp
            .body_mut()
            .with_config()
            .limit(MAX_IMAGE_BYTES as u64)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        Ok(Fetched { content_type, body })
    }
}

/// On-disk preference (`images.json`). A missing file means "not asked yet".
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrefsFile {
    schema_version: u32,
    enabled: bool,
}

pub struct ImageService {
    prefs_path: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
    fetcher: Arc<dyn Fetcher>,
    /// URLs whose download failed this session: not retried until restart
    /// or until the preference is turned on again.
    failed: Mutex<HashSet<String>>,
    /// One download at a time (the header and the Buttons diagram may ask
    /// for the same image at once).
    fetching: tokio::sync::Mutex<()>,
}

impl ImageService {
    pub fn new(
        prefs_path: Option<PathBuf>,
        cache_dir: Option<PathBuf>,
        fetcher: Arc<dyn Fetcher>,
    ) -> Self {
        Self {
            prefs_path,
            cache_dir,
            fetcher,
            failed: Mutex::new(HashSet::new()),
            fetching: tokio::sync::Mutex::new(()),
        }
    }

    /// XDG config and cache locations, with the real fetcher.
    pub fn open_default() -> Self {
        Self::new(
            dirs::config_dir().map(|d| d.join("tuxrazer").join("images.json")),
            dirs::cache_dir().map(|d| d.join("tuxrazer").join("images")),
            Arc::new(UreqFetcher::new()),
        )
    }

    pub fn prefs(&self) -> ImagePrefs {
        let Some(path) = &self.prefs_path else {
            return ImagePrefs::default();
        };
        let Ok(text) = fs::read_to_string(path) else {
            return ImagePrefs::default();
        };
        match serde_json::from_str::<PrefsFile>(&text) {
            Ok(p) => ImagePrefs {
                enabled: p.enabled,
                asked: true,
            },
            Err(e) => {
                tracing::warn!("Ignoring {}: {e}", path.display());
                ImagePrefs::default()
            }
        }
    }

    pub fn set_prefs(&self, enabled: bool) -> TuxResult<ImagePrefs> {
        let path = self
            .prefs_path
            .as_ref()
            .ok_or_else(|| TuxError::new(ErrorKind::Io, "Cannot determine the config directory"))?;
        let json = serde_json::to_vec_pretty(&PrefsFile {
            schema_version: 1,
            enabled,
        })
        .map_err(|e| TuxError::new(ErrorKind::Internal, e.to_string()))?;
        write_atomic(path, &json).map_err(|e| {
            TuxError::new(ErrorKind::Io, "Cannot save the image preference")
                .with_detail(format!("{}: {e}", path.display()))
        })?;
        if enabled {
            self.failed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
        }
        Ok(self.prefs())
    }

    /// `<cache>/<sha256(url)>.<ext>`.
    pub fn cache_path(&self, url: &str, format: ImageFormat) -> Option<PathBuf> {
        let digest = Sha256::digest(url.as_bytes());
        let name: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        Some(
            self.cache_dir
                .as_ref()?
                .join(format!("{name}.{}", format.ext())),
        )
    }

    /// A cached image, re-checked (size and magic bytes) before use.
    fn read_cached(&self, url: &str) -> Option<(ImageFormat, Vec<u8>)> {
        ImageFormat::ALL.into_iter().find_map(|f| {
            let path = self.cache_path(url, f)?;
            let meta = fs::metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES as u64 {
                return None;
            }
            let bytes = fs::read(&path).ok()?;
            (ImageFormat::sniff(&bytes) == Some(f)).then_some((f, bytes))
        })
    }

    /// The image for `url`: from the cache, or downloaded once if the user
    /// allowed it. `src` is `None` while images are off or on failure.
    pub async fn image(&self, url: String) -> DeviceImage {
        let src = self.load(&url).await;
        DeviceImage { url, src }
    }

    async fn load(&self, url: &str) -> Option<String> {
        self.load_bytes(url)
            .await
            .map(|(f, bytes)| data_uri(f, &bytes))
    }

    /// The image bytes for `url`, under the same rules as `image`.
    pub async fn load_bytes(&self, url: &str) -> Option<(ImageFormat, Vec<u8>)> {
        if validate_image_url(url).is_err() || !self.prefs().enabled {
            return None;
        }
        if let Some((f, bytes)) = self.read_cached(url) {
            return Some((f, bytes));
        }
        let _guard = self.fetching.lock().await;
        if let Some((f, bytes)) = self.read_cached(url) {
            return Some((f, bytes));
        }
        if self
            .failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(url)
        {
            return None;
        }
        match self.download(url).await {
            Ok(found) => Some(found),
            Err(e) => {
                tracing::warn!("Product image not available: {e}");
                self.failed
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(url.to_owned());
                None
            }
        }
    }

    async fn download(&self, url: &str) -> Result<(ImageFormat, Vec<u8>), String> {
        let fetcher = self.fetcher.clone();
        let owned = url.to_owned();
        let fetched = tokio::task::spawn_blocking(move || fetcher.get(&owned))
            .await
            .map_err(|e| e.to_string())??;
        let format = check_image(fetched.content_type.as_deref(), &fetched.body)
            .map_err(|e| format!("{url}: {}", e.message))?;
        if let Some(path) = self.cache_path(url, format)
            && let Err(e) = write_atomic(&path, &fetched.body)
        {
            // Still shown this session; downloaded again next time.
            tracing::warn!("Cannot cache {}: {e}", path.display());
        }
        Ok((format, fetched.body))
    }

    /// The device's image, if the backend reports an allowed URL for it.
    pub async fn device_image(
        &self,
        provider: &dyn DeviceProvider,
        device_id: &str,
    ) -> TuxResult<Option<DeviceImage>> {
        match self.device_image_url(provider, device_id).await? {
            Some(url) => Ok(Some(self.image(url).await)),
            None => Ok(None),
        }
    }

    /// Like `device_image`, but the raw bytes, for UIs that decode images
    /// themselves. `None` while images are off, without a URL or on failure.
    pub async fn device_image_bytes(
        &self,
        provider: &dyn DeviceProvider,
        device_id: &str,
    ) -> TuxResult<Option<(ImageFormat, Vec<u8>)>> {
        match self.device_image_url(provider, device_id).await? {
            Some(url) => Ok(self.load_bytes(&url).await),
            None => Ok(None),
        }
    }

    /// The device's image URL if the backend reports an allowed one. Makes
    /// no network request.
    pub async fn device_image_url(
        &self,
        provider: &dyn DeviceProvider,
        device_id: &str,
    ) -> TuxResult<Option<String>> {
        validate_device_id(device_id)?;
        let Some(url) = provider.device_image_url(device_id).await? else {
            return Ok(None);
        };
        if let Err(e) = validate_image_url(&url) {
            tracing::warn!("Ignoring image URL for {device_id}: {}", e.message);
            return Ok(None);
        }
        Ok(Some(url))
    }
}

fn data_uri(format: ImageFormat, bytes: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{};base64,{b64}", format.mime())
}

/// Writes through a temporary file in the same directory, then renames.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| std::io::Error::other("no parent directory"))?;
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const URL: &str = "https://dl.razerzone.com/src2/0000/test-1-en-v1.png";
    /// A generated 1×1 transparent PNG (not a vendor image).
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60,
        0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0xA5, 0xF6, 0x45, 0x40, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    struct Fake {
        calls: AtomicUsize,
        reply: Box<dyn Fn() -> Result<Fetched, String> + Send + Sync>,
    }

    impl Fetcher for Fake {
        fn get(&self, url: &str) -> Result<Fetched, String> {
            assert!(validate_image_url(url).is_ok(), "fetched {url}");
            self.calls.fetch_add(1, Ordering::SeqCst);
            (self.reply)()
        }
    }

    fn png_reply() -> Result<Fetched, String> {
        Ok(Fetched {
            content_type: Some("image/png".into()),
            body: PNG.to_vec(),
        })
    }

    fn service(
        dir: &Path,
        reply: impl Fn() -> Result<Fetched, String> + Send + Sync + 'static,
    ) -> (ImageService, Arc<Fake>) {
        let fake = Arc::new(Fake {
            calls: AtomicUsize::new(0),
            reply: Box::new(reply),
        });
        let svc = ImageService::new(
            Some(dir.join("config").join("images.json")),
            Some(dir.join("cache").join("images")),
            fake.clone(),
        );
        (svc, fake)
    }

    #[tokio::test]
    async fn off_by_default_and_never_fetches() {
        let dir = tempfile::tempdir().unwrap();
        let (svc, fake) = service(dir.path(), png_reply);
        assert_eq!(svc.prefs(), ImagePrefs::default());
        let img = svc.image(URL.into()).await;
        assert_eq!(img.url, URL);
        assert_eq!(img.src, None);
        // "Not now" is remembered, still without network.
        let p = svc.set_prefs(false).unwrap();
        assert!(p.asked && !p.enabled);
        assert_eq!(svc.image(URL.into()).await.src, None);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn downloads_once_then_serves_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (svc, fake) = service(dir.path(), png_reply);
        assert!(svc.set_prefs(true).unwrap().enabled);
        let src = svc.image(URL.into()).await.src.unwrap();
        assert!(src.starts_with("data:image/png;base64,iVBORw0KGgo"));
        let cached = svc.cache_path(URL, ImageFormat::Png).unwrap();
        assert_eq!(fs::read(&cached).unwrap(), PNG);
        let name = cached.file_name().unwrap().to_str().unwrap();
        assert_eq!(name.len(), 64 + 4, "{name}");
        assert_eq!(svc.image(URL.into()).await.src.unwrap(), src);
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
        // Turned off: the cache is not shown either.
        svc.set_prefs(false).unwrap();
        assert_eq!(svc.image(URL.into()).await.src, None);
    }

    #[tokio::test]
    async fn rejects_bad_content_and_does_not_retry() {
        for reply in [
            || {
                Ok(Fetched {
                    content_type: Some("text/html".into()),
                    body: PNG.to_vec(),
                })
            },
            || {
                Ok(Fetched {
                    content_type: Some("image/png".into()),
                    body: b"<svg onload=alert(1)>".to_vec(),
                })
            },
            || {
                Ok(Fetched {
                    content_type: Some("image/jpeg".into()),
                    body: PNG.to_vec(),
                })
            },
            || Err("timed out".to_owned()),
        ] as [fn() -> Result<Fetched, String>; 4]
        {
            let dir = tempfile::tempdir().unwrap();
            let (svc, fake) = service(dir.path(), reply);
            svc.set_prefs(true).unwrap();
            assert_eq!(svc.image(URL.into()).await.src, None);
            assert_eq!(svc.image(URL.into()).await.src, None);
            assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
            assert!(
                !dir.path().join("cache/images").exists() || {
                    fs::read_dir(dir.path().join("cache/images"))
                        .unwrap()
                        .count()
                        == 0
                }
            );
            // Turning images on again allows one more try.
            svc.set_prefs(true).unwrap();
            assert_eq!(svc.image(URL.into()).await.src, None);
            assert_eq!(fake.calls.load(Ordering::SeqCst), 2);
        }
    }

    #[tokio::test]
    async fn refuses_urls_off_the_allowed_hosts() {
        let dir = tempfile::tempdir().unwrap();
        let (svc, fake) = service(dir.path(), png_reply);
        svc.set_prefs(true).unwrap();
        for url in [
            "https://example.com/a.png",
            "http://dl.razerzone.com/a.png",
            "https://dl.razerzone.com.example.com/a.png",
        ] {
            assert_eq!(svc.image(url.into()).await.src, None);
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn tampered_cache_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let (svc, fake) = service(dir.path(), png_reply);
        svc.set_prefs(true).unwrap();
        let path = svc.cache_path(URL, ImageFormat::Png).unwrap();
        write_atomic(&path, b"not an image").unwrap();
        assert!(svc.image(URL.into()).await.src.is_some());
        assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
        assert_eq!(fs::read(&path).unwrap(), PNG);
    }

    #[test]
    fn corrupt_prefs_file_means_off() {
        let dir = tempfile::tempdir().unwrap();
        let (svc, _) = service(dir.path(), png_reply);
        write_atomic(&dir.path().join("config/images.json"), b"{nope").unwrap();
        assert_eq!(svc.prefs(), ImagePrefs::default());
        assert_eq!(
            ImageService::new(None, None, Arc::new(UreqFetcher::new())).prefs(),
            ImagePrefs::default()
        );
    }

    #[tokio::test]
    async fn device_without_image_url() {
        let dir = tempfile::tempdir().unwrap();
        let (svc, _) = service(dir.path(), png_reply);
        let mock = tuxrazer_mock::MockProvider::new();
        let id = mock.list_devices().await.unwrap()[0].id.clone();
        assert_eq!(svc.device_image(&mock, &id).await.unwrap(), None);
        assert!(svc.device_image(&mock, "../x").await.is_err());
    }

    /// The one real download, run by hand: `cargo test -p tuxrazer --lib
    /// real_download -- --ignored`. Fetches the Cobra HyperSpeed image into
    /// a temporary directory.
    #[tokio::test]
    #[ignore = "network"]
    async fn real_download() {
        let dir = tempfile::tempdir().unwrap();
        let svc = ImageService::new(
            Some(dir.path().join("images.json")),
            Some(dir.path().join("cache")),
            Arc::new(UreqFetcher::new()),
        );
        svc.set_prefs(true).unwrap();
        let url = "https://dl.razerzone.com/src2/15141/15141-1-en-v1.png";
        let src = svc.image(url.into()).await.src.expect("downloaded");
        assert!(src.starts_with("data:image/png;base64,"));
        let len = fs::metadata(svc.cache_path(url, ImageFormat::Png).unwrap())
            .unwrap()
            .len();
        eprintln!("cached {len} bytes, data URI {} chars", src.len());
    }
}
