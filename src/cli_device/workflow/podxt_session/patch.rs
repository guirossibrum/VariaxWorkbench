use super::*;
use crate::{
    cli_device::podxt_session::SaveDecision,
    pod_preset::PodTone,
    podxt_edit_buffer::{self as patch, Command, Exchange, Policy},
    session_log::{PodxtAction, PodxtCommandInput},
};

pub(super) fn run<B: Backend>(
    editor: &mut EditSession,
    command: Command,
    decision: SaveDecision<'_>,
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<String, (Disposition, String)> {
    let result = run_if_unlocked(Gate::CurrentSettingsRead, || {
        Ok(transfer(
            editor, command, decision, unit, trace, inventory, backend,
        ))
    })
    .map_err(|error| (Disposition::Blocked, error))?;
    result.map_err(|error| {
        let disposition = match error.state {
            State::Refused | State::Unverified => Disposition::Blocked,
            State::Cancelled => Disposition::Cancelled,
            _ => Disposition::Failed,
        };
        (disposition, error.detail)
    })
}

fn transfer<B: Backend>(
    editor: &mut EditSession,
    command: Command,
    decision: SaveDecision<'_>,
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<String, Failure> {
    if command.sends(&editor.swap) {
        patch::send_admission().map_err(Failure::refused)?;
    }
    let current = editor.current_patch().map_err(incomplete)?;
    if current.is_none() && !matches!(command, Command::Get) {
        return Err(Failure::refused("Read or enter a PODxt tone first."));
    }
    let bridges = discover(trace, inventory).map_err(incomplete)?;
    let index = select_units(Some(DeviceFamily::PodXt), unit, &list(&bridges).units)
        .map_err(incomplete)?[0];
    let attachment = crate::cli_device::bridge_for(&bridges, index)
        .location
        .as_ref()
        .ok_or_else(|| Failure::refused("The PODxt Live route is unavailable."))?;
    if editor
        .playing
        .as_ref()
        .is_some_and(|playing| &playing.attachment != attachment)
    {
        return Err(Failure::refused(
            "The PODxt attachment changed. Start a new edit session.",
        ));
    }
    let lease = backend.begin()?;
    let exchange = |command: Exchange<'_>| {
        trace.observe_device(|| {
            backend.with_link(
                &lease,
                attachment,
                ProductProfile::PodxtLive,
                trace,
                |link| {
                    let mut logger = trace.clone();
                    let mut session =
                        line6_devices::session::Session::new(link, &Policy, &mut logger);
                    session.log_packets = false;
                    command
                        .run(&mut session, || backend.stopping(), &mut false)
                        .map_err(incomplete)
                },
            )
        })
    };
    transfer_with(editor, command, decision, trace, exchange)
}

pub(super) fn transfer_with(
    editor: &mut EditSession,
    command: Command,
    decision: SaveDecision<'_>,
    trace: &Trace,
    exchange: impl Fn(Exchange<'_>) -> Result<Option<TonePayload>, Failure>,
) -> Result<String, Failure> {
    if command.sends(&editor.swap) {
        patch::send_admission().map_err(Failure::refused)?;
    }
    let current = editor.current_patch().map_err(incomplete)?;
    if current.is_none() && !matches!(command, Command::Get) {
        return Err(Failure::refused("Read or enter a PODxt tone first."));
    }
    let read =
        || exchange(Exchange::Request)?.ok_or_else(|| incomplete("Missing edit-buffer reply."));
    let send = |tone: &PodTone| {
        let payload = patch::encode(tone).map_err(incomplete)?;
        exchange(Exchange::Send(&payload)).map(|_| ())
    };

    match command {
        Command::Get => {
            let packs = editor.playing.as_ref().map(|playing| playing.current.packs);
            let (incoming, unavailable_models) =
                patch::decode_get(&read()?, packs).map_err(incomplete)?;
            let decision = decide(editor, decision, current.as_ref(), trace);
            let accepted = matches!(decision, Ok(true));
            let payload =
                patch::get_followup(&incoming, current.as_ref(), accepted).map_err(incomplete)?;
            let sent = exchange(Exchange::Send(&payload));
            if !accepted {
                sent?;
                return decision.and(Err(Failure::cancelled()));
            }
            editor.manual = Some(incoming);
            editor.manual_dirty = false;
            sent?;
            if unavailable_models.is_empty() {
                Ok("Current edit buffer opened as a manual tone.".into())
            } else {
                for action in [
                    PodxtAction::ReportGetEditBufferModels,
                    PodxtAction::ContinueGetEditBufferModels,
                    PodxtAction::GetEditBufferModelPacksLink,
                ] {
                    trace.podxt_command(action, PodxtCommandInput::Cli, Disposition::Applied);
                }
                Ok(format!(
                    "Current edit buffer opened as a manual tone. Substituted unavailable models: {}. Model Packs: {}",
                    unavailable_models.join(", "),
                    patch::MODEL_PACKS_URL,
                ))
            }
        }
        Command::Send => {
            send(&current.expect("checked current"))?;
            Ok("Current tone sent to the edit buffer.".into())
        }
        Command::Swap(action) => {
            let current = current.expect("checked current");
            if let Some(replacement) = editor.swap.apply(action, &current).map_err(incomplete)? {
                apply(editor, replacement.clone())?;
                send(&replacement)?;
            }
            Ok("Swap Buffer command applied.".into())
        }
    }
}

fn apply(editor: &mut EditSession, tone: PodTone) -> Result<(), Failure> {
    if editor.manual.is_some() {
        editor.manual = Some(tone);
        editor.manual_dirty = true;
    } else if let Some(playing) = &mut editor.playing {
        let payload = patch::encode(&tone).map_err(incomplete)?;
        editor
            .drafts
            .mark_unsynchronized(playing.current.channel, payload);
        playing.patch_models = Some(tone);
    }
    Ok(())
}

fn decide(
    editor: &EditSession,
    decision: SaveDecision<'_>,
    current: Option<&PodTone>,
    trace: &Trace,
) -> Result<bool, Failure> {
    if !editor.manual_dirty && !matches!(decision, SaveDecision::Keep) {
        return Ok(true);
    }
    let (action, result) = match decision {
        SaveDecision::SaveTo(path) => (
            PodxtAction::SaveBeforeGetEditBuffer,
            current
                .ok_or_else(|| Failure::refused("No current tone to save."))
                .and_then(|tone| {
                    tone.save_copy(std::path::Path::new(path))
                        .map_err(|error| incomplete(error.detail()))
                })
                .map(|()| true),
        ),
        SaveDecision::Discard => (PodxtAction::DiscardBeforeGetEditBuffer, Ok(true)),
        SaveDecision::Default | SaveDecision::Keep => (PodxtAction::CancelGetEditBuffer, Ok(false)),
    };
    let disposition = match result {
        Ok(true) => Disposition::Applied,
        Ok(false) => Disposition::Cancelled,
        Err(_) => Disposition::Failed,
    };
    trace.podxt_command(action, PodxtCommandInput::Cli, disposition);
    result
}
