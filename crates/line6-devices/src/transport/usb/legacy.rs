//! Legacy driver-detaching Variax USB control.

#[cfg(not(target_os = "macos"))]
use super::{VARIAX_VIA_PODXT_LIVE as USB, enumerate_devices, open_device_handle, with_attachment};
use crate::{device_lock::DeviceLock, session::RouteClass};

/// Legacy control does not select an exact macOS registry generation.
pub const VARIAX_OPEN_AVAILABLE: bool = !cfg!(target_os = "macos");

/// Route recorded when the legacy opener is attempted.
pub const VARIAX_ROUTE: RouteClass = if VARIAX_OPEN_AVAILABLE {
    RouteClass::LinuxVariaxViaPodxtUsb
} else {
    RouteClass::MacVariaxViaPodxtUsb
};

#[cfg(target_os = "macos")]
pub fn open_variax_handle(
    _: Option<(&DeviceLock, &str, u8)>,
) -> Result<rusb::DeviceHandle<rusb::GlobalContext>, String> {
    Err("The legacy USB session is unavailable on macOS.".into())
}

#[cfg(not(target_os = "macos"))]
pub fn open_variax_handle(
    expected: Option<(&DeviceLock, &str, u8)>,
) -> Result<rusb::DeviceHandle<rusb::GlobalContext>, String> {
    let open = |device: rusb::Device<rusb::GlobalContext>| {
        open_device_handle(&device, |e| {
            format!(
                "Cannot open PODxt Live USB control: {e}. USB device access permission may be required."
            )
        })
    };
    let handle = if let Some((rig, path, address)) = expected {
        with_attachment(rig, USB, path, address, open)?
    } else {
        let devices = enumerate_devices(|e| e.to_string())?;
        let matches: Vec<_> = devices
            .iter()
            .filter(|d| {
                d.device_descriptor()
                    .is_ok_and(|d| d.vendor_id() == USB.vendor && d.product_id() == USB.product)
            })
            .collect();
        if matches.len() != 1 {
            return Err(format!("expected one PODxt Live, found {}", matches.len()));
        }
        open(matches.into_iter().next().expect("one PODxt Live"))?
    };
    Ok(handle)
}
