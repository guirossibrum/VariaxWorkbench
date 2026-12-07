//! Presentation shared by the two global string-level dialogs.

use eframe::egui::{Response, Slider, Ui};
use std::ops::RangeInclusive;

/// Draw one vertical level control. The caller owns values and side effects.
pub fn slider(ui: &mut Ui, value: &mut f32, range: RangeInclusive<f32>, step: f64) -> Response {
    ui.add(
        Slider::new(value, range)
            .vertical()
            .step_by(step)
            .show_value(false),
    )
}

/// Equivalent drawing with typed input provenance for the HD synthetic dialog.
pub fn slider_input(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    step: f64,
) -> super::interaction::ValueOutput<f32> {
    super::interaction::configured_slider(ui, value, range, |slider| {
        slider.vertical().step_by(step).show_value(false)
    })
}
