//! Native CLI routes for Windows through libusb and WinUSB.

use super::{DeviceLock, Failure, Link, Location, ProductProfile, Trace};

const NO_PODXT_ROUTE: &str = "This PODxt Live operation is unavailable on Windows.";

pub(super) fn attachment_present(location: &Location) -> Result<bool, String> {
    use line6_devices::transport::usb::podxt_windows;
    Ok(podxt_windows::attachments()?.iter().any(|found| {
        found.path == location.path
            && found.address == location.address
            && found.epoch == location.registry_id
    }))
}

pub(super) fn open_podxt_link<T>(
    rig: &DeviceLock,
    location: &Location,
    trace: &Trace,
    stopping: impl Fn() -> bool,
    read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    use super::{check_stop, open_failure};
    use line6_devices::transport::usb::podxt_windows::{self, Attachment};
    let expected = Attachment {
        path: location.path.clone(),
        address: location.address,
        epoch: location.registry_id,
    };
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
    _rig: &DeviceLock,
    _location: &Location,
    _profile: ProductProfile,
    _trace: &Trace,
    _stopping: impl Fn() -> bool,
    _read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    Err(Failure::refused(NO_PODXT_ROUTE))
}

pub(super) fn with_podxt_live<T>(
    _rig: &std::sync::Arc<DeviceLock>,
    _location: &Location,
    _trace: &Trace,
    _session: impl FnOnce(&super::super::workflow::podxt_live::LiveHandle) -> Result<T, Failure>,
) -> Result<T, Failure> {
    Err(Failure::refused(NO_PODXT_ROUTE))
}

/// Standalone Variax USB Interfaces that libusb can address through WinUSB,
/// while the Windows route switch is open.
#[cfg(not(feature = "test-support"))]
pub(in crate::cli_device) fn windows_inventory() -> Result<Vec<super::super::Bridge>, String> {
    use crate::hardware_gates::{Gate, run_if_unlocked, run_windows_variax_interface};
    use line6_devices::transport::usb::podxt_windows;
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

pub(in crate::cli_device) fn wait_for_string_volume_input(
    stopping: &dyn Fn() -> bool,
) -> Result<(), String> {
    use std::{
        io::{self, BufRead},
        sync::mpsc::{self, RecvTimeoutError},
        time::Duration,
    };

    if stopping() {
        return Ok(());
    }
    let (send, receive) = mpsc::channel();
    // The one-shot CLI can exit with stdin still blocked after Ctrl+C. The
    // thread reading stdin never owns the rig lease or performs device I/O.
    std::thread::Builder::new()
        .spawn(move || {
            let result = io::stdin().lock().fill_buf().map(|_| ());
            let _ = send.send(result);
        })
        .map_err(|error| format!("Cannot wait for String Volume Setup input: {error}"))?;
    while !stopping() {
        match receive.recv_timeout(Duration::from_millis(100)) {
            Ok(result) => {
                return result
                    .map_err(|error| format!("Cannot read String Volume Setup input: {error}"));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err("String Volume Setup input stopped.".into());
            }
        }
    }
    Ok(())
}
