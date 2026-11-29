pub(super) use variax_workbench::session_log::{
    Command, Decision, Dialog, Disposition, EditorAction, Endpoint, HelpLink, Inspector,
    NumericGesture, Operation, PickerStage, Position, TextField, Transfer, WidgetInput,
};
#[cfg(feature = "usb")]
pub(super) use variax_workbench::session_log::{LiveStage, RecallFallback};

use super::egui;
use variax_workbench::ui::interaction::button_input;

thread_local! {
    static ACTIVE_OPERATION: std::cell::RefCell<Option<Operation>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn with_operation<T>(trace: &Operation, run: impl FnOnce() -> T) -> T {
    struct Restore(Option<Operation>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE_OPERATION.replace(self.0.take());
        }
    }
    let _restore = Restore(ACTIVE_OPERATION.replace(Some(trace.clone())));
    run()
}

#[cfg(test)]
thread_local! {
    static TEST_LOG: std::cell::RefCell<Option<variax_workbench::session_log::SessionLog>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(super) struct TestLogScope(Option<variax_workbench::session_log::SessionLog>);

#[cfg(test)]
impl Drop for TestLogScope {
    fn drop(&mut self) {
        TEST_LOG.replace(self.0.take());
    }
}

#[cfg(test)]
pub(super) fn with_log<T>(
    log: &variax_workbench::session_log::SessionLog,
    run: impl FnOnce() -> T,
) -> T {
    let _scope = TestLogScope(TEST_LOG.replace(Some(log.clone())));
    run()
}

pub(super) fn begin() -> Operation {
    if let Some(trace) = ACTIVE_OPERATION.with(|trace| trace.borrow().clone()) {
        return trace;
    }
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
        } else if keyboard_input(response, |key| {
            matches!(
                key,
                egui::Key::ArrowUp
                    | egui::Key::ArrowDown
                    | egui::Key::ArrowLeft
                    | egui::Key::ArrowRight
                    | egui::Key::Enter
            )
        }) {
            WidgetInput::Keyboard
        } else {
            WidgetInput::Other
        }
    })
}

pub(super) fn text_input(response: &egui::Response) -> WidgetInput {
    if keyboard_input(response, |key| {
        matches!(key, egui::Key::Backspace | egui::Key::Delete)
    }) {
        WidgetInput::Keyboard
    } else {
        WidgetInput::Other
    }
}

fn keyboard_input(response: &egui::Response, key_matches: impl Fn(egui::Key) -> bool) -> bool {
    use egui::{Event, Key};
    (response.has_focus() || response.lost_focus())
        && response.ctx.input(|input| {
            input.focused
                && !input.pointer.any_pressed()
                && !input.key_pressed(Key::Tab)
                && input.events.iter().any(|event| match event {
                    Event::Text(_) => true,
                    Event::Key {
                        key, pressed: true, ..
                    } => key_matches(*key),
                    _ => false,
                })
        })
}

pub(super) fn button(response: &egui::Response, command: Command) -> bool {
    command_button(response, command).is_some()
}

pub(super) fn popup_open<T>(popup: &egui::InnerResponse<Option<T>>, command: Command) {
    if popup.inner.is_some() {
        button(&popup.response, command);
    }
}

pub(super) fn command_button(response: &egui::Response, command: Command) -> Option<Operation> {
    let input = button_input(response)?;
    Some(action(
        EditorAction::Command { command, input },
        Disposition::Accepted,
    ))
}

pub(super) fn command_result(command: Command, outcome: Disposition) {
    action(EditorAction::CommandResult { command }, outcome);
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

pub(super) fn text_cancelled(field: TextField, input: WidgetInput) {
    action(
        EditorAction::TextEdited { field, input },
        Disposition::Cancelled,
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
    request_picker_stage(
        services,
        ctx,
        request,
        command,
        PickerStage::Selection,
        complete,
    )
}

pub(super) fn request_picker_stage(
    services: &mut super::EditorServices<'_>,
    ctx: &egui::Context,
    request: super::PickRequest,
    command: Command,
    stage: PickerStage,
    complete: impl FnOnce(
        &mut super::VariaxEditor,
        Option<std::path::PathBuf>,
        &mut super::EditorServices<'_>,
    ) -> Disposition
    + 'static,
) -> bool {
    let trace = begin();
    let callback_trace = trace.clone();
    let discard_trace = trace.clone();
    let event = EditorAction::PickerResult { command, stage };
    let started = services.request_picker_with_discard::<super::VariaxEditor>(
        ctx,
        request,
        move |editor, path, services| {
            let outcome = with_operation(&callback_trace, || complete(editor, path, services));
            callback_trace.variax_editor(event, outcome);
        },
        move || discard_trace.variax_editor(event, Disposition::Cancelled),
    );
    trace.variax_editor(
        EditorAction::PickerAdmission { command, stage },
        if started {
            Disposition::Accepted
        } else {
            Disposition::Blocked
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

#[cfg(test)]
pub(super) struct TestCapture {
    _folder: tempfile::TempDir,
    pub log: variax_workbench::session_log::SessionLog,
    guard: variax_workbench::session_log::SessionGuard,
}

#[cfg(test)]
impl TestCapture {
    pub fn open() -> Self {
        use variax_workbench::session_log::{SessionLog, Severity};
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().to_owned()), Severity::Trace);
        Self {
            _folder: folder,
            log,
            guard,
        }
    }

    pub fn activate(&self) -> TestLogScope {
        TestLogScope(TEST_LOG.replace(Some(self.log.clone())))
    }

    pub fn finish(self) -> (String, Vec<serde_json::Value>) {
        drop(self.guard);
        let text = std::fs::read_to_string(self.log.status().path.unwrap()).unwrap();
        let records = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        (text, records)
    }
}
