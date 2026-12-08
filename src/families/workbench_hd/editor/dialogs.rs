//! HD presentation for offline Strings and global dialogs.

use super::{WorkbenchHdTab, egui};
use variax_workbench::workbench_hd_dialogs::LevelAction;
pub(super) use variax_workbench::workbench_hd_dialogs::ViewAction;
use variax_workbench::workbench_hd_tuning::{SelectionMode, TuningAction, valid_dialog_name};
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
        ViewAction::Tunings => {
            if editor.fake_tuning_link.is_none()
                && let Some(user) = &editor.user_tuning_collection
            {
                let user = user.lock().expect("user tuning collection").tunings.clone();
                editor.fake_tuning_link = Some((
                    variax_workbench::workbench_hd_tuning::FakeTuningLink::new(vec![], None, false),
                    user,
                ));
            }
            if let Some((link, user)) = editor.fake_tuning_link.take() {
                editor.tuning_error = None;
                editor.tuning_rename = None;
                editor.fake_tunings = Some(
                    variax_workbench::workbench_hd_tuning::FakeTuningSession::open(link, user),
                );
                if editor
                    .fake_tunings
                    .as_ref()
                    .is_some_and(|tunings| tunings.error().is_some())
                {
                    disposition = Disposition::Failed;
                }
            }
            editor.dialog = Some(Dialog::Tunings);
        }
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
        if editor.fake_pitch_fx.is_none() {
            let start =
                chrome::toolbar_button(ui, "Simulate Pitch FX…", true, "Offline simulation only.");
            if let Some(input) = button_input(&start) {
                let read = |offset| {
                    std::array::from_fn(|string| {
                        ParameterKey::new("PIFX", string as u32 + offset)
                            .ok()
                            .and_then(|key| editor.drafts.active()?.value(key))
                            .and_then(|value| match value {
                                ParameterValue::Float(value) if value.is_finite() => Some(value),
                                _ => None,
                            })
                            .unwrap_or(0.0)
                    })
                };
                editor.fake_pitch_fx =
                    variax_workbench::workbench_hd_pitch_fx::PitchFx::new(read(1), read(7)).ok();
                variax_workbench::workbench_hd_pitch_fx::PitchFx::record_start(
                    input,
                    &Operation::begin(Endpoint::WorkbenchHd),
                );
            }
        }
        egui::Grid::new("workbench-hd-strings-grid")
            .striped(true)
            .show(ui, |ui| {
                for label in ["String", "Tuning", "Pitch", "Cents", "Mix"] {
                    ui.strong(label);
                }
                ui.end_row();
                for (index, name) in ["Lo E", "A", "D", "G", "B", "Hi E"].into_iter().enumerate() {
                    let string = 5 - index;
                    ui.label(name);
                    let tuning = ParameterKey::new("ALTT", string as u32 + 1)
                        .ok()
                        .and_then(|key| editor.drafts.active()?.value(key))
                        .and_then(|value| match value {
                            ParameterValue::Float(value) => Some(format!("{value:.1}")),
                            _ => None,
                        })
                        .unwrap_or_else(|| "—".into());
                    ui.label(tuning);
                    if let Some(model) = editor.fake_pitch_fx.as_mut() {
                        use variax_workbench::ui::interaction::drag_value;
                        use variax_workbench::workbench_hd_pitch_fx::{
                            PitchFxAction, pitch_display,
                        };
                        let view = pitch_display(model.pitch()[string]);
                        let toggle = chrome::toolbar_button(
                            ui,
                            if view.octave { "+12 on" } else { "+12 off" },
                            true,
                            "",
                        );
                        #[cfg(test)]
                        editor
                            .pitch_rects
                            .insert(format!("octave{string}"), toggle.rect);
                        if let Some(input) = button_input(&toggle) {
                            let _ = model.apply(
                                PitchFxAction::Octave {
                                    string,
                                    enabled: !view.octave,
                                },
                                input,
                                &Operation::begin(Endpoint::WorkbenchHd),
                            );
                        }
                        let mut cents = view.cents;
                        let cents_output = drag_value(ui, &mut cents, |field| {
                            field
                                .range(-100..=if view.octave { 0 } else { 100 })
                                .speed(1.0)
                        });
                        if let Some(change) = cents_output.change {
                            let _ = model.apply(
                                PitchFxAction::Cents {
                                    string,
                                    cents: change.new,
                                },
                                change.input,
                                &Operation::begin(Endpoint::WorkbenchHd),
                            );
                        }
                        let mut mix = model.mix_percent(string);
                        let mix_output = drag_value(ui, &mut mix, |field| {
                            field.range(0..=100).speed(1.0).suffix("%")
                        });
                        if let Some(change) = mix_output.change {
                            let _ = model.apply(
                                PitchFxAction::Mix {
                                    string,
                                    percent: change.new,
                                },
                                change.input,
                                &Operation::begin(Endpoint::WorkbenchHd),
                            );
                        }
                    } else {
                        let get = |offset| {
                            ParameterKey::new("PIFX", string as u32 + offset)
                                .ok()
                                .and_then(|key| editor.drafts.active()?.value(key))
                                .and_then(|value| match value {
                                    ParameterValue::Float(value) => Some(value),
                                    _ => None,
                                })
                        };
                        if let Some(value) = get(1).filter(|value| value.is_finite()) {
                            let view =
                                variax_workbench::workbench_hd_pitch_fx::pitch_display(value);
                            ui.label(if view.octave { "+12" } else { "Off" });
                            ui.label(format!("{:+}", view.cents));
                        } else {
                            ui.label("—");
                            ui.label("—");
                        }
                        ui.label(get(7).map_or_else(|| "—".into(), |value| format!("{value:.1}")));
                    }
                    ui.end_row();
                }
            });
        if let Some(model) = editor.fake_pitch_fx.as_mut() {
            use variax_workbench::workbench_hd_pitch_fx::PitchFxAction;
            ui.label("Offline Pitch FX simulation");
            let preset = chrome::toolbar_button(
                ui,
                "Simulate preset send",
                true,
                "Synthetic transcript only.",
            );
            if let Some(input) = button_input(&preset) {
                let action = PitchFxAction::Preset {
                    pitch: *model.pitch(),
                    mix: *model.mix(),
                };
                let _ = model.apply(action, input, &Operation::begin(Endpoint::WorkbenchHd));
            }
            ui.horizontal(|ui| {
                for (label, locked, cents) in [
                    ("Cents Lock", model.cents_lock(), true),
                    ("Mix Lock", model.mix_lock(), false),
                ] {
                    let response = chrome::toolbar_button(
                        ui,
                        &format!("{label}: {}", if locked { "on" } else { "off" }),
                        true,
                        "",
                    );
                    #[cfg(test)]
                    editor.pitch_rects.insert(label.to_owned(), response.rect);
                    if let Some(input) = button_input(&response) {
                        let action = if cents {
                            PitchFxAction::CentsLock(!locked)
                        } else {
                            PitchFxAction::MixLock(!locked)
                        };
                        let _ =
                            model.apply(action, input, &Operation::begin(Endpoint::WorkbenchHd));
                    }
                }
            });
        }
    });
}

