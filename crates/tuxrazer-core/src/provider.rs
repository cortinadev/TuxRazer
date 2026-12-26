//! Backend provider contract. Owned by the lead; changes require review.
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::types::*;
use async_trait::async_trait;
use futures_core::stream::BoxStream;

/// A source of devices (OpenRazer over D-Bus, mock, later maybe direct HID).
///
/// Implementations must:
/// - never panic on backend failure; map errors to `TuxError`;
/// - report capabilities only from what the backend really exposes;
/// - not write to hardware unless `apply` is called (no implicit writes);
/// - assume `change` was already validated, but still reject out-of-range
///   values defensively.
#[async_trait]
pub trait DeviceProvider: Send + Sync {
    /// Short backend id, e.g. "openrazer" or "mock".
    fn name(&self) -> &'static str;

    async fn status(&self) -> BackendStatus;

    async fn list_devices(&self) -> TuxResult<Vec<Device>>;

    async fn device_state(&self, id: &str) -> TuxResult<DeviceState>;

    async fn apply(&self, id: &str, change: &SettingChange) -> TuxResult<()>;

    /// The device's official product image URL as the backend reports it
    /// (OpenRazer: `razer.device.misc.getDeviceImage`), or `None`. A local
    /// read only: callers decide whether to download it.
    async fn device_image_url(&self, _id: &str) -> TuxResult<Option<String>> {
        Ok(None)
    }

    /// Stream of hotplug / backend availability events. State polling
    /// (battery, DPI) is done by the app layer, not the provider.
    fn events(&self) -> BoxStream<'static, DeviceEvent>;
}
