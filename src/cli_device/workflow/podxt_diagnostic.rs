use super::*;
use crate::device_stream::{PODXT_PENDING_REPLY, PodxtEditorReadPolicy};
use line6_devices::family::podxt::ReadUpdate;

pub(super) fn run<B: Backend>(
    request: &Request,
    command: podxt::ReadCommand,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Podxt);
    let action = diagnostic_action(command);
    if !request.yes {
        trace.podxt_action(action, Disposition::Blocked);
        trace.finished(false);
        return Report::failed(CommandError::refused(CONSENT));
    }
    trace.podxt_action(action, Disposition::Accepted);
    let result = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::CurrentSettingsRead, || {
            let bridges = discover(&trace, inventory)?;
            let mut candidates = list(&bridges).units;
            let index = select(request, &candidates)?[0];
            let mut row = candidates.swap_remove(index);
            let bridge = crate::cli_device::bridge_for(&bridges, index);
            let Some(location) = &bridge.location else {
                let detail = bridge
                    .detail
                    .as_deref()
                    .unwrap_or("The device route is unavailable.");
                return Ok(Report::failed(CommandError::refused(detail)));
            };
            let lease = match backend.begin() {
                Ok(lease) => lease,
                Err(error) => {
                    return Ok(Report::failed(CommandError::new(
                        error.state.status(),
                        error.detail,
                    )));
                }
            };
            let stopping = || backend.stopping();
            let result = trace.observe_device(|| {
                backend.with_link(
                    &lease,
                    location,
                    ProductProfile::PodxtLive,
                    &trace,
                    |link| read_on(link, command, &trace, &stopping),
                )
            });
            if stopping() {
                trace.podxt_action(PodxtAction::CancelDiagnosticRead, Disposition::Cancelled);
            }
            let error = match result {
                Ok(update) if !stopping() => {
                    publish(&mut row, update);
                    row.state = State::Verified;
                    row.firmware = Some(crate::identity_stage::BRIDGE_VERSION.into());
                    None
                }
                Ok(_) => {
                    row.state = State::Cancelled;
                    Some(CommandError::cancelled(Failure::cancelled().detail))
                }
                Err(failure) => {
                    row.state = failure.state;
                    Some(CommandError::new(failure.state.status(), failure.detail))
                }
            };
            Ok(Report {
                units: vec![row],
                error,
            })
        })
    });
    let report = result.unwrap_or_else(|detail| Report::failed(admission_error(detail)));
    trace.podxt_action(
        action,
        match report.status() {
            Status::Ok => Disposition::Applied,
            Status::Cancelled => Disposition::Cancelled,
            Status::Refused => Disposition::Blocked,
            _ => Disposition::Failed,
        },
    );
    trace.finished(report.error.is_none());
    report
}

fn read_on(
    link: &mut dyn Link,
    command: podxt::ReadCommand,
    trace: &Trace,
    stopping: &dyn Fn() -> bool,
) -> Result<ReadUpdate, Failure> {
    let mut log = trace.clone();
    let policy = PodxtEditorReadPolicy(command);
    let mut session = Session::new(link, &policy, &mut log);
    session.log_packets = false;
    let mut snapshot = None;
    let mut outstanding = false;
    let result = podxt::read_live_tracking_reply(
        &mut session,
        command,
        stopping,
        &mut outstanding,
        |update| {
            snapshot = Some(update);
        },
    );
    match result {
        Err(detail) if detail == "PODxt read cancelled." && stopping() => {
            let mut failure = Failure::cancelled();
            if outstanding {
                failure.detail.push(' ');
                failure.detail.push_str(PODXT_PENDING_REPLY);
            }
            Err(failure)
        }
        Err(detail) if outstanding => Err(incomplete(format!("{detail} {PODXT_PENDING_REPLY}"))),
        Err(detail) => Err(incomplete(detail)),
        Ok(()) => snapshot.ok_or_else(|| incomplete("No PODxt diagnostic snapshot arrived.")),
    }
}

fn publish(row: &mut UnitReport, update: ReadUpdate) {
    match update {
        ReadUpdate::Packs(packs) => {
            row.diagnostic = Some(DiagnosticReport::Packs {
                mask: packs.0,
                names: packs.names(),
            });
        }
        ReadUpdate::Globals(values) => {
            row.diagnostic = Some(DiagnosticReport::Globals {
                values: values
                    .into_iter()
                    .map(|(field, value)| (field.name(), value))
                    .collect(),
            });
        }
        ReadUpdate::Current(tone) => {
            row.tone = Some(ToneReport {
                name: tone.name(),
                summary: tone.describe(),
                controller_values: (0..=127).map(|cc| tone.cc(cc)).collect(),
            });
        }
        _ => unreachable!("only PODxt diagnostic snapshots"),
    }
}
