//! Provenance from an acted-on widget. Family editors can use these values in
//! their existing diagnostic records after deciding the operation disposition.

use eframe::egui::{self, Key, PointerButton, Response};

pub use crate::session_log::WidgetInput;
use crate::session_log::{
    Control, Disposition, Endpoint, Operation, SessionLog, SharedWidget, UiAction,
};

/// A value proposed by a widget. The caller decides whether to apply it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueChange<T> {
    pub old: T,
    pub new: T,
    pub input: WidgetInput,
}

pub struct ValueOutput<T> {
    pub response: Response,
    pub change: Option<ValueChange<T>>,
}

/// Classify activation from this response, even if another widget handled a
/// pointer event in the same frame.
pub fn button_input(response: &Response) -> Option<WidgetInput> {
    response.clicked().then(|| {
        if response.clicked_by(PointerButton::Primary) {
            WidgetInput::Pointer
        } else if response.has_focus()
            && response
                .ctx
                .input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
        {
            WidgetInput::Keyboard
        } else {
            WidgetInput::Other
        }
    })
}

/// A native slider with one interactive response. An externally loaded value
/// outside the range remains unchanged until the user adjusts the slider.
pub fn slider<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
) -> ValueOutput<N> {
    configured_slider(ui, value, range, |slider| {
        slider
            .show_value(false)
            .clamping(egui::SliderClamping::Edits)
    })
}

/// Observe a native slider while keeping the caller's label, clamping and
/// numeric value editor. The response also covers changes made in that editor.
pub fn configured_slider<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    configure: impl for<'a> FnOnce(egui::Slider<'a>) -> egui::Slider<'a>,
) -> ValueOutput<N> {
    let old = *value;
    let (keyboard_edit, enter) = ui.input(|input| {
        (
            [
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::ArrowUp,
                Key::ArrowDown,
            ]
            .into_iter()
            .any(|key| input.key_pressed(key))
                || input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Text(_) | egui::Event::Paste(_))),
            input.key_pressed(Key::Enter) && !ambiguous_focus_change(input),
        )
    });
    let response = ui.add(configure(egui::Slider::new(value, range)));
    let change = (response.enabled() && response.changed() && old != *value).then(|| {
        let pointer = response.interact_pointer_pos().is_some();
        let keyboard = (response.has_focus() && keyboard_edit) || (response.lost_focus() && enter);
        let input = match (pointer, keyboard) {
            (true, false) => WidgetInput::Pointer,
            (false, true) => WidgetInput::Keyboard,
            _ => WidgetInput::Other,
        };
        ValueChange {
            old,
            new: *value,
            input,
        }
    });
    ValueOutput { response, change }
}

/// Observe a native numeric field using the same input provenance as the
/// tuning fields. The caller owns validation and applies the proposed value.
pub fn drag_value<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    configure: impl for<'a> FnOnce(egui::DragValue<'a>) -> egui::DragValue<'a>,
) -> ValueOutput<N> {
    let old = *value;
    let provenance = DragValueInput::capture(ui, ui.next_auto_id());
    let response = ui.add(configure(egui::DragValue::new(value)));
    let change = (response.enabled() && response.changed() && old != *value).then(|| ValueChange {
        old,
        new: *value,
        input: provenance.classify(&response),
    });
    ValueOutput { response, change }
}

/// Snapshot before a DragValue can consume its keyboard input.
pub(super) struct DragValueInput {
    focused: bool,
    arrow: bool,
    enter: bool,
    another_focus_change: bool,
}

impl DragValueInput {
    pub(super) fn capture(ui: &egui::Ui, id: egui::Id) -> Self {
        let focused = ui.memory(|memory| memory.has_focus(id));
        ui.input(|input| Self {
            focused,
            arrow: input.key_pressed(Key::ArrowUp) || input.key_pressed(Key::ArrowDown),
            enter: input.key_pressed(Key::Enter),
            another_focus_change: ambiguous_focus_change(input),
        })
    }

    pub(super) fn classify(self, response: &Response) -> WidgetInput {
        if response.dragged_by(PointerButton::Primary) {
            WidgetInput::Pointer
        } else if self.focused
            && ((self.arrow && response.has_focus())
                || (self.enter && response.lost_focus() && !self.another_focus_change))
        {
            WidgetInput::Keyboard
        } else {
            WidgetInput::Other
        }
    }
}

pub(super) fn ambiguous_focus_change(input: &egui::InputState) -> bool {
    input.pointer.any_pressed() || input.key_pressed(Key::Tab) || !input.focused
}

/// Attach a test sink shared with the family editor using this context.
#[cfg(test)]
pub(crate) fn use_log(ctx: &egui::Context, log: SessionLog) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("shared-widget-test-log"), log));
}

fn active_log(ctx: &egui::Context) -> Option<SessionLog> {
    #[cfg(test)]
    if let Some(log) = ctx.data(|data| data.get_temp(egui::Id::new("shared-widget-test-log"))) {
        return Some(log);
    }
    let _ = ctx;
    crate::session_log::current().cloned()
}

/// Call only at the boundary of an interaction owned by the shared UI.
pub(super) fn record(
    ctx: &egui::Context,
    endpoint: Endpoint,
    widget: SharedWidget,
    input: WidgetInput,
    disposition: Disposition,
) {
    if let Some(log) = active_log(ctx) {
        Operation::with_log(&log, endpoint).ui(
            Control::SharedWidget,
            UiAction::SharedWidget {
                input,
                gesture: widget.gesture(),
                widget,
            },
            disposition,
        );
    }
}

#[cfg(test)]
pub(super) struct LogCapture {
    _dir: tempfile::TempDir,
    log: SessionLog,
    guard: crate::session_log::SessionGuard,
}

#[cfg(test)]
impl LogCapture {
    pub(super) fn new(level: crate::session_log::Severity) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), level);
        Self {
            _dir: dir,
            log,
            guard,
        }
    }

    pub(super) fn attach(&self, ctx: &egui::Context) {
        use_log(ctx, self.log.clone());
    }

    pub(super) fn finish(self) -> (String, Vec<serde_json::Value>) {
        drop(self.guard);
        let raw = std::fs::read_to_string(self.log.status().path.unwrap()).unwrap();
        let rows = raw
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["category"] == "ui")
            .collect();
        (raw, rows)
    }
}
