use super::*;
use crate::{
    hardware_gates::{
        VARIAX_CHECKED_RECALL_LOCKED, VARIAX_LINKED_RECALL_LOCKED, variax_recall_allows,
    },
    session_log::{Command, EditorAction, RecallFallback, WidgetInput},
};
use line6_devices::family::variax::procedures::{self, Image, SavedRecall};

mod linked;
#[cfg(test)]
mod tests;

pub(in crate::cli_device) struct StoredEvidence<'a> {
    // The producer must hold current-attachment selector evidence, exact
    // synchronized images and the verified backup required by the editor.
    pub starting: &'a Image,
    pub target: &'a Image,
    pub validate: &'a dyn Fn() -> Result<(), RecallFallback>,
}

pub(super) fn run<B: Backend>(
    request: &Request,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Variax);
    let consent = request.yes && request.confirm;
    trace.variax_editor(
        EditorAction::Command {
            command: Command::RecallDeviceModel,
            input: WidgetInput::Other,
        },
        if consent {
            Disposition::Accepted
        } else {
            Disposition::Blocked
        },
    );
    let report = if consent {
        admitted(&request.action, || {
            run_selected(request, &trace, inventory, backend)
        })
        .unwrap_or_else(|detail| Report::failed(admission_error(detail)))
    } else {
        Report::failed(CommandError::refused(VARIAX_RECALL_CONSENT))
    };
    let disposition = match report.units.first().map(|unit| unit.state) {
        Some(State::Verified) => Disposition::Applied,
        Some(State::Cancelled) => Disposition::Cancelled,
        Some(State::Refused | State::Unverified) | None => Disposition::Blocked,
        _ => Disposition::Failed,
    };
    trace.variax_editor(
        EditorAction::CommandResult {
            command: Command::RecallDeviceModel,
        },
        disposition,
    );
    trace.finished(report.error.is_none());
    report
}

fn admitted(
    action: &Action,
    work: impl FnOnce() -> Result<Report, String>,
) -> Result<Report, String> {
    let gates: &[Gate] = match action {
        Action::RecallVariax(_) => {
            if VARIAX_CHECKED_RECALL_LOCKED {
                return Err("Checked Variax recall requires native slot evidence and a separate diagnostic sequence.".into());
            }
            &[Gate::DeviceCheckCurrentSettingsRead, Gate::EditBufferWrite]
        }
        Action::RecallLinked(_) => {
            if VARIAX_LINKED_RECALL_LOCKED {
                return Err(
                    "Checked linked recall uses a separate diagnostic sequence and is disabled."
                        .into(),
                );
            }
            &[]
        }
        _ => unreachable!("recall admission only handles recall commands"),
    };
    for &gate in [
        Gate::OsDiscovery,
        Gate::IdentityRequest,
        Gate::CurrentSettingsRead,
    ]
    .iter()
    .chain(gates)
    {
        run_if_unlocked(gate, || Ok(()))?;
    }
    if matches!(action, Action::RecallLinked(_)) {
        crate::hardware_gates::run_podxt_recall(work)
    } else {
        work()
    }
}

