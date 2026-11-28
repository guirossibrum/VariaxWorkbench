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

fn verification(
    trace: &Operation,
    job: &Job,
    endpoint: Endpoint,
    outcome: ConnectionOutcome,
    reason: Option<ConnectionReason>,
) {
    // macOS PODxt verification can use the paired receiver or standalone
    // USB. Its actual open and exchanges report the selected route.
    let route = if endpoint == Endpoint::Podxt && job.attachment.usb_registry_id().is_some() {
        ConnectionRoute::Unspecified
    } else {
        route(&job.attachment, endpoint)
    };
    if let Some(reason) = reason {
        trace.connection_reason(route, ConnectionStage::Verification, outcome, reason);
    } else {
        trace.connection(route, ConnectionStage::Verification, outcome);
    }
}

pub(super) fn result(trace: &Operation, job: &Job, outcome: &Outcome) {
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
                Outcome::Deferred | Outcome::OtherProcessBusy => {
                    (Status::Busy, Some(Reason::RouteBusy))
                }
                Outcome::MacCancelled { .. } => (Status::Cancelled, None),
                Outcome::ListenerCleanupFailed => {
                    (Status::CleanupFailed, Some(Reason::CleanupFailed))
                }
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
        Guitar::DriverUnbound(_) | Guitar::CleanupFailed => {
            (Status::CleanupFailed, Some(Reason::CleanupFailed))
        }
        Guitar::Unavailable(_) => (Status::Unavailable, None),
    };
    if job.kind == JobKind::Initial {
        verification(
            &trace.child(Endpoint::Variax),
            job,
            Endpoint::Variax,
            outcome,
            reason,
        );
    } else {
        verification(trace, job, Endpoint::Variax, outcome, reason);
    }
}
