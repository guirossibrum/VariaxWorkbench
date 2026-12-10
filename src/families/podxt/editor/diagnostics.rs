use super::*;
use variax_workbench::session_log::{Disposition, Endpoint, Operation};
pub(super) use variax_workbench::session_log::{PodxtAction, PodxtCommandInput, PodxtSelection};

pub(super) fn operation(_ctx: &egui::Context) -> Operation {
    #[cfg(test)]
    if let Some(log) = _ctx.data(|data| data.get_temp(egui::Id::new("podxt-test-log"))) {
        return Operation::with_log(&log, Endpoint::Podxt);
    }
    Operation::begin(Endpoint::Podxt)
}

pub(super) fn record(ctx: &egui::Context, action: PodxtAction, disposition: Disposition) {
    operation(ctx).podxt_action(action, disposition);
}

#[derive(Clone)]
pub(super) struct CommandLog {
    pub(super) operation: Operation,
    pub(super) action: PodxtAction,
    pub(super) input: Option<PodxtCommandInput>,
}

impl CommandLog {
    pub(super) fn record(&self, disposition: Disposition) {
        if let Some(input) = self.input {
            self.operation
                .podxt_command(self.action, input, disposition);
        } else {
            self.operation.podxt_action(self.action, disposition);
        }
    }

    pub(super) fn finish(&self, disposition: Disposition) {
        self.record(disposition);
        match disposition {
            Disposition::Applied => self.operation.finished(true),
            Disposition::Failed => self.operation.finished(false),
            _ => {}
        }
    }
}

impl CommandLog {
    pub(super) fn begin(ctx: &egui::Context, action: PodxtAction) -> Self {
        Self {
            operation: operation(ctx),
            action,
            input: None,
        }
    }

    pub(super) fn for_file_command(
        ctx: &egui::Context,
        services: &EditorServices<'_>,
        action: PodxtAction,
    ) -> Self {
        Self {
            operation: services.operation.clone().unwrap_or_else(|| operation(ctx)),
            action,
            input: None,
        }
    }

    pub(super) fn with_input(mut self, input: PodxtCommandInput) -> Self {
        self.input = Some(input);
        self
    }

    #[cfg(feature = "usb")]
    pub(super) fn child(&self, action: PodxtAction) -> Self {
        Self {
            operation: self.operation.child(Endpoint::Podxt),
            action,
            input: None,
        }
    }

    pub(super) fn result(&self, success: bool) {
        self.finish(if success {
            Disposition::Applied
        } else {
            Disposition::Failed
        });
    }
}

pub(super) fn popup_open<T>(popup: &egui::InnerResponse<Option<T>>, action: PodxtAction) {
    if popup.inner.is_some() {
        popup.response.podxt_clicked(action);
    }
}

pub(super) fn drag_start(response: &egui::Response, action: PodxtAction) {
    if response.drag_started() {
        CommandLog::begin(&response.ctx, action)
            .with_input(PodxtCommandInput::Pointer)
            .record(Disposition::Accepted);
    }
}

pub(super) trait PodxtClick {
    fn podxt_command(&self, action: PodxtAction) -> Option<CommandLog>;
    fn podxt_double_command(&self, action: PodxtAction) -> Option<CommandLog>;
    fn podxt_clicked(&self, action: PodxtAction) -> bool;
    fn podxt_cancelled(&self, action: PodxtAction) -> bool;
}

impl PodxtClick for egui::Response {
    fn podxt_double_command(&self, action: PodxtAction) -> Option<CommandLog> {
        self.double_clicked().then(|| {
            let log = CommandLog::begin(&self.ctx, action).with_input(PodxtCommandInput::Pointer);
            log.record(Disposition::Accepted);
            log
        })
    }

    fn podxt_command(&self, action: PodxtAction) -> Option<CommandLog> {
        click_input(self).map(|input| {
            let log = CommandLog::begin(&self.ctx, action).with_input(input.into());
            log.record(Disposition::Accepted);
            log
        })
    }

    fn podxt_clicked(&self, action: PodxtAction) -> bool {
        self.podxt_command(action).is_some()
    }

    fn podxt_cancelled(&self, action: PodxtAction) -> bool {
        let Some(input) = click_input(self) else {
            return false;
        };
        CommandLog::begin(&self.ctx, action)
            .with_input(input.into())
            .record(Disposition::Cancelled);
        true
    }
}

