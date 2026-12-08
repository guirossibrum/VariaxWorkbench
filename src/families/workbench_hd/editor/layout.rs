use super::{
    WorkbenchHdTab,
    egui::{self, Align, Layout, ScrollArea, Ui, vec2},
};
use variax_workbench::{
    HistoryAction,
    session_log::{Endpoint, Operation},
    ui::{
        assets::UiImage,
        body_canvas::{BodyCanvas, PickupPlacement},
        chrome::{self, LinkState},
        controls::{Selector, readout},
        editor_layout::{COLUMN_GAP, INSPECTOR_MIN_WIDTH, SIDE_MIN_SCALE, body_and_inspector},
        interaction::{button_input, configured_slider, drag_value},
    },
    workbench_hd_bank_bundle::{BANKS_PER_BUNDLE, PRESETS_PER_BANK},
    workbench_hd_editor::{
        LibrarianAction, ParameterKey, ParameterValue, PresetSlot, VerifiedGuitar,
    },
};

const LIBRARY_WIDTH: f32 = 232.0;
const BODY_ART: egui::Vec2 = vec2(322.0, 300.0);
const UNAVAILABLE: &str = "This control is unavailable in the offline editor.";

pub(super) fn show(
    ui: &mut Ui,
    editor: &mut WorkbenchHdTab,
    guitar: Option<&mut VerifiedGuitar<'_, '_, '_>>,
) {
    let height = ui.available_height();
    ScrollArea::vertical()
        .id_salt("workbench-hd-workspace")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = ui.available_width();
            let library_inline = width
                >= LIBRARY_WIDTH
                    + 2.0 * COLUMN_GAP
                    + BODY_ART.x * SIDE_MIN_SCALE
                    + INSPECTOR_MIN_WIDTH;
            let guitar_height = (height - 248.0).clamp(186.0, BODY_ART.y);
            if library_inline {
                let editor_width = width - LIBRARY_WIDTH - COLUMN_GAP;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    column(ui, LIBRARY_WIDTH, connection);
                    column(ui, editor_width, |ui| positions(ui, editor));
                });
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    column(ui, LIBRARY_WIDTH, |ui| {
                        library(ui, editor, guitar_height, guitar)
                    });
                    column(ui, editor_width, |ui| {
                        selected_preset(ui, editor, guitar_height);
                    });
                });
            } else {
                connection(ui);
                positions(ui, editor);
                library(ui, editor, (height * 0.25).clamp(72.0, 144.0), guitar);
                selected_preset(ui, editor, guitar_height);
            }
        });
}

fn column(ui: &mut Ui, width: f32, body: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        body(ui);
    });
}

fn connection(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        disabled_button(ui, "Retry guitar connection");
        chrome::status_chip(ui, LinkState::NoDevice);
    });
}

fn positions(ui: &mut Ui, editor: &mut WorkbenchHdTab) {
    ui.horizontal_wrapped(|ui| {
        for label in ["Link", "Neck", "2", "Middle", "4", "Bridge"] {
            disabled_button(ui, label);
        }
        for (action, label) in [(HistoryAction::Undo, "Undo"), (HistoryAction::Redo, "Redo")] {
            let enabled = editor
                .drafts
                .active()
                .is_some_and(|document| document.can_restore(action));
            let response = chrome::toolbar_button(ui, label, enabled, "No history step available.");
            if let Some(input) = button_input(&response) {
                editor.local_history(action, input, &Operation::begin(Endpoint::WorkbenchHd));
            }
        }
    });
}

fn disabled_button(ui: &mut Ui, label: &str) {
    chrome::toolbar_button(ui, label, false, UNAVAILABLE);
}

