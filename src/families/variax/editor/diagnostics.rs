pub(super) use variax_workbench::session_log::{
    Command, Decision, Dialog, Disposition, EditorAction, Endpoint, Inspector, NumericGesture,
    Operation, Position, TextField, Transfer, TransferBuffer, WidgetInput,
};

use super::egui;
use variax_workbench::ui::interaction::button_input;

pub(super) fn begin() -> Operation {
    Operation::begin(Endpoint::Variax)
}

pub(super) fn action(action: EditorAction, disposition: Disposition) -> Operation {
    let operation = begin();
    operation.variax_editor(action, disposition);
    operation
}

pub(super) fn input(response: &egui::Response) -> WidgetInput {
    button_input(response).unwrap_or_else(|| {
        if response.dragged() || response.drag_started() || response.drag_stopped() {
            WidgetInput::Pointer
        } else if response.has_focus() || response.lost_focus() {
            WidgetInput::Keyboard
        } else {
            WidgetInput::Other
        }
    })
}

pub(super) fn button(response: &egui::Response, command: Command) -> bool {
    if let Some(input) = button_input(response) {
        action(
            EditorAction::Command { command, input },
            Disposition::Accepted,
        );
        true
    } else {
        false
    }
}

pub(super) fn decision(response: &egui::Response, dialog: Dialog, decision: Decision) -> bool {
    if let Some(input) = button_input(response) {
        decision_input(dialog, decision, input);
        true
    } else {
        false
    }
}

pub(super) fn decision_input(dialog: Dialog, decision: Decision, input: WidgetInput) {
    let outcome = if matches!(decision, Decision::Cancel) {
        Disposition::Cancelled
    } else {
        Disposition::Accepted
    };
    decision_outcome(dialog, decision, input, outcome);
}

pub(super) fn decision_outcome(
    dialog: Dialog,
    decision: Decision,
    input: WidgetInput,
    disposition: Disposition,
) {
    action(
        EditorAction::Decision {
            dialog,
            decision,
            input,
        },
        disposition,
    );
}

pub(super) fn dismissal_input(ctx: &egui::Context) -> WidgetInput {
    ctx.input(|input| {
        if input.key_pressed(egui::Key::Escape) {
            WidgetInput::Keyboard
        } else if input.pointer.any_released() {
            WidgetInput::Pointer
        } else {
            WidgetInput::Other
        }
    })
}
