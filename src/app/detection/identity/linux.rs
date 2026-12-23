//! ALSA and relayed USB discovery on the verified Linux attachment.

use super::super::{
    linux_guitar_watch::{LinuxGuitarWatch, needs_cleanup},
    notice::{PodxtSaveIngress, read_notices},
    ordered::Receiver,
    ordered_native,
    variax_companion::Dispatch,
};
use super::*;
use super::{TraceOperation, diagnostics};
use line6_devices::device_lock::{DeviceLock, FollowDeviceLock, LockError};
use line6_devices::transport::rawmidi::{RawMidiAttachment, ScopedRawMidiInput, ScopedRawMidiLink};
use line6_devices::transport::usb::{reattach_variax_driver, variax_driver_binding};
use line6_devices::{family::podxt::transport::PODXT_LIVE_MIDI, transport::rawmidi::RawMidiLink};
use std::time::Instant;
use variax_workbench::device_probe::{LinuxSysfs, Recognition, expected_driver_binding, recognise};
use variax_workbench::hardware_gates::{Gate, is_locked, run_if_unlocked};
use variax_workbench::identity_stage::{
    BRIDGE_VERSION, DiscoveryIdentity, GUITAR_VERSION, IdentifyError, IdentityFailure,
};
use variax_workbench::session_log::{ConnectionOutcome, ConnectionReason};
use variax_workbench::usb;

pub(super) fn identify(
    job: &Job,
    cancel: &AtomicBool,
    guitar: Option<&TraceOperation>,
    trace: &TraceOperation,
    publish: &mpsc::Sender<StartupReport>,
    launch_recovery: Option<&AtomicBool>,
) -> Outcome {
    if is_locked(Gate::OsDiscovery) {
        return unavailable("USB discovery is closed.");
    }
    if job.kind.is_linux_poll() {
        // A periodic identity check never asks another passive session
        // or an active editor operation to give up the rig.
        return match FollowDeviceLock::acquire_passive() {
            Ok(lease) => {
                if lease.yield_requested() {
                    return Outcome::Deferred;
                }
                let outcome = run_if_unlocked(Gate::OsDiscovery, || {
                    Ok(identify_guitar_on(lease.rig(), job, cancel, None))
                })
                .unwrap_or_else(unavailable);
                if job.kind != JobKind::PollLinuxBinding
                    && matches!(
                        &outcome,
                        Outcome::Finished {
                            guitar: Guitar::CleanupFailed | Guitar::DriverUnbound(_),
                            ..
                        }
                    )
                {
                    lease.cleanup_failed();
                }
                outcome
            }
            Err(LockError::Busy | LockError::BusyHere) => Outcome::Deferred,
            Err(error) => unavailable(error.to_string()),
        };
    }
    let rig = match DeviceLock::acquire() {
        Ok(rig) => rig,
        Err(LockError::Busy) => return Outcome::OtherProcessBusy,
        Err(LockError::BusyHere) => return Outcome::Deferred,
        Err(error) => return unavailable(error.to_string()),
    };
    run_if_unlocked(Gate::OsDiscovery, || {
        if job.kind == JobKind::Initial {
            Ok(identify_startup(
                Arc::new(rig),
                job,
                cancel,
                guitar,
                trace,
                publish,
                launch_recovery,
            ))
        } else {
            Ok(identify_guitar_on(&rig, job, cancel, guitar))
        }
    })
    .unwrap_or_else(unavailable)
}

pub(in crate::editor::detection) fn listen(
    job: &Job,
    cancel: &AtomicBool,
    verified: Option<&(Arc<PodxtSaveIngress>, Arc<AtomicBool>, Arc<Dispatch>)>,
    watch: Option<&LinuxGuitarWatch>,
    trace: &TraceOperation,
) -> Outcome {
    let mut cleanup_failed = false;
    let notices = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::IdentityRequest, || {
            run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                Ok(listen_on(
                    job,
                    cancel,
                    verified,
                    watch,
                    &mut cleanup_failed,
                    trace,
                ))
            })
        })
    })
    .ok()
    .flatten()
    .unwrap_or_default();
    if cleanup_failed {
        Outcome::ListenerCleanupFailed
    } else {
        Outcome::Notices(notices)
    }
}