fn library(
    ui: &mut Ui,
    editor: &mut WorkbenchHdTab,
    height: f32,
    mut guitar: Option<&mut VerifiedGuitar<'_, '_, '_>>,
) {
    chrome::section_panel(ui, "Model list", |ui| {
        ui.horizontal_wrapped(|ui| {
            for label in ["Download selected", "Upload selected"] {
                disabled_button(ui, label);
            }
            use variax_workbench::workbench_hd_upload::{Kind, Upload};
            if editor.upload_factory.is_some() || editor.upload.is_some() {
                for (label, kind) in [
                    ("Send to guitar", Kind::Edit),
                    ("Write to slot", Kind::Store),
                    ("Upload all", Kind::All),
                ] {
                    let ready = editor.upload_factory.is_some()
                        && editor.upload.is_none()
                        && editor
                            .download
                            .as_ref()
                            .is_none_or(|download| !download.running());
                    let response = chrome::toolbar_button(ui, label, ready, UNAVAILABLE);
                    if let Some(input) = button_input(&response)
                        && let Some(factory) = editor.upload_factory.take()
                    {
                        editor.upload = Some(Upload::start(
                            factory(kind),
                            Operation::begin(Endpoint::WorkbenchHd),
                            kind,
                            input,
                        ));
                    }
                }
            } else {
                disabled_button(ui, "Upload all");
            }
            let ready = editor.download_factory.is_some()
                && editor.download.is_none()
                && editor
                    .upload
                    .as_ref()
                    .is_none_or(|upload| !upload.running());
            let response = chrome::toolbar_button(ui, "Download all", ready, UNAVAILABLE);
            if let Some(input) = button_input(&response)
                && let Some(factory) = editor.download_factory.take()
            {
                editor.download = Some(variax_workbench::workbench_hd_download::Download::start(
                    factory(),
                    Operation::begin(Endpoint::WorkbenchHd),
                    input,
                ));
            }
        });
        if let Some(download) = &mut editor.download {
            download.poll();
            if download.running() {
                ui.label(format!("{} of 60", download.completed()));
                let response = chrome::toolbar_button(
                    ui,
                    "Cancel download",
                    !download.cancelling(),
                    "Cancellation requested.",
                );
                if let Some(input) = button_input(&response) {
                    download.cancel(input);
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            } else if let Some(outcome) = download.outcome() {
                let status = match outcome {
                    Ok(_) => "Synthetic download complete.",
                    Err(error) if error.starts_with("Checked release failed") => {
                        "Download stopped; checked release failed and guitar state is unverified."
                    }
                    Err(_) => "Download stopped; guitar state is unverified.",
                };
                ui.label(status);
            }
        }
        if let Some(upload) = &mut editor.upload {
            upload.poll();
            if upload.running() {
                ui.label(format!("{} of {}", upload.completed(), upload.total()));
                let response = chrome::toolbar_button(
                    ui,
                    "Cancel upload",
                    !upload.cancelling(),
                    "Cancellation requested.",
                );
                if let Some(input) = button_input(&response) {
                    upload.cancel(input);
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            } else if let Some(result) = upload.outcome() {
                ui.label(if result.is_ok() {
                    "Synthetic upload complete."
                } else {
                    "Upload stopped; guitar state is unverified."
                });
                if matches!(upload.backup(), Some(Err(_))) {
                    ui.label("Backup failed; upload continued.");
                }
            }
        }
        let actions_top = ui.cursor().top();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding.x = 6.0;
            let has_presets = editor.drafts.selected().is_some();
            for (label, action, enabled, reason) in [
                (
                    "Select All",
                    LibrarianAction::SelectAll,
                    has_presets,
                    "Open a preset, bank, or bundle first.",
                ),
                (
                    "Copy",
                    LibrarianAction::Copy,
                    has_presets,
                    "Select a preset first.",
                ),
                (
                    "Paste",
                    LibrarianAction::Paste,
                    editor.drafts.can_paste(),
                    "Copy a preset first.",
                ),
            ] {
                let response = chrome::toolbar_button(ui, label, enabled, reason);
                if let Some(input) = button_input(&response) {
                    editor.librarian(action, input, None);
                }
            }
        });
        // Keep the controls within the existing librarian height so selecting
        // a row or restoring history cannot scroll the top bar off-screen.
        let list_height = (height - (ui.cursor().top() - actions_top)).max(72.0);
        ScrollArea::vertical()
            .id_salt("workbench-hd-models")
            // This list is nested in the scrolling workspace. Reserve its
            // viewport so the enclosing column cannot collapse it.
            .min_scrolled_height(list_height)
            .max_height(list_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for bank in 0..BANKS_PER_BUNDLE {
                    ui.strong(format!("Bank {}", bank + 1));
                    for slot in 0..PRESETS_PER_BANK {
                        let key = PresetSlot::new(bank, slot).expect("visible WB2 slot");
                        if let Some((name, dirty)) = editor.drafts.entry(key) {
                            let row = egui::Button::selectable(
                                editor.drafts.is_selected(key),
                                format!("{}  {name}", slot + 1),
                            )
                            .truncate();
                            if let Some(input) = button_input(&ui.add(row)) {
                                editor.librarian(
                                    LibrarianAction::Select(key),
                                    input,
                                    guitar.as_deref_mut(),
                                );
                            }
                            chrome::DocumentStatus::show_file_revision(
                                ui,
                                dirty,
                                editor.drafts.is_modified(key),
                            );
                        } else {
                            let name = editor.factory_name(bank, slot).unwrap_or("—");
                            ui.add(egui::Label::new(format!("{}  {name}", slot + 1)).truncate());
                        }
                    }
                }
            });
    });
}

fn selected_preset(ui: &mut Ui, editor: &mut WorkbenchHdTab, height: f32) {
    ui.push_id(editor.drafts.selected(), |ui| {
        guitar_editor(ui, editor, height);
        bottom(ui, editor);
    });
}

