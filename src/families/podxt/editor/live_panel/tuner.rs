use super::*;
use variax_workbench::ui::tuner_popup::{
    TunerAction, TunerNote, TunerPopup, TunerReading as DisplayReading, TunerState,
};

// Switch path: Open the PODxt Live tuner from a pedal-started notice
// The auto-open worker would take over a pedal-started tuner session.
// #314 keeps pedal-started sessions independent of the toolbar session.
const DEVICE_TUNER_AUTO_OPEN_LOCKED: bool = true;

pub(super) const SHORTCUT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::T);

/// One completed note/deviation pair, stamped by the read worker on receipt.
#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub(super) pair: TunerReading,
    pub(super) received_at: Instant,
}

impl Sample {
    fn display(self) -> DisplayReading<'static> {
        let note = match self.pair.note.map(podxt::tuner_note_name) {
            None => TunerNote::Missing,
            Some("-") => TunerNote::NoSignal,
            Some(note) => TunerNote::Named(note),
        };
        DisplayReading {
            note,
            cents: self.pair.deviation.map(|raw| raw as i16),
            received_at: self.received_at,
        }
    }
}

#[derive(Default)]
enum State {
    #[default]
    Hidden,
    Running {
        detached: bool,
    },
    Stopped,
    Disconnected,
    Error(String),
}

#[derive(Default)]
pub(super) struct Tuner {
    log: Option<CommandLog>,
    popup: TunerPopup,
    state: State,
    pending_device_open: bool,
    dismiss_after_stop: Option<PodxtCommandInput>,
    restore_focus: bool,
    #[cfg(test)]
    pub(super) presentation_time: Option<Instant>,
}

/// Only ordinary cancellation is quiet. An error that also reports failed
/// cleanup needs to survive a Stop request.
pub(super) fn read_cancelled(result: &Result<(), String>) -> bool {
    result.as_ref().is_err_and(|error| {
        matches!(
            error.as_str(),
            "PODxt read cancelled." | "PODxt Live operation cancelled."
        )
    })
}

impl Tuner {
    pub(super) fn with_preferences(path: Option<&Path>) -> Self {
        Self {
            popup: TunerPopup::with_preferences(path),
            ..Self::default()
        }
    }

    pub(super) fn is_open(&self) -> bool {
        !matches!(self.state, State::Hidden)
    }

    pub(super) fn device_notice(&mut self, active: bool) {
        self.pending_device_open = !DEVICE_TUNER_AUTO_OPEN_LOCKED && active && !self.is_open();
    }