pub(super) fn show(ctx: &egui::Context, editor: &mut WorkbenchHdTab) {
    if let (Some(session), Some(user)) = (&mut editor.fake_tunings, &editor.user_tuning_collection)
        && let Ok(user) = user.lock()
        && session.sync_user(&user.tunings)
    {
        editor.tuning_rename = None;
    }
    let Some(dialog) = editor.dialog else { return };
    enum Choice {
        Close(WidgetInput),
        Level(LevelAction, WidgetInput),
        Tuning(TuningAction, WidgetInput),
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
    let tuning_active = editor
        .fake_tunings
        .as_ref()
        .is_some_and(|tunings| tunings.active());
    let tuning_error = editor.tuning_error.clone().or_else(|| {
        editor
            .fake_tunings
            .as_ref()
            .and_then(|tunings| tunings.error())
            .map(str::to_owned)
    });
    let guitar = editor
        .fake_tunings
        .as_ref()
        .map(|tunings| {
            tunings
                .lists()
                .guitar()
                .iter()
                .enumerate()
                .map(|(index, tuning)| {
                    (
                        String::from_utf8_lossy(&tuning.name).into_owned(),
                        tunings.lists().guitar_selection().contains(&index),
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let user = editor
        .fake_tunings
        .as_ref()
        .map(|tunings| {
            tunings
                .lists()
                .user()
                .iter()
                .enumerate()
                .map(|(index, tuning)| {
                    (
                        String::from_utf8_lossy(&tuning.name).into_owned(),
                        tunings.lists().user_selection().contains(&index),
                    )
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let close = egui::Modal::new(egui::Id::new("workbench-hd-dialog")).show(ctx, |ui| {
        let mut level_change = None;
        let mut tuning_change = None;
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
                if tuning_active {
                    let count = editor
                        .fake_tunings
                        .as_ref()
                        .expect("active fake")
                        .link()
                        .fixture_count();
                    if count == 0 && editor.user_tuning_collection.is_some() {
                        ui.label("User tunings available offline; guitar tunings unavailable.");
                    } else {
                        ui.label(format!("Offline simulation: {count} of 11 guitar tunings"));
                    }
                }
                if let Some(error) = &tuning_error {
                    ui.label(error);
                }
                ui.add_enabled_ui(tuning_active && editor.tuning_rename.is_none(), |ui| {
                    ui.horizontal(|ui| {
                        ui.group(|ui| {
                            ui.label("Guitar Alt Tuning Presets");
                            if !tuning_active {
                                ui.label(if tuning_error.is_some() {
                                    "Synthetic read incomplete"
                                } else {
                                    "No guitar connected"
                                });
                            }
                            for (index, (name, selected)) in guitar.iter().enumerate() {
                                let response = ui.selectable_label(*selected, name);
                                #[cfg(test)]
                                editor
                                    .tuning_rects
                                    .insert(format!("guitar{index}"), response.rect);
                                if let Some(input) = button_input(&response) {
                                    let mode = if ui.input(|input| input.modifiers.shift) {
                                        SelectionMode::Range
                                    } else if ui.input(|input| {
                                        input.modifiers.command || input.modifiers.ctrl
                                    }) {
                                        SelectionMode::Toggle
                                    } else {
                                        SelectionMode::Replace
                                    };
                                    tuning_change = Some(Choice::Tuning(
                                        TuningAction::SelectGuitar { index, mode },
                                        input,
                                    ));
                                }
                            }
                        });
                        ui.vertical(|ui| {
                            let copy = chrome::toolbar_button(
                                ui,
                                ">>",
                                tuning_active && guitar.iter().any(|(_, selected)| *selected),
                                "Select guitar tunings first.",
                            );
                            #[cfg(test)]
                            editor.tuning_rects.insert("copy".into(), copy.rect);
                            if let Some(input) = button_input(&copy) {
                                tuning_change =
                                    Some(Choice::Tuning(TuningAction::CopyToUser, input));
                            }
                            chrome::toolbar_button(ui, "<<", false, "Unavailable.");
                        });
                        ui.group(|ui| {
                            ui.label("User Alt Tuning Presets");
                            if !tuning_active {
                                ui.label("List unavailable");
                            }
                            for (index, (name, selected)) in user.iter().enumerate() {
                                let response = ui.selectable_label(*selected, name);
                                #[cfg(test)]
                                editor
                                    .tuning_rects
                                    .insert(format!("user{index}"), response.rect);
                                if let Some(input) = button_input(&response) {
                                    let mode = if ui.input(|input| input.modifiers.shift) {
                                        SelectionMode::Range
                                    } else if ui.input(|input| {
                                        input.modifiers.command || input.modifiers.ctrl
                                    }) {
                                        SelectionMode::Toggle
                                    } else {
                                        SelectionMode::Replace
                                    };
                                    tuning_change = Some(Choice::Tuning(
                                        TuningAction::SelectUser { index, mode },
                                        input,
                                    ));
                                }
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        chrome::toolbar_button(ui, "Rename guitar", false, "Unavailable.");
                        let selected: Vec<_> =
                            user.iter().filter(|(_, selected)| *selected).collect();
                        let rename = chrome::toolbar_button(
                            ui,
                            "Rename user",
                            tuning_active && selected.len() == 1,
                            "Select one user tuning.",
                        );
                        #[cfg(test)]
                        editor.tuning_rects.insert("rename".into(), rename.rect);
                        if let Some(input) = button_input(&rename) {
                            tuning_change = Some(Choice::Tuning(TuningAction::BeginRename, input));
                        }
                        let delete = chrome::toolbar_button(
                            ui,
                            "Delete user",
                            tuning_active && !selected.is_empty(),
                            "Select user tunings first.",
                        );
                        #[cfg(test)]
                        editor.tuning_rects.insert("delete".into(), delete.rect);
                        if let Some(input) = button_input(&delete) {
                            tuning_change = Some(Choice::Tuning(TuningAction::DeleteUsers, input));
                        }
                    });
                });
                if let Some(name) = editor.tuning_rename.as_mut() {
                    ui.label("Tuning name");
                    let name_response = ui.text_edit_singleline(name);
                    #[cfg(test)]
                    editor
                        .tuning_rects
                        .insert("name".into(), name_response.rect);
                    #[cfg(not(test))]
                    let _ = name_response;
                    ui.horizontal(|ui| {
                        let save = chrome::toolbar_button(
                            ui,
                            "Save name",
                            valid_dialog_name(name),
                            "Enter a nonempty name within the 18-unit limit.",
                        );
                        #[cfg(test)]
                        editor.tuning_rects.insert("save".into(), save.rect);
                        if let Some(input) = button_input(&save) {
                            tuning_change = Some(Choice::Tuning(
                                TuningAction::RenameUser(name.as_bytes().to_vec()),
                                input,
                            ));
                        }
                        if let Some(input) =
                            button_input(&chrome::toolbar_button(ui, "Cancel rename", true, ""))
                        {
                            tuning_change = Some(Choice::Tuning(TuningAction::CancelRename, input));
                        }
                    });
                }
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
            Dialog::Tunings => tuning_change.or_else(|| {
                let response = chrome::toolbar_button(
                    ui,
                    "Close",
                    editor.tuning_rename.is_none(),
                    "Finish or cancel the rename first.",
                );
                #[cfg(test)]
                editor.tuning_rects.insert("close".into(), response.rect);
                button_input(&response).map(|input| {
                    if tuning_active {
                        Choice::Tuning(TuningAction::Close, input)
                    } else {
                        Choice::Close(input)
                    }
                })
            }),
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
        Some(Choice::Tuning(action, input)) => {
            let close = matches!(&action, TuningAction::Close);
            let modifies_user = matches!(
                &action,
                TuningAction::CopyToUser | TuningAction::RenameUser(_) | TuningAction::DeleteUsers
            );
            let begin_rename = matches!(&action, TuningAction::BeginRename);
            let finish_rename = matches!(
                &action,
                TuningAction::RenameUser(_) | TuningAction::CancelRename
            );
            if let Some(tunings) = editor.fake_tunings.as_mut() {
                match tunings.apply(action, input, &Operation::begin(Endpoint::WorkbenchHd)) {
                    Ok(()) => {
                        if modifies_user && let Some(user) = &editor.user_tuning_collection {
                            let mut user = user.lock().expect("user tuning collection");
                            if user.tunings != tunings.lists().user() {
                                user.tunings = tunings.lists().user().to_vec();
                                user.modified = true;
                            }
                        }
                        editor.tuning_error = None;
                        if begin_rename {
                            editor.tuning_rename = tunings
                                .lists()
                                .user_selection()
                                .first()
                                .and_then(|index| tunings.lists().user().get(*index))
                                .map(|tuning| String::from_utf8_lossy(&tuning.name).into_owned());
                        }
                        if finish_rename {
                            editor.tuning_rename = None;
                        }
                        if close {
                            navigate(editor, ViewAction::Close, input);
                        }
                    }
                    Err(error) => editor.tuning_error = Some(error),
                }
            }
        }
        None => {}
    }
}