fn guitar_editor(ui: &mut Ui, editor: &mut WorkbenchHdTab, height: f32) {
    let width = ui.available_width();
    // Keep the reflow breakpoint stable when the body shrinks vertically.
    let row = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, BODY_ART.y));
    let (body, controls) = body_and_inspector(row, BODY_ART, BODY_ART);
    if body.width() >= BODY_ART.x * SIDE_MIN_SCALE {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            column(ui, body.width(), |ui| guitar(ui, height));
            column(ui, controls.width(), |ui| inspector(ui, editor, height));
        });
    } else {
        guitar(ui, height);
        inspector(ui, editor, height);
    }
}

fn guitar(ui: &mut Ui, height: f32) {
    Selector::new(ui.id().with("body"), &mut None, &[], "Body")
        .enabled(false)
        .show(ui);

    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), height),
        Layout::top_down(Align::Min),
        |ui| {
            BodyCanvas::new(&UiImage::missing("Body artwork unavailable"), &[])
                .placement(PickupPlacement {
                    art: BODY_ART,
                    ..PickupPlacement::default()
                })
                .interactive(false)
                .show(ui);
        },
    );
}

fn inspector(ui: &mut Ui, editor: &mut WorkbenchHdTab, height: f32) {
    ui.horizontal_wrapped(|ui| {
        for (label, action, selected) in [
            (
                "Pickups",
                super::dialogs::ViewAction::Pickups,
                !editor.strings_visible,
            ),
            (
                "Strings",
                super::dialogs::ViewAction::Strings,
                editor.strings_visible,
            ),
        ] {
            let response = chrome::toolbar_button(ui, label, !selected, "Already selected.");
            if let Some(input) = button_input(&response) {
                super::dialogs::navigate(editor, action, input);
            }
        }
        disabled_button(ui, "Pots");
    });
    if editor.strings_visible {
        super::dialogs::strings(ui, editor);
        return;
    }
    if editor.drafts.active().is_none() {
        chrome::section_panel(ui, "Pickup controls", |ui| {
            for label in ["Model", "Position", "Angle", "Level", "Wiring", "Polarity"] {
                readout(ui, label);
            }
        });
    } else {
        chrome::section_panel(ui, "Preset parameters", |ui| {
            ScrollArea::vertical()
                .id_salt("workbench-hd-parameters")
                .max_height((height - 64.0).max(100.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for key in ParameterKey::all()
                        .filter(|key| !matches!((key.group(), key.index()), ("BODY", 9 | 10)))
                    {
                        parameter(ui, editor, key, &format!("{} {}", key.group(), key.index()));
                    }
                });
        });
    }
}

fn parameter(ui: &mut Ui, editor: &mut WorkbenchHdTab, key: ParameterKey, label: &str) {
    let value = editor
        .drafts
        .active()
        .and_then(|document| document.value(key));
    if let Some(value) = value {
        ui.horizontal(|ui| {
            readout(ui, label);
            match value {
                ParameterValue::Integer(mut value) => {
                    let output =
                        drag_value(ui, &mut value, |field| field.hexadecimal(8, false, true));
                    editor.control(key, output, ParameterValue::Integer);
                }
                ParameterValue::Float(mut value) => {
                    let output = drag_value(ui, &mut value, |field| field.speed(0.01));
                    editor.control(key, output, ParameterValue::Float);
                }
            }
        });
    }
}

fn bottom(ui: &mut Ui, editor: &mut WorkbenchHdTab) {
    chrome::section_panel(ui, "Body carousel", |ui| {
        ScrollArea::horizontal()
            .id_salt("workbench-hd-bodies")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.label("Body thumbnails unavailable");
            });
    });
    ui.horizontal_wrapped(|ui| {
        let volume = ParameterKey::new("BODY", 9).expect("preset volume parameter");
        let blend = ParameterKey::new("BODY", 10).expect("magnetics blend parameter");
        if let Some(ParameterValue::Float(value)) = editor
            .drafts
            .active()
            .and_then(|document| document.value(volume))
        {
            // Workbench HD 2.15 uses the -200..60 widget grid divided by ten.
            // See docs/research/jtv-program-math.md.
            let mut grid = (value * 10.0).round() as i32;
            let output = configured_slider(ui, &mut grid, -200..=60, |slider| {
                slider
                    .clamping(egui::SliderClamping::Edits)
                    .custom_formatter(|grid, _| format!("{:.1}", grid / 10.0))
                    .custom_parser(|text| {
                        text.parse::<f64>().ok().map(|value| (value * 10.0).round())
                    })
                    .text("Preset volume")
            });
            #[cfg(test)]
            {
                editor.volume_rect = Some(output.response.rect);
            }
            editor.control(volume, output, |grid| {
                ParameterValue::Float(grid as f32 / 10.0)
            });
        } else {
            readout(ui, "Preset volume  —");
        }
        if editor
            .drafts
            .active()
            .and_then(|document| document.value(blend))
            .is_some()
        {
            parameter(ui, editor, blend, "Magnetics blend");
        } else {
            readout(ui, "Magnetics blend  —");
        }
    });
}
