pub(super) use variax_workbench::session_log::{
    Command, Decision, Dialog, Disposition, EditorAction, Endpoint, HelpLink, Inspector,
    NumericGesture, Operation, Position, TextField, Transfer, TransferBuffer, WidgetInput,
};

use super::egui;
use variax_workbench::ui::interaction::button_input;

#[cfg(test)]
thread_local! {
    static TEST_LOG: std::cell::RefCell<Option<variax_workbench::session_log::SessionLog>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(super) fn with_log<T>(
    log: &variax_workbench::session_log::SessionLog,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<variax_workbench::session_log::SessionLog>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_LOG.replace(self.0.take());
        }
    }
    let _restore = Restore(TEST_LOG.replace(Some(log.clone())));
    run()
}

pub(super) fn begin() -> Operation {
    #[cfg(test)]
    if let Some(log) = TEST_LOG.with(|log| log.borrow().clone()) {
        return Operation::with_log(&log, Endpoint::Variax);
    }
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

pub(super) fn modal_dismissal(modal: &egui::ModalResponse<impl Sized>) -> Option<WidgetInput> {
    if modal.backdrop_response.clicked() {
        return Some(button_input(&modal.backdrop_response).unwrap_or(WidgetInput::Other));
    }
    if modal.response.should_close() {
        return Some(WidgetInput::Other);
    }
    // With neither response requesting close, egui only closes on Escape.
    modal.should_close().then_some(WidgetInput::Keyboard)
}

pub(super) struct NumberEdit {
    pub slot: u32,
    pub parameter: u32,
    pub old: f32,
    pub new: f32,
    pub gesture: NumericGesture,
}

pub(super) fn request_picker(
    services: &mut super::EditorServices<'_>,
    ctx: &egui::Context,
    request: super::PickRequest,
    command: Command,
    complete: impl FnOnce(
        &mut super::VariaxEditor,
        Option<std::path::PathBuf>,
        &mut super::EditorServices<'_>,
    ) -> Disposition
    + 'static,
) -> bool {
    let trace = begin();
    let callback_trace = trace.clone();
    let event = EditorAction::PickerResult { command };
    let started = services.request_picker::<super::VariaxEditor>(
        ctx,
        request,
        move |editor, path, services| {
            let outcome = complete(editor, path, services);
            callback_trace.variax_editor(event, outcome);
        },
    );
    if !started {
        trace.variax_editor(event, Disposition::Blocked);
    }
    started
}

pub(super) fn applied_or_failed(result: bool) -> Disposition {
    if result {
        Disposition::Applied
    } else {
        Disposition::Failed
    }
}
