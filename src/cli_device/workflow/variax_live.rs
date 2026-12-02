use super::*;
use crate::{
    cli_device::variax_live::Mode,
    document::EditorDocument,
    preset::PresetFile,
    session_log::{EditorAction, LiveStage},
    variax_live_buffer::{BufferWrite, PreparedSend, Previous, send_tone, tone_only_change},
};
use line6_devices::family::variax::procedures::{self, Image};

pub(in crate::cli_device) struct Baseline {
    location: Location,
    slot: Option<(usize, usize)>,
    model: PresetFile,
    image: Box<Image>,
}

enum Send {
    Program(Box<PreparedSend>),
    Tone(f32),
}

#[cfg(not(test))]
pub(in crate::cli_device) fn run_native(
    request: (Option<&str>, Mode),
    document: &EditorDocument,
    baseline: &mut Option<Baseline>,
    trace: &Trace,
) -> Result<String, String> {
    run(
        request,
        document,
        baseline,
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
    baseline: &mut Option<Baseline>,
    trace: &Trace,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
    prepare: impl FnOnce(&PresetFile, Option<&Previous>, Option<f32>) -> Result<Send, String>,
) -> Result<String, String> {
    let (unit, mode) = request;
    let command = mode.command();
    let slot = document.selection();
    let prior = baseline.take();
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

        let model = document
            .selected_preset()
            .filter(|model| model.is_legacy_electric())
            .ok_or_else(|| Failure::refused("Select a legacy electric Variax model first."))?;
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
            *baseline = prior;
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
        let program = prepare(model, previous.as_ref(), tone).map_err(Failure::refused)?;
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
                backend.with_link(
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
        if let Some(notice) = admitted.notice {
            return Err(Failure {
                state: State::Unverified,
                detail: notice.message(),
            });
        }
        #[cfg(feature = "usb")]
        if !location.standalone_variax {
            backend.before_variax_reopen();
        }
        if stopping() {
            return Err(Failure::cancelled());
        }
        let image = trace.observe_device(|| {
            backend.with_link(&lease, location, ProductProfile::Variax600, trace, |link| {
                let mut log = trace.clone();
                let mut session = Session::new(link, &BufferWrite, &mut log);
                session.log_packets = false;
                send_buffer(&mut session, &program, previous.as_ref(), trace, &stopping)
            })
        })?;
        if stopping() {
            return Err(stopped());
        }
        *baseline = Some(Baseline {
            location: location.clone(),
            slot,
            model: model.clone(),
            image: Box::new(image),
        });
        Ok(Some(
            "Sent the guitar working buffer. Document changes still require a save.\n",
        ))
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
    trace.variax_editor(EditorAction::CommandResult { command }, disposition);
    result
        .map(|message| message.expect("sent message").into())
        .map_err(|failure| failure.detail)
}

fn send_buffer<L: Link>(
    session: &mut Session<L>,
    program: &Send,
    previous: Option<&Previous>,
    trace: &Trace,
    stopping: &dyn Fn() -> bool,
) -> Result<Image, Failure> {
    if stopping() {
        return Err(Failure::cancelled());
    }
    procedures::identify(session).map_err(|error| {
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
