use super::*;
use crate::{
    cli_device::variax_live::Mode,
    document::EditorDocument,
    preset::PresetFile,
    session_log::{EditorAction, LiveStage},
    variax_live_buffer::{
        BufferWrite, LibrarianRestoreState, PreparedSend, Previous, librarian_restore_target,
        send_tone, tone_only_change,
    },
};
use line6_devices::family::variax::procedures::{self, Image};

#[derive(Default)]
pub(in crate::cli_device) struct Buffers {
    current: Option<Baseline>,
    audition: Option<Audition>,
}

impl Buffers {
    pub(in crate::cli_device) fn selection_changed(&mut self) {
        self.current = None;
    }
}

struct Audition {
    location: Location,
    retained: Option<Baseline>,
}

struct Baseline {
    location: Location,
    slot: Option<(usize, usize)>,
    model: PresetFile,
    image: Box<Image>,
    tone_sent: bool,
}

enum Send {
    Program(Box<PreparedSend>),
    Tone(f32),
}

#[cfg(not(test))]
pub(in crate::cli_device) fn run_native(
    request: (Option<&str>, Mode),
    document: &EditorDocument,
    buffers: &mut Buffers,
    trace: &Trace,
) -> Result<String, String> {
    run(
        request,
        document,
        buffers,
        trace,
        system_inventory,
        &super::super::native::Native,
        |model, previous, tone| {
            if let Some(position) = tone {
                Ok(Send::Tone(position))
            } else {
                let preferences = crate::session_log::default_data_root()
                    .map(|root| root.join("editor-preferences.txt"));
                crate::variax_live_buffer::prepare_send(preferences.as_deref(), model, previous)
                    .map(|program| Send::Program(Box::new(program)))
            }
        },
    )
}

