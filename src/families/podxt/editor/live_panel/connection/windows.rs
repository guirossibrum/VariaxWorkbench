use super::super::TraceOperation;
use super::{
    ReadCommand, ReadUpdate, RunOnLink, checked_release, podxt, read_with_publication,
    run_owned_link, verified_usb_location, with_session,
};
use crate::editor::detection;
use line6_devices::{
    device_lock::{DeviceLock, wait_for_edit_lock},
    session::RouteClass,
    transport::usb::{
        UsbInterfaceLink,
        podxt_windows::{self, Attachment, Interface},
    },
};
use std::sync::atomic::{AtomicBool, Ordering};

pub(in super::super) const SCOPED_ROUTE: RouteClass = RouteClass::WindowsPodxtUsb;

pub(in super::super) fn platform_read(
    device: &detection::DeviceKey,
    command: ReadCommand,
    stop: &AtomicBool,
    reply_pending: &AtomicBool,
    acquired: Option<&AtomicBool>,
    (operation, cleanup_failed): (&TraceOperation, &mut bool),
    publish: impl FnMut(ReadUpdate),
) -> Result<(), String> {
    let cancelled = || stop.load(Ordering::Acquire);
    let with_link = |rig: &DeviceLock, run: RunOnLink<'_, ()>| {
        let link = open_platform(device, rig, cancelled)?;
        let (result, release) = run_owned_link(link, reply_pending, run, |mut link| {
            checked_release(Some(operation), || link.finish())
        });
        *cleanup_failed = release.is_err();
        after_release(result, release)
    };
    match command {
        ReadCommand::Tuner => operation.observe_device(|| {
            with_session(
                cancelled,
                reply_pending,
                || wait_for_edit_lock(cancelled, DeviceLock::acquire, std::thread::sleep),
                with_link,
                variax_workbench::device_stream::PodxtEditorReadPolicy(command),
                Some(operation.clone()),
                |session| podxt::tuner_on_verified_session(session, cancelled, publish, |_| {}),
            )
        }),
        ReadCommand::Refresh { initial: false } => read_with_publication(
            command,
            (stop, reply_pending),
            || match acquired {
                Some(acquired) => DeviceLock::acquire_for_download(cancelled, acquired),
                None => DeviceLock::acquire().map_err(|error| error.to_string()),
            },
            with_link,
            operation,
            publish,
        ),
        _ => Err(variax_workbench::PODXT_LIVE_READS_UNAVAILABLE.into()),
    }
}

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
    after_release(result, release)
}

fn after_release<T>(result: Result<T, String>, release: Result<(), String>) -> Result<T, String> {
    match (result, release) {
        (result, Ok(())) => result,
        (Ok(_), Err(error)) => Err(format!("Device release failed: {error}")),
        (Err(error), Err(release)) => Err(format!("{error} Cleanup also failed: {release}")),
    }
}
