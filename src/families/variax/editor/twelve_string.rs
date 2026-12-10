use eframe::egui::emath::GuiRounding;

use super::diagnostics::{Disposition, EditorAction, NumberEdit, NumericGesture};
use super::{Color32, Rect, TUNING, VariaxEditor, egui, theme, value_format::ValueFormat};
use variax_workbench::ui::tuning_panel::TuningOutput;
use variax_workbench::variax_tuning::{DETUNE, MIX, STRINGS, set_tuning_values};

#[derive(Clone, Copy)]
enum Control {
    Mix,
    Detune,
}

impl Control {
    fn label(self) -> &'static str {
        match self {
            Self::Mix => "Mix",
            Self::Detune => "Detune",
        }
    }

    fn compact(self, value: f64) -> String {
        match self {
            Self::Mix => self.entry().display(value),
            Self::Detune => format!("{value:.2}"),
        }
    }

    // Workbench's L6VariaxEditor sets StripFormat on both 8-point value labels.
    fn caption(self, value: f64) -> String {
        match self {
            Self::Mix => self.entry().display(value).trim_end_matches('%').to_owned(),
            Self::Detune if value.round() == 0.0 => "0".into(),
            Self::Detune => format!("{value:+.0}"),
        }
    }

    fn entry(self) -> ValueFormat {
        match self {
            Self::Mix => ValueFormat::Percent(1.0),
            Self::Detune => ValueFormat::CENTS,
        }
    }
}

