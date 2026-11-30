use super::*;
use crate::{
    hardware_gates::{VariaxPresetSelectPolicy, run_variax_preset_select},
    session_log::{Command, EditorAction, WidgetInput},
};

struct SelectPolicy;

impl GatePolicy for SelectPolicy {
    fn allows(&self, operation: Operation) -> bool {
        (operation == Operation::VariaxIdentity && IdentityOnly.allows(operation))
            || VariaxPresetSelectPolicy.allows(operation)
    }
}

pub(super) fn run<B: Backend>(
    request: &Request,
    preset: variax::Preset,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Variax);
    let consent = request.yes && request.confirm;
    trace.variax_editor(
        EditorAction::Command {
            command: Command::SelectDevicePreset,
            input: WidgetInput::Other,
        },
        if consent {
            Disposition::Accepted
        } else {
            Disposition::Blocked
        },
    );
    let report = if consent {
        run_variax_preset_select(|| {
            run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                select_on(request, preset, &trace, inventory, backend)
            })
        })
        .unwrap_or_else(|error| Report::failed(CommandError::refused(error)))
    } else {
        Report::failed(CommandError::refused(VARIAX_SELECT_CONSENT))
    };
    let outcome = match report.units.first().map(|unit| unit.state) {
        Some(State::Sent) => Disposition::Applied,
        Some(State::Cancelled) => Disposition::Cancelled,
        Some(State::Refused | State::Unverified) | None => Disposition::Blocked,
        _ => Disposition::Failed,
    };
    record_variax_select(&trace, outcome);
    trace.finished(report.error.is_none());
    report
}

pub(super) fn select_on<B: Backend>(
    request: &Request,
    preset: variax::Preset,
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
        if !location.standalone_variax {
            let bridge_trace = trace.child(Endpoint::Podxt);
            let identity = bridge_trace.observe_device(|| {
                backend.with_link(
                    &lease,
                    location,
                    ProductProfile::PodxtLive,
                    &bridge_trace,
                    |link| verify_on(link, ProductProfile::PodxtLive, &stopping),
                )
            })?;
            if let Some(notice) = FirmwareNotice::podxt(&identity) {
                return Err(Failure {
                    state: State::Unverified,
                    detail: format!("Bridge identity is unverified. {}", notice.message()),
                });
            }
        }
        backend.with_link(&lease, location, ProductProfile::Variax600, trace, |link| {
            let mut log = Quiet;
            let mut session = Session::new(link, &SelectPolicy, &mut log);
            session.log_packets = false;
            let identity = verify_in(&mut session, ProductProfile::Variax600, &stopping)?;
            publish_identity(
                &mut row,
                Evidence::from_identity(&identity, Family::Variax),
                None,
            )?;
            if stopping() {
                return Err(Failure::cancelled());
            }
            variax::select_preset(&mut session, preset).map_err(incomplete)?;
            row.operations.push("device select variax");
            Ok(())
        })
    });
    let error = match result {
        Ok(()) => {
            row.state = State::Sent;
            row.detail = Some(format!(
                "Program Change sent for {} slot {}.",
                variax::BANKS[usize::from(preset.bank())],
                preset.slot() + 1
            ));
            None
        }
        Err(failure) => {
            row.state = failure.state;
            row.detail = Some(failure.detail);
            Some("Variax selection stopped. See the unit result.".into())
        }
    };
    Ok(Report {
        units: vec![row],
        error,
    })
}
