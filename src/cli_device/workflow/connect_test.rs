use super::*;
use crate::session_log::VariaxConnectRow as Row;
use line6_devices::family::variax::connect_test::{Observation, observe};

pub(in crate::cli_device) fn capture(
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &impl Backend,
    report: &mut dyn FnMut(Row),
) -> Result<(), Failure> {
    run_if_unlocked(Gate::IdentityRequest, || Ok(())).map_err(Failure::refused)?;
    let bridges = discover(trace, inventory).map_err(Failure::refused)?;
    let candidates = list(&bridges).units;
    let index = select_units(Some(DeviceFamily::VariaxWorkbench), unit, &candidates)
        .map_err(Failure::refused)?[0];
    let bridge = crate::cli_device::bridge_for(&bridges, index);
    let location = bridge.location.as_ref().ok_or_else(|| {
        Failure::refused(
            bridge
                .detail
                .as_deref()
                .unwrap_or("The device route is unavailable."),
        )
    })?;
    let mut observation = Observation::default();
    let result = trace.observe_device(|| {
        let lease = backend.begin()?;
        let stopping = || backend.stopping();
        backend.with_variax_editor_link(&lease, location, trace, |link| {
            report(Row::Route {
                route: crate::cli_device::route_label(link.route_class()),
                timing: "host receive time; bytes received together share a timestamp",
            });
            let result = observe(
                link,
                &IdentityOnly,
                &mut trace.clone(),
                &stopping,
                |byte| {
                    report(Row::ReceivedByte {
                        byte: byte.value,
                        elapsed_us: micros(byte.elapsed),
                        since_previous_us: byte.since_previous.map(micros),
                    })
                },
                &mut observation,
            );
            if stopping() {
                Err(Failure::cancelled())
            } else {
                result.map_err(incomplete)?;
                observation
                    .identity
                    .as_ref()
                    .ok_or_else(|| incomplete("No complete identity reply arrived."))?;
                Ok(())
            }
        })
    });
    let identity = observation.identity.as_ref();
    report(Row::Identity {
        answered: identity.is_some(),
        product: identity.map(|id| {
            use variax::procedures::{check_identity, is_variax_500_read_only_identity};
            if is_variax_500_read_only_identity(id) {
                "Variax 500/700 identity"
            } else if check_identity(id).is_ok() {
                "Variax 300/600 identity"
            } else {
                "Unrecognized guitar identity"
            }
        }),
        family: identity.map(|id| id.family),
        member: identity.map(|id| id.member),
        firmware: identity.map(|id| id.version),
    });
    if let Some(quiet) = observation.quiet_after_reply {
        report(Row::QuietAfterReply {
            duration_us: micros(quiet),
            at_least: observation.quiet_window_completed,
        });
    }
    result
}

fn micros(value: std::time::Duration) -> u64 {
    u64::try_from(value.as_micros()).unwrap_or(u64::MAX)
}
