use super::*;
pub(super) use variax_workbench::session_log::PodxtAction;
use variax_workbench::session_log::{Disposition, Endpoint, Operation};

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

pub(super) trait PodxtClick {
    fn podxt_clicked(&self, action: PodxtAction) -> bool;
    fn podxt_cancelled(&self, action: PodxtAction) -> bool;
}

impl PodxtClick for egui::Response {
    fn podxt_clicked(&self, action: PodxtAction) -> bool {
        let clicked = self.clicked();
        if clicked {
            record(&self.ctx, action, Disposition::Accepted);
        }
        clicked
    }

    fn podxt_cancelled(&self, action: PodxtAction) -> bool {
        let clicked = self.clicked();
        if clicked {
            record(&self.ctx, action, Disposition::Cancelled);
        }
        clicked
    }
}

/// Observe the existing editor picker submission and completion without
/// logging the selected path or changing picker ownership.
pub(super) fn pick(
    services: &mut EditorServices<'_>,
    ctx: &egui::Context,
    action: PodxtAction,
    request: PickRequest,
    complete: impl FnOnce(&mut PodxtEditor, PathBuf, &mut EditorServices<'_>) + 'static,
) {
    let operation = operation(ctx);
    let pending = operation.clone();
    let started =
        services.request_picker::<PodxtEditor>(ctx, request, move |editor, path, services| {
            if let Some(path) = path {
                pending.podxt_action(action, Disposition::Accepted);
                complete(editor, path, services);
            } else {
                pending.podxt_action(action, Disposition::Cancelled);
            }
        });
    operation.podxt_action(
        action,
        if started {
            Disposition::Queued
        } else {
            Disposition::Blocked
        },
    );
}

#[cfg(test)]
pub(super) fn use_log(ctx: &egui::Context, log: variax_workbench::session_log::SessionLog) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("podxt-test-log"), log));
}

use variax_workbench::session_log::{PodxtEditScope, PodxtEditValue, UiAction};
pub(super) use variax_workbench::session_log::{PodxtFileControl, PodxtGesture, PodxtInput};

/// The activation frame of the widget (or of its selected popup item).
pub(super) fn value_input(ctx: &egui::Context) -> PodxtInput {
    ctx.input(|input| {
        for event in input.raw.events.iter().rev() {
            match event {
                egui::Event::Key { pressed: true, .. } => return PodxtInput::Keyboard,
                egui::Event::PointerButton { .. } => return PodxtInput::Pointer,
                _ => {}
            }
        }
        PodxtInput::Other
    })
}

pub(super) fn click_input(response: &egui::Response) -> Option<PodxtInput> {
    response.clicked().then(|| {
        if response.clicked_by(egui::PointerButton::Primary) {
            PodxtInput::Pointer
        } else {
            value_input(&response.ctx)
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
    if let Some(control) = row.live_control() {
        operation(ctx).podxt_control(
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
        operation(ctx).podxt_file_control(control, gesture, old, new, disposition);
    }
}

fn file_control(key: &str) -> Option<PodxtFileControl> {
    use PodxtFileControl::*;
    Some(match key {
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
    operation(&response.ctx).podxt_file_control(
        control,
        PodxtGesture::Switch(click_input(response).unwrap_or_else(|| value_input(&response.ctx))),
        Some(PodxtEditValue::Switch(!new)),
        PodxtEditValue::Switch(new),
        Disposition::Applied,
    );
}

#[cfg(feature = "usb")]
pub(super) fn staged_value(
    ctx: &egui::Context,
    control: line6_devices::family::podxt::LiveControl,
    (old, new): (u16, u16),
    gesture: PodxtGesture,
) {
    operation(ctx).podxt_control(
        control,
        UiAction::PodxtEdit {
            scope: PodxtEditScope::Staged,
            gesture,
            old: Some(PodxtEditValue::Controller(old)),
            new: PodxtEditValue::Controller(new),
        },
        Disposition::Queued,
    );
}
