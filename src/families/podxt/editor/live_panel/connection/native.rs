use super::super::RECONNECTING;
use super::{ReadCommand, ReadUpdate, RunOnLink, transaction};
#[cfg(target_os = "linux")]
use super::{open_platform, with_owned_linux_link};
use crate::editor::detection;
use std::sync::atomic::{AtomicBool, Ordering};

pub(in super::super) fn with_platform_link<T>(
    device: &detection::DeviceKey,
    rig: &line6_devices::device_lock::DeviceLock,
    reply_pending: &AtomicBool,
    release_log: Option<&variax_workbench::session_log::Operation>,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    #[cfg(target_os = "linux")]
    {
        let _ = (rig, release_log);
        with_owned_linux_link(
            open_platform(device)?,
            reply_pending,
            run,
            line6_devices::transport::rawmidi::RawMidiLink::finish,
        )
    }
    #[cfg(target_os = "macos")]
    {
        with_verified_platform_link(device, rig, reply_pending, release_log, run)
    }
}

pub(in super::super) fn with_verified_platform_link<T>(
    device: &detection::DeviceKey,
    rig: &line6_devices::device_lock::DeviceLock,
    reply_pending: &AtomicBool,
    release_log: Option<&variax_workbench::session_log::Operation>,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    let (path, address) = device
        .attachment
        .usb_location()
        .ok_or("The verified PODxt Live USB attachment is no longer available.")?;
    #[cfg(target_os = "linux")]
    {
        let source = variax_workbench::device_probe::LinuxSysfs::new();
        if source.usb_device_address(path) != Some(address) {
            return Err("The PODxt Live USB attachment changed.".into());
        }
        with_platform_link(device, rig, reply_pending, release_log, run)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = reply_pending;
        let registry_id = device
            .attachment
            .usb_registry_id()
            .ok_or("The verified PODxt Live registry generation is unavailable.")?;
        variax_workbench::podxt_live::with_verified_workbench_link(
            rig,
            path,
            address,
            registry_id,
            release_log,
            run,
        )
    }
}

pub(in super::super) fn platform_read(
    device: &detection::DeviceKey,
    command: ReadCommand,
    stop: &AtomicBool,
    reply_pending: &AtomicBool,
    acquired: Option<&AtomicBool>,
    operation: &variax_workbench::session_log::Operation,
    mut publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    // The editor tuner borrows the armed receiver in the #413 dispatch.
    if command == ReadCommand::Tuner {
        return Err(RECONNECTING.into());
    }
    // Single diagnostic results become visible only once the owned port closes.
    // Sweeps already commit atomically, while Follow and the tuner stream.
    let defer = cfg!(target_os = "linux")
        && matches!(
            command,
            ReadCommand::Current | ReadCommand::Packs | ReadCommand::Globals
        );
    let mut captured = Vec::new();
    operation.observe_device(|| {
        transaction(
            command,
            stop,
            reply_pending,
            || {
                use line6_devices::device_lock::DeviceLock;
                match acquired {
                    Some(acquired) => {
                        DeviceLock::acquire_for_download(|| stop.load(Ordering::Acquire), acquired)
                    }
                    None => DeviceLock::acquire().map_err(|error| error.to_string()),
                }
            },
            |rig, run| {
                if acquired.is_some() {
                    with_verified_platform_link(device, rig, reply_pending, Some(operation), run)
                } else {
                    with_platform_link(device, rig, reply_pending, Some(operation), run)
                }
            },
            |update| {
                if defer {
                    captured.push(update);
                } else {
                    publish(update);
                }
            },
            Some(operation.clone()),
        )
    })?;
    captured.into_iter().for_each(publish);
    Ok(())
}
