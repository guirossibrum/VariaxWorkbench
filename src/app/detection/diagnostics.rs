//! Typed evidence at the detector's scheduling and publication boundaries.
use super::{AttachmentKey, Guitar, Job, JobKind, Outcome};
use variax_workbench::session_log::{
    ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage, Endpoint, Operation,
};

pub(in crate::editor) fn route(key: &AttachmentKey, endpoint: Endpoint) -> ConnectionRoute {
    match (key.usb_registry_id().is_some(), endpoint) {
        (true, Endpoint::Variax) => ConnectionRoute::MacVariaxViaPodxtUsb,
        (true, Endpoint::Podxt) => ConnectionRoute::MacUsbInterrupt,
        (false, Endpoint::Variax) => ConnectionRoute::LinuxVariaxViaPodxtUsb,
        (false, Endpoint::Podxt) => ConnectionRoute::LinuxPodxtRawMidi,
        _ => ConnectionRoute::Unspecified,
    }
}

pub(super) fn endpoint(job: &Job) -> Endpoint {
    if matches!(job.kind, JobKind::Initial | JobKind::Listen) {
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
            if job.kind == JobKind::Initial && pod_firmware.is_some() {
                record(trace, job, Status::Verified);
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
                Outcome::ListenerCleanupFailed | Outcome::PodIdentityReleaseFailed => {
                    (Status::CleanupFailed, Some(Reason::CleanupFailed))
                }
                #[cfg(all(feature = "usb", any(test, target_os = "macos")))]
                Outcome::MacListenerUnavailable(_) => (Status::Unavailable, None),
                Outcome::MacPodSilent => (Status::Unverified, Some(Reason::IdentitySilent)),
                Outcome::UnverifiedPod(_) => {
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
