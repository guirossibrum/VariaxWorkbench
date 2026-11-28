use super::*;
use variax_workbench::pod_audio::RecordRoute;
use variax_workbench::recording::{ClockSelection, InputSelection};
use variax_workbench::session_log::{Endpoint, RecordingAction as Action, RecordingFormat};

#[cfg(test)]
pub(super) mod tests;

fn route_button_id(route: RecordRoute) -> &'static str {
    match route {
        RecordRoute::SendProcessedGuitar => "route-processed",
        RecordRoute::SendCleanGuitar => "route-clean",
        RecordRoute::SendCleanGuitarReampPlayback => "route-reamp-clean",
        RecordRoute::SendReampPlayback => "route-reamp",
    }
}

fn clock_button_id(clock: ClockSelection) -> &'static str {
    match clock {
        ClockSelection::Unselected => "clock-none",
        ClockSelection::Integer(44_100) => "clock-44100",
        ClockSelection::Integer(48_000) => "clock-48000",
        ClockSelection::Integer(_) => "clock-other",
        ClockSelection::NativePodxt => "clock-native",
    }
}

impl Workbench {
    fn recording_operation(&self) -> Operation {
        self.session_log_panel.log().map_or_else(
            || Operation::begin(Endpoint::Workbench),
            |log| Operation::with_log(log, Endpoint::Workbench),
        )
    }

    fn recording_quit_operation(&self) -> Operation {
        self.close_operation().map_or_else(
            || self.recording_operation(),
            |quit| quit.child(Endpoint::Workbench),
        )
    }

    fn recording_choice(
        &mut self,
        action: Action,
        unchanged: bool,
        apply: impl FnOnce(&mut recording::Panel) -> Result<(), recording::TakeError>,
    ) {
        let result = apply(&mut self.recorder);
        let outcome = match result {
            Ok(()) if unchanged => Disposition::NoOp,
            Ok(()) => Disposition::Applied,
            Err(error) => {
                self.recorder.note(error.to_string());
                Disposition::Blocked
            }
        };
        self.recording_operation().recording(action, outcome);
    }

    fn recording_command<T>(
        &mut self,
        action: Action,
        apply: impl FnOnce(&mut recording::Panel) -> Result<T, recording::TakeError>,
    ) {
        let result = apply(&mut self.recorder);
        let outcome = match result {
            Ok(_) => Disposition::Applied,
            Err(error) => {
                self.recorder.note(error.to_string());
                if matches!(action, Action::CheckExternal) {
                    Disposition::Blocked
                } else {
                    Disposition::Failed
                }
            }
        };
        self.recording_operation().recording(action, outcome);
    }

    fn recording_input(
        &mut self,
        ui: &mut egui::Ui,
        id: &'static str,
        input: InputSelection,
        label: &str,
    ) {
        let unchanged = self.recorder.input() == input;
        if self.record_choice(ui, id, unchanged, label) {
            self.recording_choice(Action::SelectInput { input }, unchanged, |panel| {
                panel.select_input(input)
            });
        }
    }

