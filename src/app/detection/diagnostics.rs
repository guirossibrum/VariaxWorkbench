//! Typed evidence at the detector's scheduling and publication boundaries.
use super::{AttachmentKey, Guitar, Job, JobKind, Outcome};
use std::time::Instant;
use variax_workbench::session_log::{
    ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage, Endpoint, Operation,
    TimedCheckOutcome, TimedCheckPurpose,
};

pub(in crate::editor) fn route(key: &AttachmentKey, endpoint: Endpoint) -> ConnectionRoute {
    if key.standalone_variax {
        return if cfg!(windows) {
            ConnectionRoute::WindowsVariaxUsbInterface
        } else if key.usb_registry_id().is_some() {
            ConnectionRoute::MacVariaxUsbInterface
        } else {
            ConnectionRoute::LinuxVariaxUsbInterface
        };
    }
    match (key.usb_registry_id().is_some(), endpoint) {
        (true, Endpoint::Variax) => ConnectionRoute::MacVariaxViaPodxtUsb,
        (true, Endpoint::Podxt) => ConnectionRoute::MacUsbInterrupt,
        (false, Endpoint::Variax) => ConnectionRoute::LinuxVariaxViaPodxtUsb,
        (false, Endpoint::Podxt) => ConnectionRoute::LinuxPodxtRawMidi,
        _ => ConnectionRoute::Unspecified,
    }
}

pub(super) fn endpoint(job: &Job) -> Endpoint {
    if !job.attachment.standalone_variax && matches!(job.kind, JobKind::Initial | JobKind::Listen) {
        Endpoint::Podxt
    } else {
        Endpoint::Variax
    }
}

pub(super) fn record(trace: &Operation, job: &Job, outcome: ConnectionOutcome) {
    verification(trace, job, endpoint(job), outcome, None);
}

pub(super) fn reason(
    trace: &Operation,
    job: &Job,
    outcome: ConnectionOutcome,
    reason: ConnectionReason,
) {
    verification(trace, job, endpoint(job), outcome, Some(reason));
}

pub(super) fn started(trace: &Operation, job: &Job) {
    if job.kind.is_linux_poll() {
        reason(
            trace,
            job,
            ConnectionOutcome::Started,
            ConnectionReason::TimedCheck,
        );
    } else {
        record(trace, job, ConnectionOutcome::Started);
    }
}

pub(super) fn timed_purpose(job: &Job) -> Option<TimedCheckPurpose> {
    if !job.kind.is_linux_poll() || job.attachment.usb_registry_id().is_some() {
        return None;
    }
    Some(if job.kind == JobKind::PollLinuxBinding {
        TimedCheckPurpose::AttachmentPresence
    } else {
        TimedCheckPurpose::VariaxIdentity
    })
}

pub(super) fn timed_check(
    trace: &Operation,
    job: &Job,
    cancelled: impl Fn() -> bool,
    run: impl FnOnce() -> Outcome,
) -> Outcome {
    let Some(purpose) = timed_purpose(job) else {
        return run();
    };
    let route = route(&job.attachment, Endpoint::Variax);
    let start = Instant::now();
    trace.timed_check(route, purpose, TimedCheckOutcome::Started, None);
    let result = run();
    use ConnectionReason as Reason;
    use TimedCheckOutcome as Check;
    let outcome = match &result {
        Outcome::Finished {
            guitar: Guitar::CleanupFailed,
            ..
        } => Check::Unverified {
            reason: Reason::CleanupFailed,
        },
        _ if cancelled() => Check::Cancelled {
            reason: Reason::LeaseLost,
        },
        Outcome::BindingObserved
        | Outcome::Finished {
            guitar: Guitar::Verified(_),
            ..
        } => Check::Verified,
        Outcome::Finished {
            guitar: Guitar::Unverified(reply),
            ..
        } if reply.notice.read_only_profile() => Check::Verified,
        Outcome::Deferred | Outcome::OtherProcessBusy => Check::Skipped {
            reason: Reason::RouteBusy,
        },
        Outcome::Finished {
            guitar: Guitar::Silent,
            ..
        } => Check::Unverified {
            reason: Reason::IdentitySilent,
        },
        Outcome::Finished {
            guitar: Guitar::Incomplete,
            ..
        } => Check::Unverified {
            reason: Reason::IdentityIncomplete,
        },
        Outcome::Finished {
            guitar: Guitar::Unverified(_),
            ..
        } => Check::Unverified {
            reason: Reason::UnsupportedIdentity,
        },
        Outcome::Finished {
            guitar: Guitar::DriverUnbound(_),
            ..
        } => Check::Unverified {
            reason: Reason::VerificationLost,
        },
        _ => Check::Unverified {
            reason: Reason::TransportFailed,
        },
    };
    trace.timed_check(route, purpose, outcome, Some(start.elapsed()));
    result
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos"),
    not(test)
))]
pub(super) fn listener_yield<'a>(
    trace: &'a Operation,
    job: &'a Job,
    requested: impl Fn() -> bool + 'a,
) -> impl Fn() -> bool + 'a {
    let recorded = std::cell::Cell::new(false);
    move || {
        let yielding = requested();
        if yielding && !recorded.replace(true) {
            reason(
                trace,
                job,
                ConnectionOutcome::Yielded,
                ConnectionReason::ForegroundYield,
            );
        }
        yielding
    }
}

