use super::egui::{self, Align, Layout, ScrollArea, Ui, vec2};
use variax_workbench::{
    ui::{
        assets::UiImage,
        body_canvas::{BodyCanvas, PickupPlacement},
        chrome::{self, LinkState},
        controls::{Selector, readout},
        editor_layout::{COLUMN_GAP, INSPECTOR_MIN_WIDTH, SIDE_MIN_SCALE, body_and_inspector},
    },
    workbench_hd_bank_bundle::{BANKS_PER_BUNDLE, PRESETS_PER_BANK},
};

const LIBRARY_WIDTH: f32 = 232.0;
const BODY_ART: egui::Vec2 = vec2(322.0, 300.0);
const UNAVAILABLE: &str = "This control is unavailable in the Workbench HD preview.";

pub(super) fn show(ui: &mut Ui, names: &[String]) {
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
                    column(ui, editor_width, positions);
                });
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                    column(ui, LIBRARY_WIDTH, |ui| library(ui, names, guitar_height));
                    column(ui, editor_width, |ui| {
                        guitar_editor(ui, guitar_height);
                        bottom(ui);
                    });
                });
            } else {
                connection(ui);
                positions(ui);
                library(ui, names, (height * 0.25).clamp(72.0, 144.0));
                guitar_editor(ui, guitar_height);
                bottom(ui);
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

fn positions(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for label in ["Link", "Neck", "2", "Middle", "4", "Bridge", "Undo", "Redo"] {
            disabled_button(ui, label);
        }
    });
}

fn disabled_button(ui: &mut Ui, label: &str) {
    chrome::toolbar_button(ui, label, false, UNAVAILABLE);
}

fn library(ui: &mut Ui, names: &[String], height: f32) {
    chrome::section_panel(ui, "Model list", |ui| {
        ui.horizontal_wrapped(|ui| {
            for label in ["Download selected", "Upload selected", "Upload all"] {
                disabled_button(ui, label);
            }
        });
        ScrollArea::vertical()
            .id_salt("workbench-hd-models")
            .min_scrolled_height(0.0)
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for bank in 0..BANKS_PER_BUNDLE {
                    ui.strong(format!("Bank {}", bank + 1));
                    for slot in 0..PRESETS_PER_BANK {
                        let index = bank * PRESETS_PER_BANK + slot;
                        let name = names.get(index).map_or("—", String::as_str);
                        ui.add(egui::Label::new(format!("{}  {name}", slot + 1)).truncate());
                    }
                }
            });
    });
}

fn guitar_editor(ui: &mut Ui, height: f32) {
    let width = ui.available_width();
    // Keep the reflow breakpoint stable when the body shrinks vertically.
    let row = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, BODY_ART.y));
    let (body, controls) = body_and_inspector(row, BODY_ART, BODY_ART);
    if body.width() >= BODY_ART.x * SIDE_MIN_SCALE {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            column(ui, body.width(), |ui| guitar(ui, height));
            column(ui, controls.width(), inspector);
        });
    } else {
        guitar(ui, height);
        inspector(ui);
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

fn inspector(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.strong("Pickups");
        disabled_button(ui, "Strings");
        disabled_button(ui, "Pots");
    });
    chrome::section_panel(ui, "Pickup controls", |ui| {
        for label in ["Model", "Position", "Angle", "Level", "Wiring", "Polarity"] {
            readout(ui, label);
        }
    });
}

fn bottom(ui: &mut Ui) {
    chrome::section_panel(ui, "Body carousel", |ui| {
        ScrollArea::horizontal()
            .id_salt("workbench-hd-bodies")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.label("Body thumbnails unavailable");
            });
    });
    ui.horizontal_wrapped(|ui| {
        readout(ui, "Preset volume  —");
        readout(ui, "Magnetics blend  —");
    });
}