    pub(super) fn recording_quit_dialog(&mut self, ctx: &egui::Context) {
        if !self.recorder.has_unsaved_take() {
            self.continue_recording_close(ctx);
            return;
        }
        let native = self.recorder.take_can_save_aiff();
        let can_save = self.recorder.take_can_save_wav() || native;
        let save_label = match (native, self.recorder.phase()) {
            (true, recording::Phase::Recording) => "Stop and save AIFF copy…",
            (true, _) => "Save AIFF copy…",
            (false, recording::Phase::Recording) => "Stop and save WAV copy…",
            (false, _) => "Save WAV copy…",
        };
        let mut save = false;
        let mut discard = false;
        let mut cancel = false;
        egui::Window::new("Unsaved offline test take")
            .default_width(560.0)
            .max_width(640.0)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("This test take or its pending capture recovery data has not been fully saved or explicitly discarded.");
                if native {
                    ui.label("Exact-clock AIFF preserves 78125/2. Other software may round this rate; verify imports.");
                }
                ui.label(self.recorder.message());
                ui.horizontal(|ui| {
                    let response = ui.add_enabled(can_save, egui::Button::new(save_label));
                    #[cfg(test)]
                    self.pending_buttons.insert("save", response.rect);
                    save = response.clicked();
                    let response = ui.button("Keep editing");
                    #[cfg(test)]
                    self.pending_buttons.insert("cancel", response.rect);
                    cancel = response.clicked();
                    let response = ui.button("Discard this take");
                    #[cfg(test)]
                    self.pending_buttons.insert("discard", response.rect);
                    discard = response.clicked();
                });
            });
        if cancel {
            self.recording_quit_operation()
                .recording(Action::QuitKeep, Disposition::Cancelled);
            self.cancel_close();
        } else if save {
            let operation = self.recording_quit_operation();
            if self.recorder.phase() == recording::Phase::Recording
                && let Err(error) = self.recorder.stop()
            {
                self.recorder.note(error.to_string());
                operation.recording(save_action(native, true), Disposition::Failed);
                return;
            }
            self.save_recording(ctx, true, operation);
        } else if discard {
            let operation = self.recording_quit_operation();
            match self.recorder.cancel() {
                Ok(()) => {
                    operation.recording(Action::QuitDiscard, Disposition::Applied);
                    self.continue_recording_close(ctx);
                }
                Err(error) => {
                    self.recorder.note(error.to_string());
                    operation.recording(Action::QuitDiscard, Disposition::Failed);
                }
            }
        }
    }

    pub(super) fn recording_window(&mut self, ctx: &egui::Context) {
        if !self.recording_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Offline test recording")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::LEFT_TOP, egui::vec2(24.0, 64.0))
            .show(ctx, |ui| {
                if self.has_prompt() || self.picker.is_open() {
                    ui.disable();
                }
                ui.label(recording::OFFLINE_BANNER);
                let capture_notice = if cfg!(target_os = "macos") {
                    variax_workbench::MAC_CONNECTION_UNAVAILABLE
                } else {
                    variax_workbench::offline_device_notice()
                        .unwrap_or(recording::DEVICE_CAPTURE_LOCKED)
                };
                ui.label(capture_notice);
                ui.label(recording::NO_AUTO_START);
                ui.label(self.recorder.phase_label());
                ui.label(self.recorder.meter_line());
                ui.label(self.recorder.guide_line());
                ui.label(self.recorder.message());
                ui.separator();
                for (route, label) in recording::ROUTE_CHOICES {
                    let unchanged = self.recorder.route() == Some(route);
                    if self.record_choice(ui, route_button_id(route), unchanged, label) {
                        self.recording_choice(Action::SelectRoute { route }, unchanged, |panel| {
                            panel.select_route(route)
                        });
                    }
                }
                for (clock, label) in recording::CLOCK_CHOICES {
                    let unchanged = self.recorder.clock() == clock;
                    if self.record_choice(ui, clock_button_id(clock), unchanged, label) {
                        self.recording_choice(Action::SelectClock { clock }, unchanged, |panel| {
                            panel.select_clock(clock)
                        });
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if self.record_button(ui, "inspect-native-plan", "Inspect PODxt Live plan…") {
                        self.recording_command(
                            Action::InspectPodxt,
                            recording::Panel::inspect_native_plan,
                        );
                    }
                    if self.record_button(ui, "check-external-plan", "Check external interface…")
                    {
                        self.recording_command(
                            Action::CheckExternal,
                            recording::Panel::external_plan_status,
                        );
                    }
                });
                self.recording_input(
                    ui,
                    "input-synthetic",
                    InputSelection::Synthetic,
                    "Synthetic generator",
                );
                if matches!(self.recorder.clock(), ClockSelection::Integer(_)) {
                    self.recording_input(
                        ui,
                        "input-simulated-callback",
                        InputSelection::SimulatedCallback,
                        "Simulated callback test data",
                    );
                }
                #[cfg(target_os = "linux")]
                if self.recorder.clock() == ClockSelection::NativePodxt {
                    self.recording_input(
                        ui,
                        "input-static-podxt-synthetic",
                        InputSelection::StaticPodxtSynthetic,
                        "PODxt static plan + generated test PCM",
                    );
                }
                self.recording_input(ui, "input-file", InputSelection::File, "WAV file");
                if self.record_button(ui, "load-wav", "Load test WAV…") {
                    self.load_recording_wav(ctx);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if self.record_button(ui, "start", "Start") {
                        let outcome = self.arm_recording();
                        self.recording_operation().recording(Action::Start, outcome);
                    }
                    if self.record_button(ui, "feed", "Feed chunk") {
                        self.recording_command(Action::Feed, recording::Panel::feed);
                    }
                    if self.record_button(ui, "stop", "Stop") {
                        self.recording_command(Action::Stop, recording::Panel::stop);
                    }
                    if self.record_button(ui, "cancel", "Cancel") {
                        self.recording_command(Action::Cancel, recording::Panel::cancel);
                    }
                });
                let label = if self.recorder.take_can_save_aiff() {
                    "Save exact-clock AIFF…"
                } else {
                    "Save WAV copy…"
                };
                if self.record_button(ui, "save", label) {
                    self.save_recording(ctx, false, self.recording_operation());
                }
                #[cfg(test)]
                {
                    self.recording_visible = format!(
                        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
                        recording::OFFLINE_BANNER,
                        capture_notice,
                        recording::NO_AUTO_START,
                        self.recorder.phase_label(),
                        self.recorder.meter_line(),
                        self.recorder.guide_line(),
                        self.recorder.message(),
                    );
                }
            });
        self.recording_open = open;
        if !open {
            self.recording_operation()
                .recording(Action::Close, Disposition::Applied);
            self.picker.discard_if(|action| {
                let (action, operation) = match action {
                    PickerAction::LoadRecording { operation } => (Action::LoadWav, operation),
                    PickerAction::SaveRecording {
                        aiff,
                        quit: false,
                        operation,
                    } => (save_action(*aiff, false), operation),
                    _ => return false,
                };
                operation.recording(action, Disposition::Cancelled);
                true
            });
        }
    }

    fn record_choice(
        &mut self,
        ui: &mut egui::Ui,
        id: &'static str,
        selected: bool,
        label: &str,
    ) -> bool {
        let response = ui.selectable_label(selected, label);
        #[cfg(test)]
        self.recording_buttons.insert(id, response.rect);
        #[cfg(not(test))]
        let _ = id;
        response.clicked()
    }

    fn record_button(&mut self, ui: &mut egui::Ui, id: &'static str, label: &str) -> bool {
        let response = ui.button(label);
        #[cfg(test)]
        self.recording_buttons.insert(id, response.rect);
        #[cfg(not(test))]
        let _ = id;
        response.clicked()
    }

    fn arm_recording(&mut self) -> Disposition {
        let Some(route) = self.recorder.route() else {
            self.recorder
                .note("Select a route, an input, and a clock before starting.");
            return Disposition::Blocked;
        };
        let mut attempts = 0;
        let gate = variax_workbench::rig::Session::initial_rig().gate_offline_recording(
            route,
            recording::OFFLINE_ROUTE_PERIOD_BYTES,
            recording::OFFLINE_ROUTE_PERIODS,
            || {
                attempts += 1;
                Ok(())
            },
        );
        #[cfg(test)]
        {
            self.recording_capture_attempts = attempts;
        }
        if attempts != 0 {
            self.recorder
                .note("Capture attempt ran. The take was not started.");
            return Disposition::Blocked;
        }
        match gate {
            Err(error) => {
                self.recorder
                    .note(format!("Route gate refused the take: {error:?}"));
                Disposition::Blocked
            }
            Ok(gate)
                if gate.stream_opened || gate.outbound_len != 0 || !gate.capture_stays_locked =>
            {
                self.recorder.note("Route plan opened a stream or produced outbound bytes. The take was not started.");
                Disposition::Blocked
            }
            Ok(_) => {
                if let Err(error) = self.recorder.start() {
                    self.recorder.note(error.to_string());
                    Disposition::Blocked
                } else {
                    Disposition::Applied
                }
            }
        }
    }

    fn load_recording_wav(&mut self, ctx: &egui::Context) {
        let operation = self.recording_operation();
        if self.recorder.phase() != recording::Phase::Idle {
            self.recorder
                .note("Cancel the current take before loading a file.");
            operation.recording(Action::LoadWav, Disposition::Blocked);
            return;
        }
        let started = self.request_picker(
            ctx,
            PickRequest::OpenWav,
            PickerAction::LoadRecording {
                operation: operation.clone(),
            },
        );
        operation.recording(Action::LoadWav, picker_admission(started));
    }

    pub(super) fn load_recording_from(&mut self, path: Option<PathBuf>, operation: Operation) {
        let Some(path) = path else {
            self.recorder.note("Load cancelled. No file was read.");
            operation.recording(Action::LoadWav, Disposition::Cancelled);
            return;
        };
        let label = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "audio.wav".into());
        let result = recording::read_regular_bytes(
            recording::path_facts(&path),
            recording::TAKE_BYTES_CEILING,
            || fs::read(&path),
        );
        let outcome = match result {
            Ok(bytes) => match self.recorder.load_wav(&label, &bytes) {
                Ok(()) => Disposition::Applied,
                Err(error) => {
                    self.recorder.note(error.to_string());
                    Disposition::Failed
                }
            },
            Err(recording::TakeError::CapExceeded) => {
                self.recorder
                    .note("That file is larger than the offline take ceiling. It was not loaded.");
                Disposition::Failed
            }
            Err(error) => {
                self.recorder.note(error.to_string());
                Disposition::Failed
            }
        };
        operation.recording(Action::LoadWav, outcome);
    }

    fn save_recording(&mut self, ctx: &egui::Context, quit: bool, operation: Operation) {
        let aiff = self.recorder.take_can_save_aiff();
        let action = save_action(aiff, quit);
        if self.recorder.phase() != recording::Phase::Stopped {
            self.recorder.note("Stop the take before saving.");
            operation.recording(action, Disposition::Blocked);
            return;
        }
        let name = if aiff {
            "exact-clock-test-take.aiff"
        } else {
            "offline-test-take.wav"
        };
        let started = self.request_picker(
            ctx,
            PickRequest::SaveAudio {
                name: name.into(),
                aiff,
            },
            PickerAction::SaveRecording {
                aiff,
                quit,
                operation: operation.clone(),
            },
        );
        operation.recording(action, picker_admission(started));
    }

    pub(super) fn save_recording_to(
        &mut self,
        destination: Option<PathBuf>,
        aiff: bool,
        quit: bool,
        operation: Operation,
    ) -> bool {
        let action = save_action(aiff, quit);
        let Some(path) = destination else {
            self.recorder.note("Save cancelled. No file was written.");
            operation.recording(action, Disposition::Cancelled);
            return false;
        };
        let result = if aiff {
            self.recorder.save_aiff(&path).map(|_| ())
        } else {
            self.recorder.save(&path).map(|_| ())
        };
        let outcome = match result {
            Ok(()) => Disposition::Applied,
            Err(error) => {
                self.recorder.note(error.to_string());
                Disposition::Failed
            }
        };
        operation.recording(action, outcome);
        outcome == Disposition::Applied
    }
}

fn save_action(aiff: bool, quit: bool) -> Action {
    let format = if aiff {
        RecordingFormat::Aiff
    } else {
        RecordingFormat::Wav
    };
    Action::Save { format, quit }
}

fn picker_admission(started: bool) -> Disposition {
    if started {
        Disposition::Queued
    } else {
        Disposition::Blocked
    }
}
