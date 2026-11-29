use super::*;
use crate::device_stream::PodxtEditorReadPolicy;
use line6_devices::family::podxt::{
    self, ConfirmedStore, Location as Slot, StoreControl, StoredTone,
};

pub(in crate::cli_device) fn with_locker_unit<B: Backend, T>(
    bound: &mut Option<(String, Location)>,
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
    run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let bridges = discover(trace, inventory).map_err(Failure::refused)?;
    let candidates = list(&bridges).units;
    let index =
        select_units(Some(DeviceFamily::PodXt), unit, &candidates).map_err(Failure::refused)?[0];
    let bridge = &bridges[index / 2];
    let location = bridge.location.as_ref().ok_or_else(|| {
        Failure::refused(
            bridge
                .detail
                .as_deref()
                .unwrap_or("The device route is unavailable."),
        )
    })?;
    let id = &candidates[index].id;
    if let Some((previous_id, previous_location)) = bound.as_ref()
        && (previous_id != id || previous_location != location)
    {
        return Err(Failure::refused(
            "The Tone Locker is bound to a different attachment. Start a new session to use another device.",
        ));
    }
    trace.observe_device(|| {
        let lease = backend.begin()?;
        if backend.stopping() {
            return Err(Failure::cancelled());
        }
        // Bind before opening. A failed or uncertain transaction cannot silently
        // redirect the same staged changes to another unit.
        bound.get_or_insert_with(|| (id.clone(), location.clone()));
        backend.with_link(&lease, location, ProductProfile::PodxtLive, trace, run)
    })
}

pub(in crate::cli_device) fn read_on(
    link: &mut dyn Link,
    slots: &[Slot],
    stopping: impl Fn() -> bool,
    trace: &Trace,
) -> Result<Vec<StoredTone>, Failure> {
    let mut log = trace.clone();
    let policy = PodxtEditorReadPolicy(podxt::ReadCommand::Library);
    let mut session = Session::new(link, &policy, &mut log);
    session.log_packets = false;
    podxt::identify_podxt_live(&mut session).map_err(Failure::refused)?;
    let mut outstanding = false;
    slots
        .iter()
        .map(|&slot| {
            let result = podxt::read_stored_tone_tracking_saves(
                &mut session,
                slot,
                &stopping,
                &mut outstanding,
            );
            if outstanding {
                return Err(incomplete(format!(
                    "A stored reply may still be pending for {}.",
                    slot.slot_name()
                )));
            }
            match result {
                _ if stopping() => Err(Failure::cancelled()),
                Ok(Some(tone)) => Ok(tone),
                Ok(None) => Err(Failure::refused(format!(
                    "No stored reply for {}.",
                    slot.slot_name()
                ))),
                Err(error) => Err(Failure::refused(error)),
            }
        })
        .collect()
}

pub(in crate::cli_device) fn store_on(
    link: &mut dyn Link,
    confirmation: ConfirmedStore,
    stopping: impl Fn() -> bool,
    trace: &Trace,
) -> Result<StoredTone, Failure> {
    store::store_on(
        link,
        confirmation,
        &StoreControl::default(),
        stopping,
        trace,
    )
}
