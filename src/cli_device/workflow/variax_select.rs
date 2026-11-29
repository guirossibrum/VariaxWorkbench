use super::*;
use crate::{
    hardware_gates::{VariaxPresetSelectPolicy, run_variax_preset_select},
    session_log::{Command, EditorAction, WidgetInput},
};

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
        run_variax_preset_select(|| select_on(request, preset, &trace, inventory, backend))
            .unwrap_or_else(|error| Report::failed(CommandError::refused(error)))
    } else {
        Report::failed(CommandError::refused(VARIAX_SELECT_CONSENT))
    };
    let outcome = match report.units.first().map(|unit| unit.state) {
        Some(State::Sent) => Disposition::Applied,
        Some(State::Cancelled) => Disposition::Cancelled,
        Some(State::Refused) | None => Disposition::Blocked,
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
    let bridge = &bridges[index / 2];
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
        backend.with_link(&lease, location, ProductProfile::Variax600, trace, |link| {
            if backend.stopping() {
                return Err(Failure::cancelled());
            }
            let mut log = Quiet;
            let mut session = Session::new(link, &VariaxPresetSelectPolicy, &mut log);
            session.log_packets = false;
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
