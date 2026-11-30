//! Bind a verified editor attachment to its native Variax library route.

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
use super::super::live_attachment::OpenFailure;
use super::{Attachment, DownloadRoute, RouteCapability};
use line6_devices::session::{LibraryRefreshMode, RouteClass};
#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
use line6_devices::{device_lock::DeviceLock, transport::usb::UsbInterfaceLink};

#[cfg(not(test))]
pub(super) use line6_devices::transport::usb::variax_editor::EDITOR_ROUTE;
#[cfg(test)]
pub(super) const EDITOR_ROUTE: RouteClass = RouteClass::LinuxVariaxViaPodxtUsb;

pub(super) fn capability(attachment: &Attachment, route: RouteClass) -> RouteCapability {
    let mode = route.capabilities().variax_library_refresh.ok_or(
        "Guitar download requires a native USB adapter. Open a saved library for offline editing.",
    )?;
    if mode == LibraryRefreshMode::VerifiedRegistryGeneration {
        attachment.key.attachment.usb_registry_id().ok_or(
            "Download needs a verified macOS USB attachment. Reconnect the PODxt Live and check the guitar again.",
        )?;
    }
    Ok(DownloadRoute {
        #[cfg(test)]
        download_on_connect: mode == LibraryRefreshMode::VerifiedAttachment,
    })
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
pub(super) fn open<'rig>(
    rig: &'rig DeviceLock,
    attachment: &Attachment,
    cancelled: &dyn Fn() -> bool,
) -> Result<UsbInterfaceLink<&'rig DeviceLock>, OpenFailure> {
    attachment.open_checked(rig, cancelled)
}
