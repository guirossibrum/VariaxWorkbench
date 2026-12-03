use super::*;

pub(in crate::cli_device) fn run<B: Backend>(
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<(String, Bridge), (Disposition, String)> {
    use crate::podxt_live;
    const ACTION: DeviceCheckAuxAction = DeviceCheckAuxAction::TryCurrentTone;

    for gate in [
        Gate::OsDiscovery,
        Gate::IdentityRequest,
        Gate::CurrentSettingsRead,
    ] {
        run_if_unlocked(gate, || Ok(())).map_err(|error| (Disposition::Blocked, error))?;
    }
    podxt_live::admit_try(|| Ok(())).map_err(|error| (Disposition::Blocked, error))?;
    let bridges = discover(trace, inventory).map_err(|error| (Disposition::Blocked, error))?;
    let candidates = list(&bridges).units;
    let index = select_units(Some(DeviceFamily::PodXt), unit, &candidates)
        .map_err(|error| (Disposition::Blocked, error))?[0];
    let bridge = crate::cli_device::bridge_for(&bridges, index);
    let location = bridge.location.as_ref().ok_or_else(|| {
        (
            Disposition::Blocked,
            bridge
                .detail
                .clone()
                .unwrap_or_else(|| "Device route unavailable.".into()),
        )
    })?;
    let lease = backend
        .begin()
        .map_err(|failure| (Disposition::Failed, failure.detail))?;
    trace.device_check_aux(
        ACTION,
        DeviceCheckAuxEvent::WorkerStarted,
        Disposition::Accepted,
    );
    let result = trace.observe_device(|| {
        backend.with_link(&lease, location, ProductProfile::PodxtLive, trace, |link| {
            if backend.stopping() {
                return Err(Failure::cancelled());
            }
            // Once started, finish the shared restore and verify it before releasing.
            podxt_live::try_current_tone(link, &mut trace.clone()).map_err(incomplete)
        })
    });
    let disposition = match &result {
        Ok(_) if !backend.stopping() => Disposition::Applied,
        Ok(_) => Disposition::Cancelled,
        Err(failure) if failure.state == State::Cancelled => Disposition::Cancelled,
        Err(_) => Disposition::Failed,
    };
    if backend.stopping() {
        trace.device_check_aux(
            ACTION,
            DeviceCheckAuxEvent::StopRequested,
            Disposition::Accepted,
        );
    }
    trace.device_check_aux(ACTION, DeviceCheckAuxEvent::WorkerCompleted, disposition);
    match result {
        Ok(summary) if disposition == Disposition::Cancelled => {
            Err((disposition, format!("Stop requested. {summary}")))
        }
        _ => result
            .map(|summary| (summary, bridge.clone()))
            .map_err(|failure| (disposition, failure.detail)),
    }
}
