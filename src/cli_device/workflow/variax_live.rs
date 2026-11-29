use super::*;
use crate::{
    cli_device::variax_live::Mode,
    document::EditorDocument,
    preset::PresetFile,
    session_log::{EditorAction, LiveStage},
    variax_live_buffer::{BufferWrite, DEBOUNCE, PreparedSend, Previous},
};
use line6_devices::family::variax::procedures::{self, Image};

pub(in crate::cli_device) struct Baseline {
    location: Location,
    slot: Option<(usize, usize)>,
    model: PresetFile,
    image: Box<Image>,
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
        |model, previous| {
            let preferences = crate::session_log::default_data_root()
                .map(|root| root.join("editor-preferences.txt"));
            crate::variax_live_buffer::prepare_send(preferences.as_deref(), model, previous)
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
    prepare: impl FnOnce(&PresetFile, Option<&Previous>) -> Result<PreparedSend, String>,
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
        let bridge = &bridges[index / 2];
        let location = bridge.location.as_ref().ok_or_else(|| {
            Failure::refused(
                bridge
                    .detail
                    .as_deref()
                    .unwrap_or("The device route is unavailable."),
            )
        })?;
        let previous = prior
            .filter(|prior| {
                matches!(mode, Mode::Automatic) && prior.location == *location && prior.slot == slot
            })
            .map(|prior| Previous::new(prior.image, &prior.model, model));

        let lease = backend.begin()?;
        let stopping = || backend.stopping();
        if previous.is_some() && !stopping() {
            // Like the editor, wait before dispatching a same-selection update.
            // Explicit session commands run to completion before the next line.
            std::thread::sleep(DEBOUNCE);
        }
        if stopping() {
            return Err(Failure::cancelled());
        }
        let program = prepare(model, previous.as_ref()).map_err(Failure::refused)?;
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
        let admitted = trace.observe_device(|| backend.verify_guitar(&lease, location, trace))?;
        if let Some(notice) = admitted.notice {
            return Err(Failure {
                state: State::Unverified,
                detail: notice.message(),
            });
        }
        #[cfg(feature = "usb")]
        backend.before_variax_reopen();
        if stopping() {
            return Err(Failure::cancelled());
        }
        let image = trace.observe_device(|| {
            backend.with_link(&lease, location, ProductProfile::Variax600, trace, |link| {
                let mut log = trace.clone();
                let mut session = Session::new(link, &BufferWrite, &mut log);
                session.log_packets = false;
                send_buffer(&mut session, &program, previous.as_ref(), &stopping)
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
        Ok("Sent the guitar working buffer. Document changes still require a save.\n".into())
    })();
    let disposition = match &result {
        Ok(_) => Disposition::Applied,
        Err(failure) if failure.state == State::Cancelled => Disposition::Cancelled,
        Err(failure) if matches!(failure.state, State::Refused | State::Unverified) => {
            Disposition::Blocked
        }
        Err(_) => Disposition::Failed,
    };
    trace.variax_editor(EditorAction::CommandResult { command }, disposition);
    result.map_err(|failure| failure.detail)
}

fn send_buffer<L: Link>(
    session: &mut Session<L>,
    program: &PreparedSend,
    previous: Option<&Previous>,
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
    match program.send_on(session, previous, stopping) {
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
