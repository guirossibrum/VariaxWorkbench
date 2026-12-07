//! HD presentation for offline Strings and global dialogs.

use super::{WorkbenchHdTab, egui};
use variax_workbench::workbench_hd_dialogs::LevelAction;
pub(super) use variax_workbench::workbench_hd_dialogs::ViewAction;
use variax_workbench::{
    session_log::{Disposition, Endpoint, Operation, WidgetInput},
    ui::{chrome, interaction::button_input},
    workbench_hd_editor::{ParameterKey, ParameterValue},
};

#[derive(Clone, Copy)]
pub(super) enum Dialog {
    Levels,
    Tunings,
}

pub(super) fn navigate(editor: &mut WorkbenchHdTab, action: ViewAction, input: WidgetInput) {
    let mut disposition = Disposition::Applied;
    match action {
        ViewAction::Pickups => editor.strings_visible = false,
        ViewAction::Strings => editor.strings_visible = true,
        ViewAction::Levels => {
            if let Some(link) = editor.fake_level_link.take() {
                editor.fake_levels =
                    Some(variax_workbench::workbench_hd_dialogs::FakeLevelDialog::open(link));
                if editor
                    .fake_levels
                    .as_ref()
                    .is_some_and(|levels| levels.error().is_some())
                {
                    disposition = Disposition::Failed;
                }
            }
            editor.dialog = Some(Dialog::Levels);
        }
        ViewAction::Tunings => editor.dialog = Some(Dialog::Tunings),
        ViewAction::Close => editor.dialog = None,
    }
    action.record_outcome(&Operation::begin(Endpoint::WorkbenchHd), input, disposition);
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
    enum Choice {
        Close(WidgetInput),
        Level(LevelAction, WidgetInput),
    }
    let values = editor
        .fake_levels
        .as_ref()
        .and_then(|levels| levels.values());
    let error = editor
        .fake_levels
        .as_ref()
        .and_then(|levels| levels.error())
        .map(str::to_owned);
    let close = egui::Modal::new(egui::Id::new("workbench-hd-dialog")).show(ctx, |ui| {
        let mut level_change = None;
        match dialog {
            Dialog::Levels => {
                ui.set_min_width(640.0);
                ui.heading("String Levels");
                if let Some(error) = &error {
                    ui.label(error);
                }
                if values.is_some() {
                    ui.label("Offline simulation");
                } else {
                    ui.label("A verified guitar connection is needed to read string levels.");
                }
                ui.add_enabled_ui(values.is_some(), |ui| {
                    ui.horizontal(|ui| {
                        for (index, label) in
                            ["Lo E", "A", "D", "G", "B", "Hi E"].into_iter().enumerate()
                        {
                            ui.vertical_centered(|ui| {
                                let string = (5 - index) as u8;
                                let mut value =
                                    values.map_or(0.0, |values| values[usize::from(string)]);
                                ui.label(format!("{value:.1} dB"));
                                let output =
                                    variax_workbench::ui::global_string_levels::slider_input(
                                        ui,
                                        &mut value,
                                        -18.0..=0.0,
                                        0.1,
                                    );
                                #[cfg(test)]
                                if index == 0 {
                                    editor.level_rects.insert("slider", output.response.rect);
                                }
                                if let Some(change) = output.change {
                                    level_change = Some(Choice::Level(
                                        LevelAction::Set {
                                            string,
                                            db: change.new,
                                        },
                                        change.input,
                                    ));
                                }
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
                    let ok_response =
                        chrome::toolbar_button(ui, "OK", values.is_some(), "Read levels first.");
                    let cancel_response = chrome::toolbar_button(ui, "Cancel", true, "");
                    #[cfg(test)]
                    {
                        editor.level_rects.insert("ok", ok_response.rect);
                        editor.level_rects.insert("cancel", cancel_response.rect);
                    }
                    let ok = button_input(&ok_response);
                    let cancel = button_input(&cancel_response);
                    level_change
                        .or_else(|| ok.map(|input| Choice::Level(LevelAction::Store, input)))
                        .or_else(|| {
                            cancel.map(|input| {
                                if values.is_some() {
                                    Choice::Level(LevelAction::Cancel, input)
                                } else {
                                    Choice::Close(input)
                                }
                            })
                        })
                })
                .inner
            }
            Dialog::Tunings => {
                button_input(&chrome::toolbar_button(ui, "Close", true, "")).map(Choice::Close)
            }
        }
    });
    match close.inner {
        Some(Choice::Close(input)) => navigate(editor, ViewAction::Close, input),
        Some(Choice::Level(action, input)) => {
            if let Some(levels) = editor.fake_levels.as_mut() {
                let result = levels.apply(action, input, &Operation::begin(Endpoint::WorkbenchHd));
                if result.is_ok() && matches!(action, LevelAction::Store | LevelAction::Cancel) {
                    navigate(editor, ViewAction::Close, input);
                }
            }
        }
        None => {}
    }
}
