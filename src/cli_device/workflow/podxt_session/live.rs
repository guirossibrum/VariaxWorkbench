//! Owned Live operations executed on the retained ordered receiver.
use super::*;
use crate::{
    cli_device::podxt_session::SaveDecision,
    podxt_edit_buffer::{Exchange, Policy},
};
use std::sync::atomic::Ordering;

fn stopped() -> bool {
    #[cfg(not(test))]
    {
        crate::cli_device::native::STOP.load(Ordering::Acquire)
    }
    #[cfg(test)]
    {
        false
    }
}

fn disposition(error: Failure) -> (Disposition, String) {
    let state = match error.state {
        State::Refused | State::Unverified => Disposition::Blocked,
        State::Cancelled => Disposition::Cancelled,
        _ => Disposition::Failed,
    };
    (state, error.detail)
}

pub(in crate::cli_device) fn send(
    editor: &mut EditSession,
    send: Send<'_>,
    handle: &super::super::podxt_live::LiveHandle,
    trace: &Trace,
) -> Result<String, (Disposition, String)> {
    let handle = handle.with_trace(trace.clone());
    if let Send::Patch(command, decision) = send {
        return match patch(editor, command, decision, &handle, trace) {
            Ok(message) => Ok(message),
            Err(error) => {
                if error.state == State::Incomplete {
                    editor.playing = None;
                }
                Err(disposition(error))
            }
        };
    }
    if matches!(send, Send::Recover) {
        let generation = handle.current_generation();
        let after = handle.submit_owned(PodxtEditorRead, |session, pending| {
            let mut outstanding = false;
            let result =
                podxt::get_editor_buffer_tracking_reply(session, stopped, &mut outstanding);
            if outstanding {
                pending.store(true, Ordering::Release);
            }
            result
        });
        let after = match after {
            Ok(after) => after,
            Err(error) => {
                if error.state == State::Incomplete {
                    editor.playing = None;
                }
                return Err(disposition(error));
            }
        };
        if generation.is_none() || handle.current_generation() != generation {
            editor.playing = None;
            return Err((
                Disposition::Failed,
                "The PODxt channel changed during recovery. Recover again.".into(),
            ));
        }
        let (attachment, _) = editor
            .follow_context
            .clone()
            .ok_or_else(|| disposition(Failure::refused("The Live attachment is unavailable.")))?;
        let channel = after.channel.label();
        let playing = editor.playing.get_or_insert_with(|| Playing {
            attachment,
            original: after.clone(),
            current: after.clone(),
            patch_models: None,
        });
        if playing.original.channel != after.channel {
            playing.original = after.clone();
        }
        editor.follow_context = Some((playing.attachment.clone(), after.packs));
        editor.drafts.set_history_baseline(&after);
        playing.current = after;
        playing.patch_models = None;
        return Ok(format!(
            "{channel}: edit buffer read. PODxt edit session recovered."
        ));
    }
    let playing = editor.playing.as_ref().ok_or_else(|| {
        disposition(Failure::refused(
            "Enter Live to read the playing buffer before editing.",
        ))
    })?;
    let before = playing.current.clone();
    let original = playing.original.clone();
    let targets = editor.targets.clone();
    let backup = if let Send::WholeTone { backup, replay } = send {
        let prepared = prepare_whole_tone(editor, backup, replay).map_err(disposition)?;
        Some((prepared.backup, prepared.draft.cloned()))
    } else {
        None
    };
    let mut queued = Vec::new();
    match send {
        Send::Apply => queue(&before, &targets, trace, &mut queued, true),
        Send::Control { target, .. } => queue(&before, &[target], trace, &mut queued, false),
        _ => Ok(()),
    }
    .map_err(disposition)?;
    enum Request {
        Apply(Vec<LiveTarget>),
        Control(LiveTarget),
        Undo(EditorBuffer),
        Whole(Box<(VerifiedToneBackup, Option<TonePayload>)>, bool),
    }
    let request = match send {
        Send::Apply => Request::Apply(targets),
        Send::Control { target, .. } => Request::Control(target),
        Send::Undo => Request::Undo(original),
        Send::WholeTone { replay, .. } => {
            let (backup, draft) = backup.expect("whole tone preflight");
            Request::Whole(Box::new((backup, draft)), replay)
        }
        _ => {
            return Err(disposition(Failure::refused(
                "Unsupported retained Live operation.",
            )));
        }
    };
    let whole = matches!(request, Request::Whole(..));
    let generation = handle.current_generation();
    let captured_before = before.clone();
    let run = move |session: &mut Session<'_, &mut dyn Link>, _: &std::sync::atomic::AtomicBool| {
        match request {
            Request::Apply(targets) => podxt::edit_editor_buffer(
                session,
                &captured_before,
                EditorEdit::Send(&targets),
                stopped,
            ),
            Request::Control(target) => podxt::edit_editor_buffer(
                session,
                &captured_before,
                EditorEdit::Controls(&[target]),
                stopped,
            ),
            Request::Undo(original) => podxt::edit_editor_buffer(
                session,
                &captured_before,
                EditorEdit::Undo(&original),
                stopped,
            ),
            Request::Whole(pair, true) => {
                let (_, draft) = *pair;
                let payload = draft.ok_or("The retained draft is unavailable.")?;
                if stopped() {
                    return Err("PODxt draft selection cancelled.".into());
                }
                podxt::send_editor_patch(session, &payload)?;
                Ok(EditorBuffer {
                    tone: payload.edit_dump(),
                    ..captured_before
                })
            }
            Request::Whole(pair, false) => podxt::send_whole_tone(
                session,
                &captured_before,
                WholeToneSource::Current,
                &pair.0,
                stopped,
            ),
        }
    };
    let result = if whole {
        WholeToneWrite::run(|| Ok(handle.submit_owned(WholeToneWrite, run)))
    } else {
        PodxtEditorWrite::run(|| Ok(handle.submit_owned(PodxtEditorWrite, run)))
    };
    let after = match result {
        Ok(Ok(after)) => after,
        other => {
            let error = match other {
                Ok(Err(error)) => disposition(error),
                Err(error) => (Disposition::Blocked, error),
                Ok(Ok(_)) => unreachable!(),
            };
            for (control, old, requested) in queued {
                trace.podxt_control(
                    control,
                    intent(matches!(send, Send::Apply), control)(Some(old), Some(requested)),
                    error.0,
                );
            }
            if error.0 == Disposition::Failed {
                editor.playing = None;
            }
            return Err(error);
        }
    };
    if generation.is_none() || handle.current_generation() != generation {
        for (control, old, requested) in queued {
            trace.podxt_control(
                control,
                intent(matches!(send, Send::Apply), control)(Some(old), Some(requested)),
                Disposition::Failed,
            );
        }
        editor.playing = None;
        return Err((
            Disposition::Failed,
            "The PODxt channel changed during the operation. Recover before editing.".into(),
        ));
    }
    let mut readback = Vec::new();
    for (control, old, requested) in queued {
        let observed = control.read(&after.tone);
        readback.push(format!(
            "{} {} → {} (read-back {})",
            control.name(),
            old,
            requested,
            observed
        ));
        trace.podxt_control(
            control,
            intent(matches!(send, Send::Apply), control)(Some(old), Some(observed)),
            Disposition::Applied,
        );
    }
    let playing = editor.playing.as_mut().expect("live buffer retained");
    editor
        .drafts
        .record_edit(&playing.original, &before, &after);
    let channel = after.channel.label();
    playing.current = after;
    playing.patch_models = None;
    if matches!(send, Send::Apply) {
        editor.targets.clear();
    }
    let mut message = match send {
        Send::Apply => format!("{channel}: staged edit verified by read-back."),
        Send::Control { .. } => format!("{channel}: live control verified by read-back."),
        Send::Undo => format!("{channel}: original playing snapshot verified byte for byte."),
        Send::WholeTone { replay: true, .. } => format!("{channel}: session draft restored."),
        Send::WholeTone { replay: false, .. } => {
            format!("{channel}: whole tone sent and read back.")
        }
        _ => unreachable!(),
    };
    if !readback.is_empty() {
        message.push('\n');
        message.push_str(&readback.join("\n"));
    }
    Ok(message)
}

fn patch(
    editor: &mut EditSession,
    command: crate::podxt_edit_buffer::Command,
    decision: SaveDecision<'_>,
    handle: &super::super::podxt_live::LiveHandle,
    trace: &Trace,
) -> Result<String, Failure> {
    patch::transfer_with(editor, command, decision, trace, |exchange| {
        let payload = match exchange {
            Exchange::Request => None,
            Exchange::Send(payload) => Some(payload.clone()),
        };
        handle.submit_owned(Policy, move |session, pending| {
            let mut outstanding = false;
            let exchange = match &payload {
                Some(payload) => Exchange::Send(payload),
                None => Exchange::Request,
            };
            let result = exchange.run(session, stopped, &mut outstanding);
            if outstanding {
                pending.store(true, Ordering::Release);
            }
            result
        })
    })
}
