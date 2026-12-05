//! The exact PODxt interrupt receiver and Variax companion share a yieldable
//! rig lease. Only these workers wait for native USB shutdown.
use super::{
    diagnostics,
    identity::{Job, Outcome},
    notice::PodxtSaveIngress,
    ordered::{Companion, Receiver, verify_receiver},
    variax_companion::Dispatch,
};
use line6_devices::{
    device_lock::{FollowDeviceLock, LockError},
    transport::usb::macos::{self, interrupt::PodxtInterruptLink},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use variax_workbench::hardware_gates::{Gate, run_if_unlocked};
use variax_workbench::session_log::{ConnectionOutcome, ConnectionReason, Operation};

pub(super) fn listen(
    job: &Job,
    cancel: &AtomicBool,
    ingress: &Arc<PodxtSaveIngress>,
    pending_reply: &AtomicBool,
    companion: &Dispatch,
    trace: &Operation,
) -> Outcome {
    let result = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::IdentityRequest, || {
            run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                Ok(listen_on(
                    job,
                    cancel,
                    ingress,
                    pending_reply,
                    companion,
                    trace,
                ))
            })
        })
    });
    match result {
        Ok(outcome) => outcome,
        Err(error) => Outcome::MacListenerUnavailable(error),
    }
}

fn listen_on(
    job: &Job,
    cancel: &AtomicBool,
    ingress: &Arc<PodxtSaveIngress>,
    pending_reply: &AtomicBool,
    companion: &Dispatch,
    trace: &Operation,
) -> Outcome {
    let (Some((path, address)), Some(registry_id)) = (
        job.attachment.usb_location(),
        job.attachment.usb_registry_id(),
    ) else {
        return Outcome::Notices(Vec::new());
    };
    let rig = match FollowDeviceLock::acquire_passive() {
        Ok(rig) => Arc::new(rig),
        Err(LockError::Busy | LockError::BusyHere) => return Outcome::Notices(Vec::new()),
        Err(error) => return Outcome::MacListenerUnavailable(format!("Rig lease: {error}.")),
    };
    let expected = macos::Attachment {
        path: path.into(),
        address,
    };
    let cancelled = || cancel.load(Ordering::Acquire);
    let yielding = diagnostics::listener_yield(trace, job, || rig.yield_requested());
    let link = PodxtInterruptLink::open_ready(Arc::clone(&rig), registry_id, &expected, || {
        if cancelled() || yielding() {
            return Err("PODxt USB receiver cancelled before opening.".into());
        }
        Ok(())
    });
    let mut link = match link {
        Ok(link) => link,
        Err(error) => {
            if error.contains(" Cleanup: ") {
                pending_reply.store(true, Ordering::Release);
                rig.cleanup_failed();
                eprintln!("Paired PODxt and Variax USB receiver: {error}");
                return Outcome::ListenerCleanupFailed;
            }
            if cancelled() || yielding() {
                return Outcome::Notices(Vec::new());
            }
            return Outcome::MacListenerUnavailable(format!("PODxt USB interface 0: {error}"));
        }
    };
    if let Err(error) = link.arm() {
        if let Err(cleanup) = finish(link) {
            pending_reply.store(true, Ordering::Release);
            rig.cleanup_failed();
            eprintln!("Paired PODxt and Variax USB receiver: {error} {cleanup}");
            return Outcome::ListenerCleanupFailed;
        }
        return Outcome::MacListenerUnavailable(error);
    }
    if let Err(error) = verify_receiver(&mut link, || cancelled() || yielding()) {
        if let Err(cleanup) = finish(link) {
            pending_reply.store(true, Ordering::Release);
            rig.cleanup_failed();
            eprintln!("PODxt USB receiver: {error} {cleanup}");
            return Outcome::ListenerCleanupFailed;
        }
        return if cancelled() || yielding() {
            Outcome::Notices(Vec::new())
        } else {
            Outcome::MacListenerUnavailable(error)
        };
    }
    let saves = ingress.begin();
    let receiver = Receiver {
        attachment: &job.attachment,
        dispatch: &ingress.ordered,
        saves: &saves,
        pending_reply,
    };
    let result = receiver.run_scoped(
        link,
        cancelled,
        yielding,
        || {
            macos::verify_ready_generation(registry_id, &expected).inspect_err(|_| {
                diagnostics::reason(
                    trace,
                    job,
                    ConnectionOutcome::Stale,
                    ConnectionReason::LeaseLost,
                );
            })
        },
        finish,
        Companion {
            serve: |cancelled: &dyn Fn() -> bool| {
                companion.serve(&job.attachment, rig.rig(), cancelled)
            },
            stop: || companion.stop(),
            presence: |notice| companion.observe_presence(notice),
        },
    );
    companion.checked_parent_release(&job.attachment, &result);
    if let Err(error) = result {
        rig.cleanup_failed();
        eprintln!("Paired PODxt and Variax USB receiver: {error}");
        Outcome::ListenerCleanupFailed
    } else {
        Outcome::Notices(Vec::new())
    }
}

fn finish(mut link: PodxtInterruptLink) -> Result<(), String> {
    let cancel = link.request_stop().err();
    let deadline = Instant::now() + Duration::from_millis(400);
    while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
        match link.poll(wait.min(Duration::from_millis(20))) {
            macos::interrupt::Ingress::Packet(_) | macos::interrupt::Ingress::Stopped => break,
            macos::interrupt::Ingress::Deadline => {}
            // Failed waits are distinct from terminal completions. Continue
            // with a bounded budget until the callback returns ownership.
            macos::interrupt::Ingress::Gap {
                reason: macos::interrupt::Gap::Wait(_),
                ..
            } => {
                std::thread::sleep(Duration::from_millis(4));
            }
            macos::interrupt::Ingress::Gap { .. } => break,
        }
    }
    match (link.finish_or_quarantine(), cancel) {
        (Ok(()), _) => Ok(()),
        (Err(error), None) => Err(error),
        (Err(error), Some(cancel)) => Err(format!("{cancel} {error}")),
    }
}