fn verification(
    trace: &Operation,
    job: &Job,
    endpoint: Endpoint,
    outcome: ConnectionOutcome,
    reason: Option<ConnectionReason>,
) {
    let route = if job.kind == JobKind::Listen && job.attachment.usb_registry_id().is_some() {
        ConnectionRoute::MacPodxtInterrupt
    } else {
        route(&job.attachment, endpoint)
    };
    if let Some(reason) = reason {
        trace.connection_reason(route, ConnectionStage::Verification, outcome, reason);
    } else {
        trace.connection(route, ConnectionStage::Verification, outcome);
    }
}

pub(super) fn result(
    trace: &Operation,
    job: &Job,
    outcome: &Outcome,
    initial_guitar: Option<&Operation>,
) {
    use ConnectionOutcome as Status;
    use ConnectionReason as Reason;

    let guitar = match outcome {
        Outcome::Finished {
            pod_firmware,
            guitar,
        } => {
            if job.kind == JobKind::Initial {
                if pod_firmware.is_some() {
                    record(trace, job, Status::Verified);
                } else if matches!(guitar, Guitar::Unavailable(_)) {
                    record(trace, job, Status::Unavailable);
                    return;
                }
            }
            guitar
        }
        other => {
            let (outcome, reason) = match other {
                Outcome::BindingObserved => (Status::Observed, Some(Reason::TimedCheck)),
                Outcome::Deferred | Outcome::OtherProcessBusy => {
                    (Status::Busy, Some(Reason::RouteBusy))
                }
                Outcome::MacCancelled { .. } => (Status::Cancelled, None),
                Outcome::ListenerCleanupFailed
                | Outcome::PodIdentityReleaseFailed
                | Outcome::PodIdentityReleaseHung(_) => {
                    (Status::CleanupFailed, Some(Reason::CleanupFailed))
                }
                #[cfg(all(feature = "usb", any(test, target_os = "macos")))]
                Outcome::MacListenerUnavailable(_) => (Status::Unavailable, None),
                Outcome::MacPodSilent => (Status::Unverified, Some(Reason::IdentitySilent)),
                Outcome::UnverifiedPod(notice) => {
                    if notice.podxt_below_floor() {
                        let (family, member, version) = notice.identity_details();
                        if let Some((major, minor)) = version {
                            trace.podxt_early_identity(family, member, major, minor);
                        }
                    }
                    (Status::Unverified, Some(Reason::UnsupportedIdentity))
                }
                Outcome::Notices(_) => return,
                Outcome::Finished { .. } => unreachable!("handled finished identity"),
            };
            verification(trace, job, endpoint(job), outcome, reason);
            return;
        }
    };
    let (outcome, reason) = match guitar {
        Guitar::Verified(_) => (Status::Verified, None),
        Guitar::Silent => (Status::Unverified, Some(Reason::IdentitySilent)),
        Guitar::Unverified(reply) if reply.notice.read_only_profile() => (Status::Verified, None),
        Guitar::Unverified(_) => (Status::Unverified, Some(Reason::UnsupportedIdentity)),
        Guitar::Incomplete => (Status::Incomplete, Some(Reason::IdentityIncomplete)),
        Guitar::DriverUnbound(_) if job.kind == JobKind::PollLinuxBinding => {
            (Status::Unavailable, None)
        }
        Guitar::DriverUnbound(_) | Guitar::CleanupFailed => {
            (Status::CleanupFailed, Some(Reason::CleanupFailed))
        }
        Guitar::Unavailable(_) => (Status::Unavailable, None),
    };
    verification(
        initial_guitar.unwrap_or(trace),
        job,
        Endpoint::Variax,
        outcome,
        reason,
    );
}
