use super::super::RECONNECTING;
use super::{
    ReadCommand, ReadUpdate, read_with_publication, with_platform_link,
    with_verified_platform_link_for_download,
};
use crate::editor::detection;
use std::sync::atomic::{AtomicBool, Ordering};

pub(in super::super) fn platform_read(
    device: &detection::DeviceKey,
    command: ReadCommand,
    stop: &AtomicBool,
    reply_pending: &AtomicBool,
    acquired: Option<&AtomicBool>,
    (operation, cleanup_failed): (&variax_workbench::session_log::Operation, &mut bool),
    publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    // The editor tuner borrows the armed receiver in the #413 dispatch.
    if command == ReadCommand::Tuner {
        return Err(RECONNECTING.into());
    }
    read_with_publication(
        command,
        (stop, reply_pending),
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
                with_verified_platform_link_for_download(
                    device,
                    rig,
                    reply_pending,
                    Some(operation),
                    cleanup_failed,
                    run,
                )
            } else {
                with_platform_link(device, rig, reply_pending, Some(operation), run)
            }
        },
        operation,
        publish,
    )
}