fn listen_on(
    job: &Job,
    cancel: &AtomicBool,
    verified: Option<&(Arc<PodxtSaveIngress>, Arc<AtomicBool>, Arc<Dispatch>)>,
    watch: Option<&LinuxGuitarWatch>,
    cleanup_failed: &mut bool,
    trace: &TraceOperation,
) -> Option<Vec<Notice>> {
    if verified.is_some_and(|(ingress, _, _)| ingress.initial_refresh_decision()) {
        return None;
    }
    let rig = FollowDeviceLock::acquire_passive().ok()?;
    let (path, address) = job.attachment.usb_location()?;
    let cancelled = || cancel.load(Ordering::Relaxed);
    let listening = std::cell::Cell::new(false);
    let report_yield = diagnostics::listener_yield(trace, job, || rig.yield_requested());
    let yielding = || {
        let yielded = report_yield();
        if yielded
            && listening.get()
            && let Some((ingress, _, _)) = verified
        {
            ingress.receiver_gap_start(
                variax_workbench::session_log::PodxtSaveGapCause::ForegroundYield,
            );
        }
        yielded
    };
    let stopping = || cancelled() || yielding();
    if stopping() {
        return None;
    }
    let selected = match RawMidiAttachment::select_podxt_live(rig.rig(), path, address) {
        Ok(selected) => selected,
        Err(error) => {
            eprintln!("PODxt Variax presence: {error}");
            return None;
        }
    };
    if let Some((ingress, pending_reply, companion)) = verified
        && !pending_reply.load(Ordering::Acquire)
    {
        let gap_generation = ingress.receiver_gap_generation();
        let saves = ingress.begin();
        match ScopedRawMidiLink::open_attachment_borrowed(&selected, rig.rig(), stopping) {
            Ok(mut link) => {
                if let Err(error) =
                    super::super::ordered::verify_receiver(&mut link, &job.attachment, stopping)
                {
                    if let Err(release) = link.finish() {
                        pending_reply.store(true, Ordering::Release);
                        *cleanup_failed = true;
                        rig.cleanup_failed();
                        eprintln!("PODxt receiver: {error} {release}");
                    } else if !stopping() {
                        eprintln!("PODxt receiver: {error}");
                    }
                    return Some(Vec::new());
                }
                ingress.receiver_gap_end(gap_generation);
                listening.set(true);
                let receiver = Receiver {
                    attachment: &job.attachment,
                    dispatch: &ingress.ordered,
                    saves: &saves,
                    pending_reply,
                };
                let result = ordered_native::run(
                    receiver,
                    &rig,
                    link,
                    cancel,
                    || {
                        selected.revalidate(rig.rig()).inspect_err(|_| {
                            diagnostics::reason(
                                trace,
                                job,
                                ConnectionOutcome::Stale,
                                ConnectionReason::LeaseLost,
                            );
                        })
                    },
                    companion,
                    yielding,
                );
                ingress.receiver_gap_start(
                    variax_workbench::session_log::PodxtSaveGapCause::ListenerStopped,
                );
                if let Err(error) = result {
                    *cleanup_failed = true;
                    eprintln!("Paired PODxt and Variax receiver: {error}");
                }
                return Some(Vec::new());
            }
            Err(error) if error.cleanup.is_some() => {
                pending_reply.store(true, Ordering::Release);
                *cleanup_failed = true;
                rig.cleanup_failed();
                eprintln!("PODxt Variax presence: {error}");
                return None;
            }
            Err(_) if stopping() => return None,
            // Preserve passive presence even where only input can open.
            Err(_) => {}
        }
    }
    diagnostics::reason(
        trace,
        job,
        ConnectionOutcome::Observed,
        ConnectionReason::RawInputFallback,
    );
    let mut input =
        match ScopedRawMidiInput::open_attachment_borrowed(&selected, rig.rig(), stopping) {
            Ok(input) => input,
            Err(error) => {
                if error.cleanup.is_some() {
                    *cleanup_failed = true;
                    rig.cleanup_failed();
                }
                if error.cleanup.is_some() || !stopping() {
                    eprintln!("PODxt Variax presence: {error}");
                }
                return None;
            }
        };
    let saves = verified.map(|(ingress, _, _)| ingress.begin());
    let notices = read_notices(
        |wait| input.read(wait),
        || {
            if stopping() {
                return true;
            }
            let due = watch
                .and_then(LinuxGuitarWatch::deadline)
                .is_some_and(|deadline| Instant::now() >= deadline);
            if due {
                diagnostics::reason(
                    trace,
                    job,
                    ConnectionOutcome::Observed,
                    ConnectionReason::TimedCheck,
                );
            }
            due
        },
        |message| eprintln!("PODxt Variax presence: {message}"),
        saves
            .as_ref()
            .map(|listener| listener as &dyn line6_devices::midi::ReceiveObserver),
    );
    if let Some(saves) = saves {
        saves.gap();
    }
    if let Err(error) = input.finish() {
        *cleanup_failed = true;
        rig.cleanup_failed();
        eprintln!("PODxt Variax presence: {error}");
        return None;
    }
    Some(notices)
}