fn run_selected<B: Backend>(
    request: &Request,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<Report, String> {
    let bridges = discover(trace, inventory)?;
    let mut candidates = list(&bridges).units;
    let index = select(request, &candidates)?[0];
    let mut row = candidates.swap_remove(index);
    let bridge = crate::cli_device::bridge_for(&bridges, index);
    let result = trace.observe_device(|| {
        let location = bridge.location.as_ref().ok_or_else(|| {
            Failure::refused(
                bridge
                    .detail
                    .as_deref()
                    .unwrap_or("The device route is unavailable."),
            )
        })?;
        let lease = backend.begin()?;
        let stopping = || backend.stopping();
        if stopping() {
            return Err(Failure::cancelled());
        }
        match request.action {
            Action::RecallVariax(target) => {
                let proof = backend.stored_recall_evidence(&lease, location, target)?;
                if !location.standalone_variax {
                    let pod_trace = trace.child(Endpoint::Podxt);
                    let identity = pod_trace.observe_device(|| {
                        backend.with_link(
                            &lease,
                            location,
                            ProductProfile::PodxtLive,
                            &pod_trace,
                            |link| verify_on(link, ProductProfile::PodxtLive, &stopping),
                        )
                    })?;
                    if let Some(notice) = FirmwareNotice::podxt(&identity) {
                        return Err(unverified_bridge(notice));
                    }
                }
                let result = backend.with_link(
                    &lease,
                    location,
                    ProductProfile::Variax600,
                    trace,
                    |link| recall_stored(link, target, &proof, &stopping, &mut row, trace),
                )?;
                if stopping() {
                    return Err(Failure::cancelled());
                }
                Ok(result)
            }
            Action::RecallLinked(target) => {
                linked::recall(backend, &lease, location, target, &mut row, trace)
            }
            _ => unreachable!("recall dispatch only handles recall commands"),
        }
    });
    let error = match result {
        Ok(recall) => {
            row.state = State::Verified;
            row.detail = None;
            row.operations.push(match recall {
                VariaxRecall::Stored { .. } => "device recall variax",
                VariaxRecall::Linked { .. } => "device recall variax-linked",
            });
            row.variax_recall = Some(recall);
            None
        }
        Err(failure) => {
            row.state = failure.state;
            row.detail = Some(failure.detail);
            Some("Variax recall stopped. See the unit result.".into())
        }
    };
    Ok(Report {
        units: vec![row],
        error,
    })
}

fn unverified_bridge(notice: FirmwareNotice) -> Failure {
    Failure {
        state: State::Unverified,
        detail: format!("Bridge identity is unverified. {}", notice.message()),
    }
}

struct StoredPolicy;

impl GatePolicy for StoredPolicy {
    fn allows(&self, operation: Operation) -> bool {
        variax_recall_allows(operation)
    }
}

fn recall_stored(
    link: &mut dyn Link,
    target: variax::Preset,
    proof: &StoredEvidence<'_>,
    stopping: &dyn Fn() -> bool,
    row: &mut UnitReport,
    trace: &Trace,
) -> Result<VariaxRecall, Failure> {
    let mut log = trace.clone();
    let mut session = Session::new(link, &StoredPolicy, &mut log);
    let identity = procedures::identify_reported(&mut session);
    if stopping() {
        return Err(Failure::cancelled());
    }
    let identity = identity.map_err(incomplete)?.identity;
    publish_identity(
        row,
        Evidence::from_identity(&identity, Family::Variax),
        None,
    )?;
    procedures::check_identity(&identity).map_err(incomplete)?;
    if stopping() {
        return Err(Failure::cancelled());
    }
    let result = procedures::recall_saved(
        &mut session,
        target,
        proof.starting,
        proof.target,
        proof.validate,
        stopping,
    );
    if stopping() {
        return Err(Failure {
            state: State::Cancelled,
            detail: "Stored recall cancelled. Check the active guitar model.".into(),
        });
    }
    match result {
        Ok(SavedRecall::Verified(_)) => {
            (proof.validate)().map_err(|reason| lost_evidence(trace, reason))?;
            Ok(VariaxRecall::Stored {
                bank: target.bank_name(),
                slot: target.slot() + 1,
            })
        }
        Ok(SavedRecall::ChangedBuffer) => {
            trace.variax_editor(
                EditorAction::SavedRecallLocal {
                    reason: RecallFallback::StaleProof,
                },
                Disposition::Blocked,
            );
            Err(Failure::refused(
                "The guitar working buffer differs from the verified saved image. Resolve unsaved edits before recalling.",
            ))
        }
        Ok(SavedRecall::EvidenceLost(reason)) => Err(lost_evidence(trace, reason)),
        Err(error) => Err(incomplete(format!(
            "{error} The active guitar model could not be verified."
        ))),
    }
}

fn lost_evidence(trace: &Trace, reason: RecallFallback) -> Failure {
    trace.variax_editor(
        EditorAction::SavedRecallLocal { reason },
        Disposition::Blocked,
    );
    Failure::refused("The guitar slot evidence is unavailable or no longer continuous.")
}
