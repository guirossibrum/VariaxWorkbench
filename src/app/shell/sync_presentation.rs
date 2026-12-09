//! Shared device-tab presentation for an automatic library read.
use super::{egui, tabs::SyncLabels};
use variax_workbench::ui::interaction::button_input;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::editor) enum Phase {
    Waiting { resource: &'static str },
    Reading { done: usize, total: usize },
    Cancelling,
}

pub(super) fn show(ui: &mut egui::Ui, labels: SyncLabels, phase: Phase) -> bool {
    match phase {
        Phase::Waiting { resource } => {
            ui.label(format!("Waiting for {resource} sync…"));
        }
        Phase::Reading { done, total } => {
            ui.label(format!("Reading {} · {done}/{total}", labels.library));
        }
        Phase::Cancelling => {
            ui.label("Stopping read…");
        }
    }
    !matches!(phase, Phase::Cancelling) && button_input(&ui.button(labels.cancel)).is_some()
}

pub(super) fn show_empty(ui: &mut egui::Ui, labels: SyncLabels, failure: Option<&str>) {
    if let Some(failure) = failure {
        ui.heading(format!("Could not read the {} library", labels.resource));
        ui.label(failure);
    } else {
        ui.heading(format!("No {} library is available", labels.resource));
        ui.label("No library has been downloaded or opened.");
    }
}