pub(in crate::editor::detection) fn identify_borrowed(
    rig: &DeviceLock,
    job: &Job,
    stop: &AtomicBool,
    cancelled: &dyn Fn() -> bool,
) -> Outcome {
    if cancelled() {
        return Outcome::Deferred;
    }
    let outcome = run_if_unlocked(Gate::OsDiscovery, || {
        Ok(identify_guitar_on(rig, job, stop, None))
    })
    .unwrap_or_else(unavailable);
    if cancelled() && (job.kind == JobKind::PollLinuxBinding || !needs_cleanup(&outcome)) {
        Outcome::Deferred
    } else {
        outcome
    }
}

fn identify_startup(
    rig: Arc<DeviceLock>,
    job: &Job,
    cancel: &AtomicBool,
    guitar: Option<&TraceOperation>,
    trace: &TraceOperation,
    publish: &mpsc::Sender<StartupReport>,
    launch_recovery: Option<&AtomicBool>,
) -> Outcome {
    if cancel.load(Ordering::Relaxed) {
        return unavailable("Identification cancelled.");
    }
    let Some((path, address)) = job.attachment.usb_location() else {
        return Outcome::Deferred;
    };
    let metadata = LinuxSysfs::new();
    let Recognition::Recognised {
        device,
        sound_cards,
    } = recognise(&metadata)
    else {
        return Outcome::Deferred;
    };
    if device.sysfs_name != path || metadata.usb_device_address(path) != Some(address) {
        return Outcome::Deferred;
    }
    let mut cards = sound_cards
        .iter()
        .filter(|card| card.id == PODXT_LIVE_MIDI.card_id);
    let (Some(card), None) = (cards.next(), cards.next()) else {
        // Cached USB presence can arrive before ALSA publishes the card.
        return Outcome::Deferred;
    };
    let result = run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
        Ok(super::pod::identify_and_release(
            cancel,
            trace,
            publish,
            Arc::clone(&rig),
            || {
                RawMidiLink::open_device_cancellable(
                    PODXT_LIVE_MIDI.device_node(card.index),
                    PODXT_LIVE_MIDI.path,
                    || cancel.load(Ordering::Relaxed),
                )
            },
            RawMidiLink::finish,
            std::time::Duration::from_secs(2),
        ))
    });
    match result {
        Ok(Ok(())) => {}
        Ok(Err(terminal)) => return terminal,
        Err(error) => return unavailable(format!("PODxt Live identity: {error}")),
    }

    if metadata.usb_device_address(path) != Some(address) {
        return Outcome::Deferred;
    }
    guitar_outcome(Some(BRIDGE_VERSION), guitar, || {
        identify_guitar(
            &rig,
            job.kind,
            (path, address),
            cancel,
            guitar,
            launch_recovery,
        )
    })
}