    #[cfg(any(
        test,
        target_os = "linux",
        target_os = "macos",
        all(windows, feature = "usb")
    ))]
    pub(super) fn pending_device_open(&self) -> bool {
        self.pending_device_open
    }

    pub(super) fn toggle_close(
        &mut self,
        ctx: &egui::Context,
        worker: Option<&Worker>,
        input: PodxtCommandInput,
    ) -> bool {
        if !self.is_open() {
            return false;
        }
        if let State::Running { detached: false } = self.state {
            self.stop(worker.expect("an active tuner owns the read worker"), input);
        } else if !matches!(self.state, State::Running { .. }) {
            self.dismiss(ctx, input);
        }
        ctx.request_repaint();
        true
    }

    fn stop(&mut self, worker: &Worker, input: PodxtCommandInput) {
        if !worker.stop.load(Ordering::Acquire) {
            self.dismiss_after_stop = Some(input);
            worker.cancel_action(PodxtAction::StopTuner, Some(input));
        }
    }

    pub(super) fn started(&mut self, result: Result<(), String>, log: Option<CommandLog>) {
        self.log = log;
        self.pending_device_open = false;
        self.dismiss_after_stop = None;
        self.state = match result {
            Ok(()) => State::Running { detached: false },
            Err(error) => State::Error(error),
        };
    }

    pub(super) fn detach(&mut self) {
        self.pending_device_open = false;
        if let State::Running { detached } = &mut self.state {
            *detached = true;
        }
    }

    pub(super) fn finished(
        &mut self,
        ctx: &egui::Context,
        stop_requested: bool,
        result: Result<(), String>,
    ) {
        let State::Running { detached } = self.state else {
            return;
        };
        let cancelled = stop_requested && read_cancelled(&result);
        let input = self.dismiss_after_stop.take();
        let close =
            (input.is_some() || !detached && !stop_requested) && (result.is_ok() || cancelled);
        if close {
            if let Some(input) = input {
                self.dismiss(ctx, input);
            } else {
                self.log = None;
                self.state = State::Hidden;
                self.restore_focus = true;
            }
            return;
        }
        self.state = match result {
            Err(error) if !cancelled => State::Error(error),
            _ if detached => State::Disconnected,
            _ => State::Stopped,
        };
    }

    fn presentation<'a>(state: &'a State, worker: Option<&Worker>) -> Option<TunerState<'a>> {
        Some(match state {
            State::Hidden => return None,
            State::Running { detached } => {
                // The live panel retains this exact worker until join. A
                // replacement attachment cannot provide samples to this run.
                let worker = worker.expect("an active tuner owns the read worker");
                if *detached || worker.stop.load(Ordering::Acquire) {
                    TunerState::Stopping
                } else if let Some(sample) = worker.snapshot.lock().expect("snapshot mutex").tuner {
                    TunerState::Listening {
                        reading: Some(sample.display()),
                    }
                } else {
                    TunerState::Starting
                }
            }
            State::Stopped => TunerState::Stopped,
            State::Disconnected => TunerState::Disconnected,
            State::Error(error) => TunerState::Error(error),
        })
    }

    fn dismiss(&mut self, ctx: &egui::Context, input: PodxtCommandInput) {
        let operation = self
            .log
            .take()
            .map_or_else(|| diagnostics::operation(ctx), |log| log.operation);
        operation.podxt_command(PodxtAction::DismissTuner, input, Disposition::Accepted);
        self.state = State::Hidden;
        self.restore_focus = true;
    }

    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        worker: Option<&Worker>,
        focus_target: &egui::Response,
    ) {
        if std::mem::take(&mut self.restore_focus) {
            self.popup.restore_focus(focus_target);
        }
        let Some(state) = Self::presentation(&self.state, worker) else {
            return;
        };
        #[cfg(test)]
        let action = match self.presentation_time {
            Some(now) => self.popup.show_at_with_input(ctx, state, now),
            None => self.popup.show_with_input(ctx, state),
        };
        #[cfg(not(test))]
        let action = self.popup.show_with_input(ctx, state);
        match action {
            Some((TunerAction::Stop, input)) => {
                self.stop(
                    worker.expect("tuner stop requires an active worker"),
                    input.into(),
                );
                ctx.request_repaint();
            }
            Some((TunerAction::Dismiss, input)) => {
                self.dismiss(ctx, input.into());
                self.popup.restore_focus(focus_target);
                self.restore_focus = false;
                ctx.request_repaint();
            }
            None => {}
        }
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(super) fn run_on_receiver(
    ingress: &detection::PodxtSaveIngress,
    attachment: &detection::AttachmentKey,
    stop: &Arc<AtomicBool>,
    reply_pending: &Arc<AtomicBool>,
    log: &TraceOperation,
    publish: impl FnMut(ReadUpdate) + Send + 'static,
) -> Option<Result<(), String>> {
    use detection::ordered::AfterExchange;
    use variax_workbench::device_stream::PodxtEditorReadPolicy;

    let worker_stop = Arc::clone(stop);
    let pending = Arc::clone(reply_pending);
    ingress
        .ordered
        .submit_retained(
            attachment,
            PodxtEditorReadPolicy(ReadCommand::Tuner),
            Some(log.clone()),
            Duration::ZERO,
            || stop.load(Ordering::Acquire),
            move |session, listener| {
                let cancelled = || worker_stop.load(Ordering::Acquire);
                let result = hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
                    hardware_gates::run_if_unlocked(Gate::CurrentSettingsRead, || {
                        check_session_admission(cancelled, &pending)?;
                        podxt::tuner_on_verified_session(session, cancelled, publish, |notice| {
                            // The ordered receive observer already queues saves.
                            if !matches!(notice, podxt::FollowNotice::Save(_)) {
                                listener.observe_follow(notice, Instant::now());
                            }
                        })
                    })
                });
                // Ordinary cancellation includes successful tuner-off. Return it
                // as the operation outcome without releasing the shared link.
                if read_cancelled(&result) {
                    Ok(AfterExchange::Retain(result))
                } else {
                    result.map(|()| AfterExchange::Retain(Ok(())))
                }
            },
        )
        .map(|result| result.and_then(|outcome| outcome))
}
