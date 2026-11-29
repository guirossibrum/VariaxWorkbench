use super::*;
use crate::{
    cli_device::{
        podxt_edit::intent,
        podxt_session::{Send, Session as EditSession},
    },
    hardware_gates::PodxtEditorWrite,
};
use line6_devices::family::podxt::{self, EditorBuffer, EditorEdit, LiveTarget};

pub(in crate::cli_device) struct Playing {
    attachment: Location,
    original: EditorBuffer,
    current: EditorBuffer,
}

pub(in crate::cli_device) fn send<B: Backend>(
    editor: &mut EditSession,
    send: Send,
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
) -> Result<String, (Disposition, String)> {
    let mut queued = Vec::new();
    let result = PodxtEditorWrite::run(|| {
        run_if_unlocked(Gate::CurrentSettingsRead, || {
            if matches!(send, Send::Undo) && editor.playing.is_none() {
                return Ok(Err(Failure::refused(
                    "There is no captured playing snapshot to Undo.",
                )));
            }
            let bridges = discover(trace, inventory)?;
            let candidates = list(&bridges).units;
            let index = select_units(Some(DeviceFamily::PodXt), unit, &candidates)?[0];
            let bridge = &bridges[index / 2];
            let result = trace.observe_device(|| {
                let attachment = bridge.location.as_ref().ok_or_else(|| {
                    Failure::refused(
                        bridge
                            .detail
                            .as_deref()
                            .unwrap_or("Device route unavailable."),
                    )
                })?;
                if editor
                    .playing
                    .as_ref()
                    .is_some_and(|playing| &playing.attachment != attachment)
                {
                    return Err(Failure::refused(
                        "The PODxt attachment changed. Start a new session to edit it.",
                    ));
                }
                let lease = backend.begin()?;
                let (before, after) = backend.with_link(
                    &lease,
                    attachment,
                    ProductProfile::PodxtLive,
                    trace,
                    |link| {
                        on_link(
                            link,
                            send,
                            editor,
                            &|| backend.stopping(),
                            trace,
                            &mut queued,
                        )
                    },
                )?;
                if backend.stopping() {
                    return Err(Failure::cancelled());
                }
                Ok((attachment.clone(), before, after))
            });
            Ok(result)
        })
    });

    let (attachment, before, after) = match result {
        Ok(Ok(result)) => result,
        Ok(Err(failure)) => {
            let disposition = match failure.state {
                State::Refused | State::Unverified => Disposition::Blocked,
                State::Cancelled => Disposition::Cancelled,
                _ => Disposition::Failed,
            };
            for (control, old, requested) in queued {
                trace.podxt_control(
                    control,
                    intent(true, control)(Some(old), Some(requested)),
                    disposition,
                );
            }
            return Err((disposition, failure.detail));
        }
        Err(error) => return Err((Disposition::Blocked, error)),
    };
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
            intent(true, control)(Some(old), Some(observed)),
            Disposition::Applied,
        );
    }
    let playing = editor.playing.get_or_insert_with(|| Playing {
        attachment,
        original: before.clone(),
        current: before.clone(),
    });
    editor
        .drafts
        .record_edit(&playing.original, &before, &after);
    let channel = after.channel.label();
    playing.current = after;
    editor.targets.clear();
    let mut message = match send {
        Send::Apply => {
            if editor.drafts.counts().0 != 0 {
                format!(
                    "{channel}: staged edit verified by read-back. The playing tone has an unsaved draft."
                )
            } else {
                format!("{channel}: staged edit verified by read-back. No pending channel draft.")
            }
        }
        Send::Undo => format!("{channel}: original playing snapshot verified byte for byte."),
    };
    if !readback.is_empty() {
        message.push('\n');
        message.push_str(&readback.join("\n"));
    }
    Ok(message)
}

fn on_link(
    link: &mut dyn Link,
    send: Send,
    editor: &EditSession,
    stopping: &dyn Fn() -> bool,
    trace: &Trace,
    queued: &mut Vec<(podxt::LiveControl, u16, u16)>,
) -> Result<(EditorBuffer, EditorBuffer), Failure> {
    let policy = PodxtEditorWrite;
    podxt::check_editor_write(|operation| policy.allows(operation)).map_err(Failure::refused)?;
    let mut log = trace.clone();
    let mut session = Session::new(link, &policy, &mut log);
    session.log_packets = false;
    let mut outstanding = false;
    let before = podxt::get_editor_buffer_tracking_reply(&mut session, stopping, &mut outstanding)
        .map_err(|error| {
            if stopping() {
                Failure::cancelled()
            } else if outstanding {
                incomplete(format!(
                    "{error} A PODxt reply may still be pending. Reconnect the PODxt Live."
                ))
            } else {
                incomplete(error)
            }
        })?;
    if let Some(playing) = &editor.playing {
        if before.channel != playing.current.channel || before.packs != playing.current.packs {
            return Err(Failure::refused(
                "The playing channel or pack set changed. Start a new session to edit it.",
            ));
        }
        if !before.tone.same_tone(&playing.current.tone)
            || before.tone.raw[23..39] != playing.current.tone.raw[23..39]
        {
            return Err(Failure::refused(
                "The playing tone changed outside this session. Read the buffer before editing again.",
            ));
        }
    }
    let result = match send {
        Send::Apply => apply(
            &mut session,
            &before,
            &editor.targets,
            stopping,
            trace,
            queued,
        ),
        Send::Undo => {
            let snapshot = &editor.playing.as_ref().expect("Undo has snapshot").original;
            podxt::edit_editor_buffer(&mut session, &before, EditorEdit::Undo(snapshot), stopping)
                .map_err(incomplete)
        }
    };
    let after = result.map_err(|failure| {
        if stopping() {
            let mut failure = Failure::cancelled();
            failure
                .detail
                .push_str(" Read the playing buffer before retrying an interrupted send.");
            failure
        } else {
            failure
        }
    })?;
    Ok((before, after))
}

fn apply(
    session: &mut Session<&mut dyn Link>,
    before: &EditorBuffer,
    targets: &[LiveTarget],
    stopping: &dyn Fn() -> bool,
    trace: &Trace,
    queued: &mut Vec<(podxt::LiveControl, u16, u16)>,
) -> Result<EditorBuffer, Failure> {
    *queued = before.preview_controls(targets).map_err(Failure::refused)?;
    for &(control, old, requested) in &*queued {
        trace.podxt_control(
            control,
            intent(true, control)(Some(old), Some(requested)),
            Disposition::Queued,
        );
    }
    podxt::apply_staged_editor_buffer(session, before, targets, stopping).map_err(incomplete)
}
