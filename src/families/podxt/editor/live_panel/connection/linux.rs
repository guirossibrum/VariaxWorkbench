use super::super::TraceOperation;
use super::{Link, RunOnLink};
#[cfg(not(test))]
use crate::editor::detection;
#[cfg(not(test))]
use line6_devices::session::RouteClass;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

#[cfg(not(test))]
pub(in super::super) const SCOPED_ROUTE: RouteClass = RouteClass::LinuxPodxtRawMidi;

#[cfg(not(test))]
pub(in super::super) fn open_platform(
    device: &detection::DeviceKey,
) -> Result<line6_devices::transport::rawmidi::RawMidiLink, String> {
    use line6_devices::{
        family::podxt::transport::PODXT_LIVE_MIDI, transport::rawmidi::RawMidiLink,
    };
    use variax_workbench::device_probe::{LinuxSysfs, Recognition, recognise};

    let Recognition::Recognised {
        device: detected,
        sound_cards,
    } = recognise(&LinuxSysfs::new())
    else {
        return Err("The verified PODxt Live attachment is no longer available.".into());
    };
    if detected.sysfs_name != device.attachment.path {
        return Err("The PODxt Live attachment changed. Wait for automatic identity.".into());
    }
    let mut cards = sound_cards
        .iter()
        .filter(|card| card.id == PODXT_LIVE_MIDI.card_id);
    let (Some(card), None) = (cards.next(), cards.next()) else {
        return Err("The verified PODxt Live has no unique ALSA MIDI card.".into());
    };
    RawMidiLink::open_device(
        PODXT_LIVE_MIDI.device_node(card.index),
        PODXT_LIVE_MIDI.path,
    )
}

#[cfg(not(test))]
pub(in super::super) fn with_platform_link<T>(
    device: &detection::DeviceKey,
    _rig: &line6_devices::device_lock::DeviceLock,
    reply_pending: &AtomicBool,
    _release_log: Option<&TraceOperation>,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    with_owned_linux_link(
        open_platform(device)?,
        reply_pending,
        run,
        line6_devices::transport::rawmidi::RawMidiLink::finish,
    )
}

#[cfg(not(test))]
pub(in super::super) fn with_verified_platform_link<T>(
    device: &detection::DeviceKey,
    rig: &line6_devices::device_lock::DeviceLock,
    reply_pending: &AtomicBool,
    release_log: Option<&TraceOperation>,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    use variax_workbench::device_probe::LinuxSysfs;

    let (path, address) = super::verified_usb_location(device)?;
    let source = LinuxSysfs::new();
    if source.usb_device_address(path) != Some(address) {
        return Err("The PODxt Live USB attachment changed.".into());
    }
    with_platform_link(device, rig, reply_pending, release_log, run)
}

#[cfg(not(test))]
pub(in super::super) fn with_verified_platform_link_for_download<T>(
    device: &detection::DeviceKey,
    _rig: &line6_devices::device_lock::DeviceLock,
    reply_pending: &AtomicBool,
    release_log: Option<&TraceOperation>,
    cleanup_failed: &mut bool,
    run: RunOnLink<'_, T>,
) -> Result<T, String> {
    use variax_workbench::device_probe::LinuxSysfs;
    let (path, address) = super::verified_usb_location(device)?;
    if LinuxSysfs::new().usb_device_address(path) != Some(address) {
        return Err("The PODxt Live USB attachment changed.".into());
    }
    let (result, release) =
        run_owned_linux_link(open_platform(device)?, reply_pending, run, |link| {
            checked_release(release_log, || link.finish())
        });
    *cleanup_failed = release.is_err();
    match (result, release) {
        (result, Ok(())) => result,
        (Ok(_), Err(error)) => Err(format!("Device release failed: {error}")),
        (Err(error), Err(release)) => Err(format!("{error} Cleanup also failed: {release}")),
    }
}

pub(in super::super) fn with_owned_linux_link<L: Link, T, E: std::fmt::Display>(
    link: L,
    reply_pending: &AtomicBool,
    run: RunOnLink<'_, T>,
    finish: impl FnOnce(L) -> Result<(), E>,
) -> Result<T, String> {
    let (result, release) = run_owned_linux_link(link, reply_pending, run, finish);
    if let Err(release) = release {
        return Err(match result {
            Ok(_) => format!("Device release failed: {release}"),
            Err(error) => format!("{error} Cleanup also failed: {release}"),
        });
    }
    result
}

pub(in super::super) fn run_owned_linux_link<L: Link, T, E>(
    mut link: L,
    reply_pending: &AtomicBool,
    run: RunOnLink<'_, T>,
    finish: impl FnOnce(L) -> Result<(), E>,
) -> (Result<T, String>, Result<(), E>) {
    let result = run(&mut link);
    let release = finish(link);
    if release.is_err() {
        reply_pending.store(true, Ordering::Release);
    }
    (result, release)
}

pub(in super::super) fn checked_release<T>(
    log: Option<&TraceOperation>,
    finish: impl FnOnce() -> Result<(), T>,
) -> Result<(), T> {
    let started = Instant::now();
    let result = finish();
    if let Some(log) = log {
        log.checked_release(result.is_ok(), started.elapsed());
    }
    result
}
