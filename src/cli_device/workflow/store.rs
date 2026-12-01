use super::*;
use crate::{
    hardware_gates::{PodxtStorePolicy, run_podxt_store},
    session_log::{PodxtAction, PodxtStoreOutcome},
};
use line6_devices::family::podxt::{
    self, ConfirmedStore, Location as Slot, StoreControl, StoreResult, StoreSource,
};
use std::path::Path;

pub(super) fn run<B: Backend>(
    request: &Request,
    slot: Slot,
    backup: Option<&Path>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Podxt);
    let report = if let Some(reason) = store_refusal(request) {
        trace.podxt_action(PodxtAction::StoreOriginalSlot, Disposition::Blocked);
        Report::failed(CommandError::refused(reason))
    } else {
        trace.podxt_action(PodxtAction::StoreOriginalSlot, Disposition::Accepted);
        run_podxt_store(|| run_admitted(request, slot, backup, &trace, inventory, backend))
            .unwrap_or_else(|detail| Report::failed(admission_error(detail)))
    };
    trace.finished(report.error.is_none());
    report
}

pub(super) fn run_admitted<B: Backend>(
    request: &Request,
    slot: Slot,
    backup: Option<&Path>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<Report, String> {
    let prepared = match backup {
        Some(backup) => podxt::prepare_tone_store(backup, slot, StoreSource::OriginalSlot),
        None => Ok(podxt::PreparedStore::saved_slot(slot)),
    };
    if backup.is_some() {
        trace.podxt_action(
            PodxtAction::VerifyOriginalStoreBackup,
            if prepared.is_ok() {
                Disposition::Applied
            } else {
                Disposition::Failed
            },
        );
    }
    if backup.is_none() {
        trace.podxt_action(PodxtAction::PrepareOriginalStore, Disposition::Applied);
    }
    let prepared = prepared?;
    // The explicit slot and --confirm authorize only this prepared destination.
    let phrase = prepared.confirmation();
    let confirmation = prepared.confirm(&phrase)?;
    let bridges = discover(trace, inventory)?;
    let mut candidates = list(&bridges).units;
    let index = select(request, &candidates)?[0];
    let mut row = candidates.swap_remove(index);
    let bridge = crate::cli_device::bridge_for(&bridges, index);
    let control = StoreControl::default();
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
        backend.with_link(&lease, location, ProductProfile::PodxtLive, trace, |link| {
            store_on(link, confirmation, &control, stopping, trace)
        })
    });

    let error = match result {
        Ok(_) => {
            row.state = State::Verified;
            row.firmware = Some(crate::identity_stage::BRIDGE_VERSION.into());
            row.detail = Some(format!(
                "Slot {} acknowledged and verified byte for byte.",
                slot.slot_name()
            ));
            row.stored_slot = Some(slot.slot_name());
            trace.podxt_action(PodxtAction::StoreOriginalSlot, Disposition::Applied);
            None
        }
        Err(failure) => {
            row.state = failure.state;
            row.detail = Some(failure.detail);
            let (action, disposition) = if failure.state == State::Cancelled {
                (PodxtAction::CancelStore, Disposition::Cancelled)
            } else {
                (PodxtAction::StoreOriginalSlot, Disposition::Failed)
            };
            trace.podxt_action(action, disposition);
            Some("PODxt Live store stopped. See the unit result.".into())
        }
    };
    Ok(Report {
        units: vec![row],
        error,
    })
}

pub(super) fn store_on(
    link: &mut dyn Link,
    confirmation: ConfirmedStore,
    control: &StoreControl,
    stopping: impl Fn() -> bool,
    trace: &Trace,
) -> Result<podxt::StoredTone, Failure> {
    let mut log = trace.clone();
    let mut session = Session::new(link, &PodxtStorePolicy, &mut log);
    session.log_packets = false;
    match podxt::store_tone_cancellable(&mut session, confirmation, control, stopping) {
        Ok(StoreResult::Verified { slot, tone }) => {
            trace.podxt_store(slot, PodxtStoreOutcome::Verified);
            Ok(podxt::StoredTone {
                location: slot,
                tone,
            })
        }
        Ok(StoreResult::SlotStateUnknown { slot, reason }) => {
            trace.podxt_store(slot, PodxtStoreOutcome::SlotStateUnknown);
            // Retain the warning if checked release also fails.
            Err(Failure {
                state: State::SlotStateUnknown,
                detail: format!("Slot {} state unknown. {reason}", slot.slot_name()),
            })
        }
        Err(_) if control.cancelled() => Err(Failure::cancelled()),
        Err(error) => Err(Failure::refused(error)),
    }
}