fn run<B: Backend>(
    request: (Option<&str>, Mode),
    document: &EditorDocument,
    buffers: &mut Buffers,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
    prepare: impl FnOnce(&PresetFile, Option<&Previous>, Option<f32>) -> Result<Send, String>,
) -> Result<String, String> {
    let (unit, mode) = request;
    let command = mode.command();
    let slot = document.selection();
    let audition = match mode {
        Mode::Audition { restore } => Some(restore),
        _ => None,
    };
    let restore = audition == Some(true);
    let prior = if audition.is_some() || matches!(mode, Mode::OpenAudition) {
        None
    } else {
        buffers.current.take()
    };
    let result = (|| {
        for gate in [
            Gate::OsDiscovery,
            Gate::IdentityRequest,
            Gate::DeviceCheckCurrentSettingsRead,
            Gate::CurrentSettingsRead,
            Gate::EditBufferWrite,
        ] {
            run_if_unlocked(gate, || Ok(())).map_err(Failure::refused)?;
        }

        let selected = if restore {
            None
        } else {
            Some(
                document
                    .selected_preset()
                    .filter(|model| model.is_legacy_electric())
                    .ok_or_else(|| {
                        Failure::refused("Select a legacy electric Variax model first.")
                    })?,
            )
        };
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
        let retained = if restore {
            let state = match &buffers.audition {
                Some(audition) => LibrarianRestoreState::Interrupted {
                    retained: audition.retained.as_ref(),
                },
                None => LibrarianRestoreState::Pending,
            };
            Some(
                librarian_restore_target(state, buffers.current.as_ref(), |baseline| {
                    baseline.location == *location
                })
                .ok_or_else(|| {
                    Failure::refused("No retained guitar working buffer for this route.")
                })?,
            )
        } else {
            None
        };
        let model = retained
            .map(|retained| &retained.model)
            .or(selected)
            .expect("the selected or retained model was admitted");
        let slot = retained.map_or(slot, |retained| retained.slot);
        let prior = prior.filter(|prior| {
            matches!(mode, Mode::Automatic) && prior.location == *location && prior.slot == slot
        });
        if let Some(before) = prior.as_ref().map(|prior| &prior.model)
            && (before.as_bytes() == model.as_bytes()
                || before.same_except_disabled_tuning_values(model))
        {
            if before.as_bytes() != model.as_bytes() {
                trace.variax_editor(
                    EditorAction::LiveDispatch {
                        command,
                        stage: LiveStage::Admission,
                    },
                    Disposition::NoOp,
                );
            }
            buffers.current = prior;
            trace.variax_editor(EditorAction::CommandResult { command }, Disposition::NoOp);
            return Ok(None);
        }
        let tone = prior
            .as_ref()
            .and_then(|prior| tone_only_change(&prior.model, model));
        let previous = prior.map(|prior| Previous::new(prior.image, &prior.model, model));

        let lease = backend.begin()?;
        let stopping = || backend.stopping();
        if stopping() {
            return Err(Failure::cancelled());
        }
        let program = match retained {
            // The CC-only path records the adjusted model separately from its image.
            Some(retained) if !retained.tone_sent => PreparedSend::retained(model, *retained.image)
                .map(|program| Send::Program(Box::new(program))),
            _ => prepare(model, previous.as_ref(), tone),
        }
        .map_err(Failure::refused)?;
        let model = model.clone();
        if stopping() {
            return Err(Failure::cancelled());
        }
        trace.variax_editor(
            EditorAction::LiveDispatch {
                command,
                stage: LiveStage::Dispatch,
            },
            Disposition::Accepted,
        );

        if !location.standalone_variax {
            let parent_trace = trace.child(Endpoint::Podxt);
            let parent = parent_trace.observe_device(|| {
                backend.with_status_link(
                    &lease,
                    location,
                    ProductProfile::PodxtLive,
                    &parent_trace,
                    |link| verify_on(link, ProductProfile::PodxtLive, &stopping),
                )
            })?;
            if let Some(notice) = FirmwareNotice::podxt(&parent) {
                return Err(Failure {
                    state: State::Unverified,
                    detail: format!("Bridge identity is unverified. {}", notice.message()),
                });
            }
        }
        let admitted = trace.observe_device(|| backend.verify_guitar(&lease, location, trace))?;
        if let Some(notice) = admitted.notice
            && !(matches!(mode, Mode::Automatic) && notice.variax_500_live_edit_allowed())
        {
            return Err(Failure {
                state: State::Unverified,
                detail: notice.message(),
            });
        }
        let expected_500 = admitted.read_only;
        #[cfg(feature = "usb")]
        if !location.standalone_variax {
            backend.before_variax_reopen();
        }
        if stopping() {
            return Err(Failure::cancelled());
        }
        if audition.is_some()
            && !buffers
                .audition
                .as_ref()
                .is_some_and(|audition| audition.location == *location)
        {
            buffers.audition = Some(Audition {
                location: location.clone(),
                retained: buffers
                    .current
                    .take()
                    .filter(|prior| prior.location == *location),
            });
        }
        buffers.current = None;
        let image = trace.observe_device(|| {
            backend.with_variax_editor_link(&lease, location, trace, |link| {
                let mut log = trace.clone();
                let mut session = Session::new(link, &BufferWrite, &mut log);
                session.log_packets = false;
                send_buffer(
                    &mut session,
                    &program,
                    previous.as_ref(),
                    expected_500,
                    trace,
                    &stopping,
                )
            })
        })?;
        if stopping() {
            return Err(stopped());
        }
        // A completed manual or automatic send establishes a new working
        // buffer. Keep the old restore target until checked release succeeds.
        if audition != Some(false) {
            buffers.audition = None;
        }
        buffers.current = Some(Baseline {
            location: location.clone(),
            slot,
            model,
            image: Box::new(image),
            tone_sent: matches!(program, Send::Tone(_)),
        });
        Ok(Some(if restore {
            "Restored the retained guitar working buffer.\n"
        } else {
            "Sent the guitar working buffer. Document changes still require a save.\n"
        }))
    })();
    let disposition = match &result {
        Ok(None) => return Ok("The guitar working-buffer draft is unchanged.\n".into()),
        Ok(Some(_)) => Disposition::Applied,
        Err(failure) if failure.state == State::Cancelled => Disposition::Cancelled,
        Err(failure) if matches!(failure.state, State::Refused | State::Unverified) => {
            Disposition::Blocked
        }
        Err(_) => Disposition::Failed,
    };
    if let Some(restore) = audition {
        trace.variax_editor(EditorAction::LibrarianAudition { restore }, disposition);
    }
    trace.variax_editor(EditorAction::CommandResult { command }, disposition);
    result
        .map(|message| message.expect("sent message").into())
        .map_err(|failure| failure.detail)
}

fn send_buffer<L: Link>(
    session: &mut Session<L>,
    program: &Send,
    previous: Option<&Previous>,
    expected_500: bool,
    trace: &Trace,
    stopping: &dyn Fn() -> bool,
) -> Result<Image, Failure> {
    if stopping() {
        return Err(Failure::cancelled());
    }
    procedures::identify_checked(session, |identity| {
        if expected_500 {
            procedures::is_variax_500_read_only_identity(identity)
                .then_some(())
                .ok_or_else(|| "Expected Variax 500/700 firmware 3.10 on this attachment.".into())
        } else {
            procedures::check_identity(identity)
        }
    })
    .map_err(|error| {
        if stopping() {
            Failure::cancelled()
        } else {
            Failure {
                state: State::Unverified,
                detail: error,
            }
        }
    })?;
    if stopping() {
        return Err(Failure::cancelled());
    }
    let result = match program {
        Send::Program(program) => program.send_on(session, previous, trace, stopping),
        Send::Tone(position) => send_tone(session, *position, stopping)
            .map(|()| *previous.expect("tone change has a baseline").image),
    };
    match result {
        Ok(_) if stopping() => Err(stopped()),
        Ok(image) => Ok(image),
        Err(detail) if stopping() => {
            let mut failure = stopped();
            failure.detail.push(' ');
            failure.detail.push_str(&detail);
            Err(failure)
        }
        Err(detail) => Err(incomplete(detail)),
    }
}

fn stopped() -> Failure {
    Failure {
        state: State::Cancelled,
        detail: "Guitar operation stopped. The active model could not be confirmed.".into(),
    }
}

#[cfg(test)]
mod tests;
