use super::super::TraceOperation;
use super::{RunOnLink, checked_release, run_owned_link, verified_usb_location};
use crate::editor::detection;
use line6_devices::{
    device_lock::DeviceLock,
    transport::usb::{
        UsbInterfaceLink,
        podxt_windows::{self, Attachment, Interface},
    },
};
use std::sync::atomic::{AtomicBool, Ordering};

pub(in super::super) fn open_platform<'rig>(
    device: &detection::DeviceKey,
    rig: &'rig DeviceLock,
    stopping: impl FnOnce() -> bool,
) -> Result<UsbInterfaceLink<&'rig DeviceLock>, String> {
    let (path, address) = verified_usb_location(device)?;
    let epoch = device
        .attachment
        .registry_id
        .ok_or("The verified PODxt Live attachment epoch is unavailable.")?;
    let attachment = Attachment {
        path: path.into(),
        address,
        epoch,
    };
    podxt_windows::open(rig, &attachment, Interface::PodxtMidi, || {
        if stopping() {
            Err("PODxt Live operation cancelled.".into())
        } else {
            Ok(())
        }
    })
}

pub(in super::super) fn with_platform_link<T>(
    device: &detection::DeviceKey,
    rig: &DeviceLock,
    reply_pending: &AtomicBool,
    log: Option<&TraceOperation>,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    let link = open_platform(device, rig, || reply_pending.load(Ordering::Acquire))?;
    let (result, release) = run_owned_link(link, reply_pending, run, |mut link| {
        checked_release(log, || link.finish())
    });
    match (result, release) {
        (result, Ok(())) => result,
        (Ok(_), Err(error)) => Err(format!("Device release failed: {error}")),
        (Err(error), Err(release)) => Err(format!("{error} Cleanup also failed: {release}")),
    }
}
