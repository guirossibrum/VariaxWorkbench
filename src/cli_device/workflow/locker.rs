use super::*;
use crate::device_stream::PodxtEditorReadPolicy;
use line6_devices::family::podxt::{
    self, EditorBlockResult, EditorSyncCurrent, Location as Slot, PreparedStore, StoreControl,
    StoredTone,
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
    let bridge = crate::cli_device::bridge_for(&bridges, index);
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
) -> (Vec<StoredTone>, Result<(), Failure>) {
    let mut log = trace.clone();
    let policy = PodxtEditorReadPolicy(podxt::ReadCommand::Library);
    let mut session = Session::new(link, &policy, &mut log);
    session.log_packets = false;
    let mut entries = Vec::new();
    let mut outstanding = false;
    let result = podxt::read_editor_slots(
        &mut session,
        slots.iter().copied(),
        &stopping,
        &mut outstanding,
        |entry| entries.push(entry),
    )
    .map_err(|error| {
        if outstanding {
            incomplete(error)
        } else if stopping() {
            Failure::cancelled()
        } else {
            Failure::refused(error)
        }
    });
    (entries, result)
}

pub(in crate::cli_device) fn store_on(
    link: &mut dyn Link,
    prepared: Vec<PreparedStore>,
    current: Option<EditorSyncCurrent>,
    stopping: impl Fn() -> bool,
    trace: &Trace,
) -> Result<(Vec<StoredTone>, Result<(), String>), Failure> {
    use crate::session_log::PodxtStoreOutcome;
    let mut log = trace.clone();
    let mut session = Session::new(
        link,
        &crate::hardware_gates::PodxtLockerStorePolicy,
        &mut log,
    );
    session.log_packets = false;
    let outcome =
        podxt::store_editor_block(&mut session, prepared, &StoreControl::default(), &stopping)
            .map_err(|error| {
                if stopping() {
                    Failure::cancelled()
                } else {
                    Failure::refused(error)
                }
            })?;
    match outcome {
        EditorBlockResult::Acknowledged(entries) => {
            for entry in &entries {
                trace.podxt_store(entry.location, PodxtStoreOutcome::Acknowledged);
            }
            let reselected = current.map_or(Ok(()), |current| {
                podxt::reselect_after_editor_sync(&mut session, current, &entries)
                    .map(|_| ())
                    .map_err(|error| format!("The store was acknowledged. Could not reselect the current patch. {error}"))
            });
            Ok((entries, reselected))
        }
        EditorBlockResult::Unknown { slots, reason } => {
            for slot in slots {
                trace.podxt_store(slot, PodxtStoreOutcome::SlotStateUnknown);
            }
            Err(Failure {
                state: State::SlotStateUnknown,
                detail: format!("PODxt slot state unknown. {reason}"),
            })
        }
    }
}
