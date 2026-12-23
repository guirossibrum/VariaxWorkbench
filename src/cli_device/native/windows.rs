//! Native CLI routes for Windows through libusb and WinUSB.

use super::{DeviceLock, Failure, Link, Location, ProductProfile, Trace};

use line6_devices::transport::usb::podxt_windows::{self, Attachment};

pub(super) fn attachment_present(location: &Location) -> Result<bool, String> {
    Ok(podxt_windows::attachments()?.iter().any(|found| {
        found.path == location.path
            && found.address == location.address
            && found.epoch == location.registry_id
    }))
}

fn podxt_attachment(location: &Location) -> Attachment {
    Attachment {
        path: location.path.clone(),
        address: location.address,
        epoch: location.registry_id,
    }
}

fn open_podxt_link<T>(
    rig: &DeviceLock,
    location: &Location,
    trace: &Trace,
    stopping: impl Fn() -> bool,
    read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    use super::{check_stop, open_failure};
    let expected = podxt_attachment(location);
    let link = podxt_windows::open(rig, &expected, podxt_windows::Interface::PodxtMidi, || {
        check_stop(&stopping)
    })
    .map_err(|error| open_failure(error, stopping()))?;
    super::super::workflow::checked_link(link, trace, read, |mut link| link.finish())
}

pub(super) fn open_status_link<T>(
    rig: &DeviceLock,
    location: &Location,
    profile: ProductProfile,
    trace: &Trace,
    stopping: impl Fn() -> bool,
    read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    if profile == ProductProfile::PodxtLive {
        return open_podxt_link(rig, location, trace, stopping, read);
    }
    use line6_devices::transport::usb::variax_editor;
    let link = variax_editor::open_checked(
        rig,
        &location.path,
        location.address,
        Some(location.registry_id),
        || super::check_stop(&stopping),
    )
    .map_err(|error| super::open_failure(error.message, stopping()))?;
    super::super::workflow::checked_link(link, trace, read, |mut link| link.finish())
}

pub(super) fn open_link<T>(
    rig: &DeviceLock,
    location: &Location,
    profile: ProductProfile,
    trace: &Trace,
    stopping: impl Fn() -> bool,
    read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    if profile != ProductProfile::PodxtLive {
        return Err(Failure::refused(
            "This operation is unavailable on Windows.",
        ));
    }
    open_podxt_link(rig, location, trace, stopping, read)
}

pub(super) fn with_podxt_live<T>(
    rig: &std::sync::Arc<DeviceLock>,
    location: &Location,
    trace: &Trace,
    session: impl FnOnce(&super::super::workflow::podxt_live::LiveHandle) -> Result<T, Failure>,
) -> Result<T, Failure> {
    use crate::{
        attachment_key::AttachmentKey,
        hardware_gates::{Gate, run_if_unlocked},
    };
    use line6_devices::attachment_key::AttachmentRoutes;
    use std::sync::atomic::Ordering;

    let stopping = || super::STOP.load(Ordering::Acquire);
    let expected = podxt_attachment(location);
    let route = podxt_windows::Interface::PodxtMidi.route_class();
    let attachment = AttachmentKey {
        path: expected.path.clone(),
        address: Some(expected.address),
        generation: expected.epoch,
        registry_id: Some(expected.epoch),
        standalone_variax: false,
        routes: AttachmentRoutes {
            podxt_identity: route,
            podxt_listener: route,
            ..AttachmentRoutes::default()
        },
    };
    super::super::workflow::podxt_live::with_link_factory(
        attachment,
        || {
            run_if_unlocked(Gate::CurrentSettingsRead, || {
                run_if_unlocked(Gate::OsDiscovery, || {
                    run_if_unlocked(Gate::IdentityRequest, || {
                        podxt_windows::open(
                            rig,
                            &expected,
                            podxt_windows::Interface::PodxtMidi,
                            || super::check_stop(&stopping),
                        )
                    })
                })
            })
            .map_err(|error| super::open_failure(error, stopping()))
        },
        trace,
        stopping,
        || {
            if attachment_present(location)? {
                Ok(())
            } else {
                Err("The PODxt Live attachment changed.".into())
            }
        },
        |mut link| link.finish(),
        session,
    )
}

/// Standalone Variax USB Interfaces that libusb can address through WinUSB,
/// while the Windows route switch is open.
#[cfg(not(feature = "test-support"))]
pub(in crate::cli_device) fn windows_inventory() -> Result<Vec<super::super::Bridge>, String> {
    use crate::hardware_gates::{Gate, run_if_unlocked, run_windows_variax_interface};
    let attachments = run_windows_variax_interface(|| {
        run_if_unlocked(
            Gate::OsDiscovery,
            line6_devices::transport::usb::variax_interface::attachments,
        )
    });
    let attachments = match attachments {
        Err(error) if podxt_windows::WINDOWS_PODXT_LIVE_USB_LOCKED => return Err(error),
        result => result.unwrap_or_default(),
    };
    let mut inventory: Vec<_> = attachments
        .into_iter()
        .filter_map(|attachment| {
            Some(super::super::Bridge {
                standalone_variax: true,
                id: attachment.path.clone(),
                location: Some(Location {
                    standalone_variax: true,
                    path: attachment.path,
                    address: attachment.address,
                    registry_id: attachment.registry_id?,
                }),
                detail: None,
            })
        })
        .collect();
    if !podxt_windows::WINDOWS_PODXT_LIVE_USB_LOCKED {
        let attachments = run_if_unlocked(Gate::OsDiscovery, podxt_windows::attachments)?;
        inventory.extend(
            attachments
                .into_iter()
                .map(|attachment| super::super::Bridge {
                    standalone_variax: false,
                    id: attachment.path.clone(),
                    location: Some(Location {
                        standalone_variax: false,
                        path: attachment.path,
                        address: attachment.address,
                        registry_id: attachment.epoch,
                    }),
                    detail: None,
                }),
        );
    }
    Ok(inventory)
}

/// Allow String Volume preview to restore RAM before the process exits on Ctrl+C.
pub(in crate::cli_device) struct StringVolumeCancellation;

unsafe extern "system" fn cancel_string_volume(event: u32) -> i32 {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT};

    if matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        super::STOP.store(true, std::sync::atomic::Ordering::Relaxed);
        1
    } else {
        0
    }
}

impl StringVolumeCancellation {
    pub(in crate::cli_device) fn install() -> Result<Self, String> {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

        // SAFETY: the handler has the system ABI and only updates an atomic.
        if unsafe { SetConsoleCtrlHandler(Some(cancel_string_volume), 1) } == 0 {
            return Err(format!(
                "Cannot install String Volume Setup cancellation: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self)
    }
}

impl Drop for StringVolumeCancellation {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

        // SAFETY: this unregisters the same process-lifetime function pointer.
        unsafe { SetConsoleCtrlHandler(Some(cancel_string_volume), 0) };
    }
}