pub(super) fn selection(
    ctx: &egui::Context,
    selection: PodxtSelection,
    input: impl Into<PodxtCommandInput>,
    changed: bool,
) {
    operation(ctx).podxt_selection(
        selection,
        input.into(),
        if changed {
            Disposition::Applied
        } else {
            Disposition::NoOp
        },
    );
}

/// Carry the original operation through picker admission, completion and the
/// caller's local result. The selection and errors stay with the editor.
pub(super) fn pick_logged(
    services: &mut EditorServices<'_>,
    ctx: &egui::Context,
    action: PodxtAction,
    request: PickRequest,
    complete: impl FnOnce(&mut PodxtEditor, PathBuf, &mut EditorServices<'_>, &CommandLog) + 'static,
) {
    let log = CommandLog::for_file_command(ctx, services, action);
    pick_with_log(services, ctx, log, request, complete);
}

pub(super) fn pick_with_log(
    services: &mut EditorServices<'_>,
    ctx: &egui::Context,
    log: CommandLog,
    request: PickRequest,
    complete: impl FnOnce(&mut PodxtEditor, PathBuf, &mut EditorServices<'_>, &CommandLog) + 'static,
) {
    let pending = log.clone();
    let discarded = log.clone();
    let started = services.request_picker_with_discard::<PodxtEditor>(
        ctx,
        request,
        move |editor, path, services| {
            if let Some(path) = path {
                pending.record(Disposition::Accepted);
                complete(editor, path, services, &pending);
            } else {
                pending.record(Disposition::Cancelled);
            }
        },
        move || discarded.record(Disposition::Cancelled),
    );
    log.record(if started {
        Disposition::Queued
    } else {
        Disposition::Blocked
    });
}

#[cfg(test)]
pub(super) fn use_log(ctx: &egui::Context, log: variax_workbench::session_log::SessionLog) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("podxt-test-log"), log));
}

use variax_workbench::session_log::{PodxtEditScope, PodxtEditValue, UiAction};
pub(super) use variax_workbench::session_log::{PodxtFileControl, PodxtGesture, PodxtInput};

/// Use the clicked widget's pointer hit or focused keyboard activation.
pub(super) fn click_input(response: &egui::Response) -> Option<PodxtInput> {
    response.clicked().then(|| {
        if response.clicked_by(egui::PointerButton::Primary) {
            PodxtInput::Pointer
        } else if response.has_focus()
            && response.ctx.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            })
        {
            PodxtInput::Keyboard
        } else {
            PodxtInput::Other
        }
    })
}

pub(super) fn file_value(
    ctx: &egui::Context,
    row: &pod_preset::PodControl<'_>,
    bits: u32,
    gesture: PodxtGesture,
    disposition: Disposition,
) {
    let Some(new) = row.diagnostic_value(bits) else {
        return;
    };
    let old = row.bits.and_then(|bits| row.diagnostic_value(bits));
    let operation = operation(ctx);
    if matches!(gesture, PodxtGesture::Tap(_)) {
        operation.podxt_action(PodxtAction::TapTempo, Disposition::Accepted);
    }
    if let Some(control) = row.live_control() {
        operation.podxt_control(
            control,
            UiAction::PodxtEdit {
                scope: PodxtEditScope::File,
                gesture,
                old,
                new,
            },
            disposition,
        );
    } else if let Some(control) = file_control(&row.parameter.key) {
        operation.podxt_file_control(control, gesture, old, new, disposition);
    }
}

#[cfg(feature = "usb")]
pub(super) fn direct_value(
    operation: &Operation,
    row: &pod_preset::PodControl<'_>,
    bits: u32,
    gesture: PodxtGesture,
    disposition: Disposition,
) {
    use line6_devices::family::podxt::controls::direct_edit::Parameter;
    let Some(new) = row.diagnostic_value(bits) else {
        return;
    };
    let old = row.bits.and_then(|current| row.diagnostic_value(current));
    if let Some(Parameter::Control(control)) = row.direct_parameter() {
        operation.podxt_control(
            control,
            UiAction::PodxtEdit {
                scope: PodxtEditScope::Direct,
                gesture,
                old,
                new,
            },
            disposition,
        );
    } else if let Some(control) = file_control(&row.parameter.key) {
        operation.podxt_extended_control(
            control,
            PodxtEditScope::Direct,
            gesture,
            old,
            new,
            disposition,
        );
    }
}

