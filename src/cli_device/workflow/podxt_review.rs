use super::*;
use crate::{
    hardware_gates::{PodxtEditorRead, run_podxt_store},
    pod_preset::podxt_channel_link_warning,
    podxt_current_store,
};
use line6_devices::family::podxt::{self, EditorBuffer, StoreControl, TonePayload};

struct ReviewPolicy;

impl GatePolicy for ReviewPolicy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::PodxtLibraryRead => !is_locked(Gate::FullBackupRead),
            _ => PodxtEditorRead.allows(operation),
        }
    }
}

pub(super) fn run<B: Backend>(
    request: &Request,
    action: &PodxtReview,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Report {
    let trace = trace.child(Endpoint::Podxt);
    let intent = action.intent();
    if let Some(reason) = podxt_review_refusal(request, action) {
        trace.podxt_action(intent, Disposition::Blocked);
        trace.finished(false);
        return Report::failed(CommandError::refused(reason));
    }

    trace.podxt_action(intent, Disposition::Accepted);
    let result = run_if_unlocked(Gate::CurrentSettingsRead, || {
        let work = || run_admitted(request, action, &trace, inventory, backend);
        match action {
            PodxtReview::Store(..) => run_podxt_store(work),
            PodxtReview::Locker(_) => run_if_unlocked(Gate::FullBackupRead, work),
            _ => work(),
        }
    });
    if result.is_err() {
        trace.podxt_action(intent, Disposition::Failed);
    }
    let report = result.unwrap_or_else(|detail| Report::failed(admission_error(detail)));
    trace.finished(report.error.is_none());
    report
}

pub(super) fn run_admitted<B: Backend>(
    request: &Request,
    action: &PodxtReview,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<Report, String> {
    let bridges = discover(trace, inventory)?;
    let mut candidates = list(&bridges).units;
    let index = select(request, &candidates)?[0];
    let mut row = candidates.swap_remove(index);
    let bridge = crate::cli_device::bridge_for(&bridges, index);
    let stopping = || backend.stopping();
    let result = trace.observe_device(|| {
        let location = bridge.location.as_ref().ok_or_else(|| {
            Failure::refused(
                bridge
                    .detail
                    .as_deref()
                    .unwrap_or("Device route unavailable."),
            )
        })?;
        let lease = backend.begin()?;
        if stopping() {
            return Err(Failure::cancelled());
        }
        let review = |link: &mut dyn Link| on_link(link, action, &stopping, trace);
        let result = match action {
            PodxtReview::CurrentStore | PodxtReview::Store(..) => {
                backend.with_podxt_edit_store_link(&lease, location, trace, review)
            }
            _ => backend.with_link(&lease, location, ProductProfile::PodxtLive, trace, review),
        }?;
        // Once a store is dispatched, its verified result takes precedence
        // over a late stop, as it does for the #360 original-slot store.
        if stopping() && !matches!(action, PodxtReview::Store(..)) {
            return Err(Failure::cancelled());
        }
        Ok(result)
    });

    let (disposition, error) = match result {
        Ok(detail) => {
            row.state = State::Verified;
            row.firmware = Some(crate::identity_stage::BRIDGE_VERSION.into());
            row.detail = Some(detail);
            if let PodxtReview::Store(slot, _) = action {
                row.stored_slot = Some(slot.slot_name());
            }
            (Disposition::Applied, None)
        }
        Err(failure) => {
            row.state = failure.state;
            row.detail = Some(failure.detail);
            let disposition = match failure.state {
                State::Refused
                    if !matches!(
                        action,
                        PodxtReview::CurrentBackup(_) | PodxtReview::WholeToneBackup(_)
                    ) =>
                {
                    Disposition::Blocked
                }
                State::Cancelled => Disposition::Cancelled,
                _ => Disposition::Failed,
            };
            (
                disposition,
                Some("PODxt Live command stopped. See the unit result.".into()),
            )
        }
    };
    trace.podxt_action(action.intent(), disposition);
    if disposition == Disposition::Cancelled && matches!(action, PodxtReview::Store(..)) {
        trace.podxt_action(PodxtAction::CancelStore, disposition);
    }
    Ok(Report {
        units: vec![row],
        error,
    })
}

fn read_playing(
    session: &mut Session<&mut dyn Link>,
    stopping: &dyn Fn() -> bool,
) -> Result<EditorBuffer, Failure> {
    let mut outstanding = false;
    podxt::get_editor_buffer_tracking_reply(session, stopping, &mut outstanding).map_err(|error| {
        if stopping() {
            Failure::cancelled()
        } else if outstanding {
            incomplete(format!(
                "{error} A PODxt reply may still be pending. Reconnect the PODxt Live."
            ))
        } else {
            incomplete(error)
        }
    })
}

fn on_link(
    link: &mut dyn Link,
    action: &PodxtReview,
    stopping: &dyn Fn() -> bool,
    trace: &Trace,
) -> Result<String, Failure> {
    let mut log = trace.clone();
    let mut session = Session::new(link, &ReviewPolicy, &mut log);
    session.log_packets = false;
    let playing = read_playing(&mut session, stopping)?;
    let channel = playing.channel;
    let playing_name = playing.tone.name();
    match action {
        PodxtReview::Locker(target) => {
            let stored =
                podxt::read_stored_tone_tracking_saves(&mut session, *target, stopping, &mut false);
            if stopping() {
                return Err(Failure::cancelled());
            }
            let stored = stored
                .map_err(incomplete)?
                .ok_or_else(|| incomplete("No complete addressed tone reply arrived."))?;
            let target_tone = TonePayload::from_dump(&stored.tone).map_err(incomplete)?;
            let active_tone = TonePayload::from_dump(&playing.tone).map_err(incomplete)?;
            let mut detail = format!(
                "Select {} ({:?}) on the PODxt. Switch channel is not approved in the Locker review.",
                target.label(),
                target_tone.name(),
            );
            if let Some(warning) = podxt_channel_link_warning(
                *target,
                target_tone.as_bytes(),
                Some(active_tone.as_bytes()),
            ) {
                detail.push(' ');
                detail.push_str(&warning);
            }
            Ok(detail)
        }
        PodxtReview::CurrentStore => {
            let mut detail = format!("Store to POD · {} · {playing_name:?}", channel.slot_name());
            if !crate::hardware_gates::podxt_replacement_store_approved() {
                detail.push(' ');
                detail.push_str(crate::hardware_gates::PODXT_STORE_APPROVAL_REQUIRED);
            }
            Ok(detail)
        }
        PodxtReview::CurrentBackup(directory) => {
            let prepared =
                podxt_current_store::prepare(Some(directory), channel, Some(&playing.tone))
                    .map_err(Failure::refused)?;
            Ok(format!(
                "Current-store backup verified for {}. Backup tone {:?}; playing tone {:?}.",
                channel.slot_name(),
                prepared.original_name(),
                prepared.candidate_name(),
            ))
        }
        PodxtReview::WholeToneBackup(directory) => {
            let backup = podxt::verify_tone_backup(directory, channel).map_err(Failure::refused)?;
            Ok(format!(
                "Whole-tone backup verified for {} and backup tone {:?}.",
                channel.slot_name(),
                backup.tone_name(),
            ))
        }
        PodxtReview::Store(slot, directory) => {
            if channel != *slot {
                return Err(Failure::refused(format!(
                    "The playing channel is {}. Confirmed store destination {} must match it.",
                    channel.slot_name(),
                    slot.slot_name(),
                )));
            }
            let prepared =
                podxt_current_store::prepare(directory.as_deref(), channel, Some(&playing.tone));
            if directory.is_some() {
                trace.podxt_action(
                    PodxtAction::VerifyCurrentStoreBackup,
                    if prepared.is_ok() {
                        Disposition::Applied
                    } else {
                        Disposition::Failed
                    },
                );
            }
            if directory.is_none() {
                trace.podxt_action(PodxtAction::PrepareCurrentStore, Disposition::Applied);
            }
            let prepared = prepared.map_err(Failure::refused)?;
            let fresh = read_playing(&mut session, stopping)?;
            if fresh.channel != channel
                || TonePayload::from_dump(&fresh.tone).map_err(incomplete)?
                    != TonePayload::from_dump(&playing.tone).map_err(incomplete)?
            {
                return Err(Failure::refused(
                    "The playing channel or tone changed. Review it again.",
                ));
            }
            let phrase = prepared.confirmation();
            let confirmation = prepared.confirm(&phrase).map_err(Failure::refused)?;
            store::store_on(
                session.link,
                confirmation,
                &StoreControl::default(),
                stopping,
                trace,
            )?;
            Ok(format!(
                "Slot {} acknowledged and verified byte for byte.",
                slot.slot_name()
            ))
        }
    }
}