fn identify_guitar_on(
    rig: &DeviceLock,
    job: &Job,
    cancel: &AtomicBool,
    guitar: Option<&TraceOperation>,
) -> Outcome {
    if cancel.load(Ordering::Relaxed) {
        return unavailable("Identification cancelled.");
    }
    let Some((path, address)) = job.attachment.usb_location() else {
        return Outcome::Deferred;
    };
    if job.kind == JobKind::PollLinuxBinding {
        return check_guitar_binding(|| variax_driver_binding(path, address));
    }
    let metadata = LinuxSysfs::new();
    let Recognition::Recognised { device, .. } = recognise(&metadata) else {
        return Outcome::Deferred;
    };
    if device.sysfs_name != path || metadata.usb_device_address(path) != Some(address) {
        return Outcome::Deferred;
    }
    guitar_outcome(None, guitar, || {
        identify_guitar(rig, job.kind, (path, address), cancel, guitar, None)
    })
}

fn guitar_outcome(
    pod_firmware: Option<&'static str>,
    trace: Option<&TraceOperation>,
    verify: impl FnOnce() -> Guitar,
) -> Outcome {
    let guitar = match trace {
        Some(trace) => trace.observe_device(verify),
        None => verify(),
    };
    Outcome::Finished {
        pod_firmware,
        guitar,
    }
}

fn identify_guitar(
    rig: &DeviceLock,
    kind: JobKind,
    (path, address): (&str, u8),
    cancel: &AtomicBool,
    trace: Option<&TraceOperation>,
    launch_recovery: Option<&AtomicBool>,
) -> Guitar {
    if is_locked(Gate::IdentityRequest) {
        return Guitar::Unavailable("The guitar identity gate is closed.".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Guitar::Unavailable("Identification cancelled.".into());
    }
    let binding = || variax_driver_binding(path, address);
    with_guitar_driver(
        kind,
        launch_recovery,
        trace,
        binding,
        || {
            run_if_unlocked(Gate::IdentityRequest, || {
                reattach_variax_driver(rig, path, address, cancel)
            })
        },
        || verify_guitar(rig, (path, address), cancel),
    )
}

fn verify_guitar(rig: &DeviceLock, (path, address): (&str, u8), cancel: &AtomicBool) -> Guitar {
    use line6_devices::transport::usb::VariaxDriverBinding;

    let metadata = LinuxSysfs::new();
    let guitar_ready = matches!(recognise(&metadata), Recognition::Recognised { device, .. }
        if device.sysfs_name == path && expected_driver_binding(&device)
            && metadata.usb_device_address(path) == Some(address));
    if !guitar_ready {
        return Guitar::Unavailable("The expected guitar interface driver is unavailable.".into());
    }
    match usb::read_discovery_identity(rig, (path, address), cancel) {
        Ok(DiscoveryIdentity::Verified) => Guitar::Verified(GUITAR_VERSION),
        Ok(DiscoveryIdentity::Unverified(reply)) => Guitar::Unverified(reply),
        Err(IdentifyError::Locked) => {
            Guitar::Unavailable("The guitar identity gate is closed.".into())
        }
        Err(IdentifyError::Failed(stop)) if stop.cleanup.is_some() => {
            if matches!(
                variax_driver_binding(path, address),
                Ok(VariaxDriverBinding::Unbound)
            ) {
                Guitar::DriverUnbound("USB cleanup left the guitar interface driver unbound. Use Retry guitar connection to reattach it, or replug PODxt Live USB as a last resort.".into())
            } else {
                Guitar::CleanupFailed
            }
        }
        Err(IdentifyError::Failed(stop)) if stop.failure == IdentityFailure::TimedOut => {
            Guitar::Silent
        }
        Err(IdentifyError::Failed(stop)) => Guitar::Unavailable(stop.failure.sentence().into()),
    }
}

fn unavailable(reason: impl Into<String>) -> Outcome {
    Outcome::Finished {
        pod_firmware: None,
        guitar: Guitar::Unavailable(reason.into()),
    }
}