impl VariaxEditor {
    pub(super) fn twelve_string_panel(
        &mut self,
        ui: &mut egui::Ui,
        tuning: &TuningOutput,
        editable: bool,
        complete_mix: bool,
    ) {
        let Some(band) = &tuning.twelve_band else {
            return;
        };
        let panel = band.twelve_string.expect("twelve-string band");
        let rows = band.twelve_rows.expect("twelve-string rows");
        let scale = band.scale;
        let painter = ui.painter().clone();
        let columns = [
            (Control::Mix, MIX, 0.0, 33.0),
            (Control::Detune, DETUNE, 35.0, 34.0),
        ];
        for (control, base, x, width) in columns {
            painter.text(
                egui::pos2(
                    panel.left() + (x + width * 0.5) * scale,
                    panel.top() - 4.0 * scale,
                ),
                egui::Align2::CENTER_CENTER,
                control.label(),
                egui::FontId::proportional(8.0 * scale),
                theme::MUTED,
            );
            for (row, rect) in tuning.rows.iter().zip(rows) {
                let id = base + row.id as u32;
                let cell = Rect::from_min_size(
                    egui::pos2(rect.left() + x * scale, rect.top()),
                    egui::vec2(width * scale, rect.height()),
                )
                .round_to_pixels(ui.ctx().pixels_per_point());
                self.twelve_string_knob(
                    ui,
                    cell,
                    control,
                    id,
                    editable && (base != MIX || !self.link_tuning_mix || complete_mix),
                );
            }
        }
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("reset-detune")
                .max_rect(panel),
        );
        let reset = controls
            .add_enabled_ui(
                editable && (DETUNE..DETUNE + 6).all(|id| self.tuning_parameter(id, 1)),
                |ui| {
                    ui.put(
                        Rect::from_center_size(
                            band.band.min + egui::vec2(50.5, 113.0) * scale,
                            egui::vec2(37.0, 14.0) * scale,
                        ),
                        egui::Button::new(egui::RichText::new("Zero").size(8.0 * scale)).small(),
                    )
                },
            )
            .inner
            .on_hover_text("Zero detune — Reset all 12-string detune amounts to zero");
        reset.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                editable && (DETUNE..DETUNE + 6).all(|id| self.tuning_parameter(id, 1)),
                "Zero detune",
            )
        });
        if reset.gained_focus() && !ui.clip_rect().contains_rect(reset.rect) {
            reset.scroll_to_me_animation(
                Some(egui::Align::Center),
                egui::style::ScrollAnimation::none(),
            );
        }
        #[cfg(test)]
        self.tuning_widgets.insert("Zero detune", reset.rect);
        if let Some(input) = variax_workbench::ui::interaction::button_input(&reset) {
            let old = std::array::from_fn(|string| {
                self.float(TUNING, DETUNE + string as u32)
                    .filter(|value| value.is_finite())
            });
            let outcome = self.apply_change(|preset| set_tuning_values(preset, DETUNE, 1, [0; 6]));
            self.record_edit(
                EditorAction::ResetDetune {
                    old,
                    new: [0.0; 6],
                    input,
                },
                if old == [Some(0.0); 6] {
                    Disposition::NoOp
                } else {
                    outcome
                },
            );
        }
    }

    fn twelve_string_knob(
        &mut self,
        ui: &mut egui::Ui,
        cell: Rect,
        control: Control,
        id: u32,
        editable: bool,
    ) {
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("twelve-string-knob", id))
                .max_rect(cell),
        );
        let Some(stored) = self
            .float(TUNING, id)
            .filter(|value| value.is_finite())
            .map(f64::from)
        else {
            ui.painter().text(
                cell.left_center(),
                egui::Align2::LEFT_CENTER,
                "—",
                egui::FontId::proportional(8.0 * cell.height() / 10.0),
                theme::DIM,
            );
            return;
        };
        let (min, max, speed, base) = match control {
            Control::Mix => (0.0, 1.0, 0.01, MIX),
            Control::Detune => (-100.0, 100.0, 1.0, DETUNE),
        };
        let editable = editable && self.tuning_parameter(id, 1);
        let editing = editable && ui.memory(|memory| memory.has_focus(ui.next_auto_id()));
        if !editing {
            ui.visuals_mut().override_text_color = Some(Color32::TRANSPARENT);
            let widgets = &mut ui.visuals_mut().widgets;
            for state in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.noninteractive,
            ] {
                state.weak_bg_fill = Color32::TRANSPARENT;
                state.bg_fill = Color32::TRANSPARENT;
                state.bg_stroke = egui::Stroke::NONE;
            }
        }
        ui.spacing_mut().interact_size = cell.size();
        ui.spacing_mut().button_padding = egui::Vec2::ZERO;
        ui.style_mut().override_font_id =
            Some(egui::FontId::proportional(8.0 * cell.height() / 10.0));
        let mut value = stored;
        let format = control.entry();
        let response = ui
            .add_enabled(
                editable,
                egui::DragValue::new(&mut value)
                    .range(min..=max)
                    .speed(speed)
                    .clamp_existing_to_range(false)
                    .custom_formatter(move |value, _| {
                        if editing {
                            format.display(value)
                        } else {
                            control.compact(value)
                        }
                    })
                    .custom_parser(move |text| {
                        if text.trim() == control.compact(stored) {
                            None
                        } else {
                            format.parse_edit(text, stored)
                        }
                    })
                    .update_while_editing(false),
            )
            .on_hover_text(format!(
                "{} {}",
                STRINGS[(id - base) as usize].0,
                control.label()
            ));
        if response.gained_focus() && !ui.clip_rect().contains_rect(response.rect) {
            response.scroll_to_me_animation(
                Some(egui::Align::Center),
                egui::style::ScrollAnimation::none(),
            );
        }
        if !editing {
            let scale = cell.height() / 10.0;
            let center = cell.left_center() + egui::vec2(5.0 * scale, 0.0);
            let painter = ui.painter();
            let edge = if editable && response.hovered() {
                theme::FOCUS
            } else {
                theme::LINE
            };
            painter.circle(
                center,
                4.5 * scale,
                theme::RAISED,
                egui::Stroke::new(1.0_f32, edge),
            );
            let angle = egui::lerp(
                -2.4..=2.4,
                ((value - min) / (max - min)).clamp(0.0, 1.0) as f32,
            );
            let tip = egui::vec2(angle.sin(), -angle.cos());
            painter.line_segment(
                [center + tip * scale, center + tip * 3.5 * scale],
                egui::Stroke::new(1.5_f32, if editable { theme::AMBER } else { theme::DIM }),
            );
            painter.text(
                cell.left_center() + egui::vec2(10.0 * scale, 0.0),
                egui::Align2::LEFT_CENTER,
                control.caption(value),
                egui::FontId::proportional(8.0 * scale),
                theme::MUTED,
            );
        }
        #[cfg(test)]
        {
            const MIX_NAMES: [&str; 6] = [
                "Low E mix",
                "A mix",
                "D mix",
                "G mix",
                "B mix",
                "High E mix",
            ];
            const DETUNE_NAMES: [&str; 6] = [
                "Low E detune",
                "A detune",
                "D detune",
                "G detune",
                "B detune",
                "High E detune",
            ];
            let names = if base == MIX { MIX_NAMES } else { DETUNE_NAMES };
            self.tuning_widgets
                .insert(names[(id - base) as usize], response.rect);
        }
        let linked = base == MIX && self.link_tuning_mix;
        let bits = (value as f32).to_bits();
        self.apply_numeric_control(
            &response,
            NumberEdit {
                slot: TUNING,
                parameter: id,
                old: stored as f32,
                new: if editable && value != stored {
                    value as f32
                } else {
                    stored as f32
                },
                gesture: NumericGesture::Dial,
            },
            |preset| {
                if linked {
                    set_tuning_values(preset, MIX, 1, [bits; 6])
                } else {
                    preset.set_parameter(TUNING, id, 1, bits)
                }
            },
        );
    }
}