fn file_control(key: &str) -> Option<PodxtFileControl> {
    use PodxtFileControl::*;
    Some(match key {
        "FXLOOP_ENABLE" => FxLoopEnable,
        "VOL_PEDAL_LEVEL" => VolumePedalLevel,
        "DELAY_XOVER" => DelayCrossover,
        "DI_TO_MODEL" => DiToModel,
        "DI_DELAY" => DiDelay,
        "VARIAX_FAMILY" => VariaxFamily,
        "VARIAX_FAMILY_0_MODEL" => VariaxFamily0Model,
        "VARIAX_FAMILY_0_PARAM1" => VariaxFamily0Param1,
        "VARIAX_FAMILY_1_MODEL" => VariaxFamily1Model,
        "VARIAX_FAMILY_1_PARAM1" => VariaxFamily1Param1,
        "VARIAX_FAMILY_1_PARAM2" => VariaxFamily1Param2,
        "VARIAX_FAMILY_2_MODEL" => VariaxFamily2Model,
        "VARIAX_FAMILY_2_PARAM1" => VariaxFamily2Param1,
        "VARIAX_FAMILY_2_PARAM2" => VariaxFamily2Param2,
        "VARIAX_FAMILY_2_PARAM3" => VariaxFamily2Param3,
        "VARIAX_FAMILY_3_MODEL" => VariaxFamily3Model,
        "VARIAX_FAMILY_3_PARAM1" => VariaxFamily3Param1,
        "VARIAX_FAMILY_4_MODEL" => VariaxFamily4Model,
        "VARIAX_FAMILY_4_PARAM1" => VariaxFamily4Param1,
        _ => return None,
    })
}

pub(super) fn file_option(response: &egui::Response, control: PodxtFileControl, new: bool) {
    let scope = if matches!(control, PodxtFileControl::LoadAmpDefaults) {
        PodxtEditScope::Direct
    } else {
        PodxtEditScope::File
    };
    operation(&response.ctx).podxt_extended_control(
        control,
        scope,
        PodxtGesture::Switch(click_input(response).unwrap_or(PodxtInput::Other)),
        Some(PodxtEditValue::Switch(!new)),
        PodxtEditValue::Switch(new),
        Disposition::Applied,
    );
}

#[cfg(feature = "usb")]
pub(super) fn read_action(command: line6_devices::family::podxt::ReadCommand) -> PodxtAction {
    use line6_devices::family::podxt::ReadCommand;
    match command {
        ReadCommand::Current => PodxtAction::ReadDiagnosticTone,
        ReadCommand::Library => PodxtAction::ReadLibrary,
        ReadCommand::ToneBank => PodxtAction::RefreshToneBank,
        ReadCommand::Refresh { .. }
        | ReadCommand::RefreshProgram
        | ReadCommand::RefreshEdited { .. } => PodxtAction::RefreshLibrary,
        ReadCommand::Packs => PodxtAction::ReadDiagnosticPacks,
        ReadCommand::Globals => PodxtAction::ReadDiagnosticGlobals,
        ReadCommand::Tuner => PodxtAction::OpenTuner,
        ReadCommand::Follow => PodxtAction::FollowPlayingTone,
    }
}

#[cfg(test)]
mod double_click_tests {
    use super::*;

    #[test]
    fn header_command_requires_double_click() {
        let ctx = egui::Context::default();
        let mut position = egui::Pos2::ZERO;
        let mut triggered = 0;
        for (frame, pressed) in [None, Some(true), Some(false), Some(true), Some(false)]
            .into_iter()
            .enumerate()
        {
            let events = pressed
                .map(|pressed| {
                    vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                })
                .unwrap_or_default();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                time: Some(frame as f64 * 0.05),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.add(egui::Label::new("Files").sense(egui::Sense::click()));
                    position = response.rect.center();
                    if response
                        .podxt_double_command(PodxtAction::SortLockerFiles)
                        .is_some()
                    {
                        triggered += 1;
                    }
                });
            });
            if frame < 4 {
                assert_eq!(triggered, 0);
            }
        }
        assert_eq!(triggered, 1);
    }
}
