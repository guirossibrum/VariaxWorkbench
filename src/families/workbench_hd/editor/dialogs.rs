//! HD presentation for offline Strings and global dialogs.

use super::{WorkbenchHdTab, egui};
pub(super) use variax_workbench::workbench_hd_dialogs::ViewAction;
use variax_workbench::{
    session_log::{Endpoint, Operation, WidgetInput},
    ui::{chrome, interaction::button_input},
    workbench_hd_editor::{ParameterKey, ParameterValue},
};

#[derive(Clone, Copy)]
pub(super) enum Dialog {
    Levels,
    Tunings,
}

pub(super) fn navigate(editor: &mut WorkbenchHdTab, action: ViewAction, input: WidgetInput) {
    match action {
        ViewAction::Pickups => editor.strings_visible = false,
        ViewAction::Strings => editor.strings_visible = true,
        ViewAction::Levels => editor.dialog = Some(Dialog::Levels),
        ViewAction::Tunings => editor.dialog = Some(Dialog::Tunings),
        ViewAction::Close => editor.dialog = None,
    }
    action.record(&Operation::begin(Endpoint::WorkbenchHd), input);
}

pub(super) fn strings(ui: &mut egui::Ui, editor: &mut WorkbenchHdTab) {
    chrome::section_panel(ui, "Strings", |ui| {
        ui.horizontal_wrapped(|ui| {
            for (label, action) in [
                ("String Levels…", ViewAction::Levels),
                ("Manage tunings…", ViewAction::Tunings),
            ] {
                let response = chrome::toolbar_button(ui, label, true, "");
                if let Some(input) = button_input(&response) {
                    navigate(editor, action, input);
                }
            }
        });
        egui::Grid::new("workbench-hd-strings-grid")
            .striped(true)
            .show(ui, |ui| {
                for label in ["String", "Tuning", "Pitch", "Cents", "Mix"] {
                    ui.strong(label);
                }
                ui.end_row();
                for (index, name) in ["Lo E", "A", "D", "G", "B", "Hi E"].into_iter().enumerate() {
                    ui.label(name);
                    let display = |group, offset| {
                        ParameterKey::new(group, (5 - index) as u32 + offset)
                            .ok()
                            .and_then(|key| editor.drafts.active()?.value(key))
                            .and_then(|value| match value {
                                ParameterValue::Float(value) => Some(format!("{value:.1}")),
                                _ => None,
                            })
                            .unwrap_or_else(|| "—".into())
                    };
                    ui.label(display("ALTT", 1));
                    ui.label(display("PIFX", 1));
                    ui.label("—");
                    ui.label(display("PIFX", 7));
                    ui.end_row();
                }
            });
    });
}

pub(super) fn show(ctx: &egui::Context, editor: &mut WorkbenchHdTab) {
    let Some(dialog) = editor.dialog else { return };
    let close = egui::Modal::new(egui::Id::new("workbench-hd-dialog")).show(ctx, |ui| {
        match dialog {
            Dialog::Levels => {
                ui.set_min_width(640.0);
                ui.heading("String Levels");
                ui.label("A verified guitar connection is needed to read string levels.");
                ui.add_enabled_ui(false, |ui| {
                    ui.horizontal(|ui| {
                        for label in ["Lo E", "A", "D", "G", "B", "Hi E"] {
                            ui.vertical_centered(|ui| {
                                let mut value = 0.0;
                                variax_workbench::ui::global_string_levels::slider(
                                    ui,
                                    &mut value,
                                    -18.0..=0.0,
                                    0.1,
                                );
                                ui.label(label);
                            });
                        }
                    });
                });
            }
            Dialog::Tunings => {
                ui.set_min_width(540.0);
                ui.heading("Alternate Tunings");
                ui.horizontal(|ui| {
                    ui.group(|ui| {
                        ui.label("Guitar Alt Tuning Presets");
                        ui.label("No guitar connected");
                    });
                    ui.vertical(|ui| {
                        chrome::toolbar_button(ui, ">>", false, "Unavailable.");
                        chrome::toolbar_button(ui, "<<", false, "Unavailable.");
                    });
                    ui.group(|ui| {
                        ui.label("User Alt Tuning Presets");
                        ui.label("List unavailable");
                    });
                });
                ui.horizontal(|ui| {
                    for label in ["Rename guitar", "Rename user", "Delete user"] {
                        chrome::toolbar_button(ui, label, false, "Unavailable.");
                    }
                });
            }
        }
        match dialog {
            Dialog::Levels => {
                ui.horizontal(|ui| {
                    chrome::toolbar_button(ui, "OK", false, "Read levels first.");
                    button_input(&chrome::toolbar_button(ui, "Cancel", true, ""))
                })
                .inner
            }
            Dialog::Tunings => button_input(&chrome::toolbar_button(ui, "Close", true, "")),
        }
    });
    if let Some(input) = close.inner {
        navigate(editor, ViewAction::Close, input);
    }
}
