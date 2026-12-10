//! Chain block, tab, toolbar button, status chip, dialog, and section panel.
//!
//! A wide rack skin (Mod, Reverb) uses a wider chain slot than a square pedal.
//! Fitting that image into the narrow slot keeps it a thin strip. [`section_panel`]
//! places its heading on the inner margin, with no empty band above it. #219
//! uses both when it builds the PODxt page.

use eframe::egui::{self, Color32, Frame, Margin, RichText, Sense, Stroke, Vec2, vec2};

use super::assets::{self, UiImage};
use super::controls::paint_led;
use super::interaction::{ValueChange, WidgetInput, button_input};
use super::theme::{
    AMBER, BAR, BG, BODY, COMPACT, DIM, FOCUS, FOCUS_RING, HD, LINE, MUTED, PODXT, RADIUS_CONTROL,
    RADIUS_PANEL, RAISED, SECTION, SPACE_16, STATUS, TARGET, TEXT, TITLE, VARIAX,
};

/// Aspect at or above this is a rack skin, not a stomp pedal.
pub const RACK_ASPECT: f32 = 2.5;
/// Slot for a wide Mod or Reverb skin. Taller once the image is contained.
pub const RACK_SLOT: Vec2 = vec2(220.0, 96.0);
/// Slot for a square pedal.
pub const STOMP_SLOT: Vec2 = vec2(92.0, 72.0);

/// Hover text for Detect devices when this build cannot scan USB.
pub const DETECTION_UNAVAILABLE: &str = "USB presence detection is unavailable in this build.";

/// Family accent on a tab. Colour is never the only active signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Variax,
    Podxt,
    Hd,
}

impl Family {
    pub fn accent(self) -> Color32 {
        match self {
            Self::Variax => VARIAX,
            Self::Podxt => PODXT,
            Self::Hd => HD,
        }
    }
}

/// Connection sentences from the approved specification.
///
/// For [`LinkState::LinkedBridge`], the tab name is the guitar model.
/// For [`LinkState::NoDevice`] and [`LinkState::HdUnsupported`], it is the
/// family and the open file. The chip never says synced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    NoDevice,
    IdentityPending,
    LinkedBridge,
    Uncertain,
    Disconnected,
    HdUnsupported,
}

impl LinkState {
    pub fn chip(self) -> &'static str {
        match self {
            Self::NoDevice => "No device",
            Self::IdentityPending => "USB detected · identity pending",
            Self::LinkedBridge => "USB bridge detected · guitar identity pending",
            Self::Uncertain => "USB presence could not be verified",
            Self::Disconnected => "Disconnected · editing the open file",
            Self::HdUnsupported => "Live connection not supported yet",
        }
    }

    pub fn tab_title(self, name: &str) -> String {
        match self {
            Self::NoDevice | Self::HdUnsupported => name.to_owned(),
            Self::IdentityPending | Self::LinkedBridge => format!("{name} · identity pending"),
            Self::Uncertain => format!("{name} · presence unknown"),
            Self::Disconnected => format!("{name} · disconnected"),
        }
    }
}

/// Width and height of the chain image. A wide skin gets [`RACK_SLOT`].
pub fn chain_slot(pixels: [usize; 2]) -> Vec2 {
    let aspect = match pixels {
        [0, _] | [_, 0] => 1.0,
        [width, height] => width as f32 / height as f32,
    };
    if aspect >= RACK_ASPECT {
        RACK_SLOT
    } else {
        STOMP_SLOT
    }
}

/// One chain block: image, name, and one LED. Clicking the image selects it.
/// Clicking the lamp toggles bypass. Off dims the image. The name stays readable.
pub struct ChainBlock<'a> {
    name: &'a str,
    on: &'a mut bool,
    selected: bool,
    image: Option<&'a UiImage>,
    enabled: bool,
}

pub struct ChainBlockOutput {
    pub response: egui::Response,
    pub toggled: bool,
    /// The LED's action, independent of the artwork's selection response.
    pub change: Option<ValueChange<bool>>,
}

impl<'a> ChainBlock<'a> {
    pub fn new(name: &'a str, on: &'a mut bool) -> Self {
        Self {
            name,
            on,
            selected: false,
            image: None,
            enabled: true,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn image(mut self, image: &'a UiImage) -> Self {
        self.image = Some(image);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> ChainBlockOutput {
        let ChainBlock {
            name,
            on,
            selected,
            image,
            enabled,
        } = self;
        let slot = chain_slot(image.map(|image| image.pixels).unwrap_or([0, 0]));
        let mut change = None;
        let laid_out = ui.vertical(|ui| {
            ui.set_min_width(slot.x);
            ui.horizontal(|ui| {
                let sense = if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let (led_rect, led) = ui.allocate_exact_size(vec2(TARGET, TARGET), sense);
                paint_led(ui.painter(), led_rect.center(), *on, enabled);
                if enabled && let Some(input) = button_input(&led) {
                    let old = *on;
                    *on = !old;
                    change = Some(ValueChange {
                        old,
                        new: *on,
                        input,
                    });
                }
                ui.label(
                    RichText::new(name)
                        .size(COMPACT)
                        .color(if enabled { TEXT } else { DIM }),
                );
            });
            let (art_rect, art) = ui.allocate_exact_size(
                slot,
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            if let Some(image) = image {
                let tint = if *on && enabled {
                    Color32::WHITE
                } else {
                    Color32::from_gray(140)
                };
                assets::paint_tinted(ui, image, art_rect, tint);
            } else {
                ui.painter().rect_filled(art_rect, RADIUS_CONTROL, RAISED);
            }
            art
        });
        if selected {
            ui.painter().rect_stroke(
                laid_out.response.rect,
                RADIUS_CONTROL,
                Stroke::new(2.0_f32, AMBER),
                egui::StrokeKind::Inside,
            );
        }
        ChainBlockOutput {
            response: laid_out.inner,
            toggled: change.is_some(),
            change,
        }
    }
}

const UNSAVED_DOCUMENT: &str = "Unsaved";

/// Independent status for the editable document and its device slot.
#[derive(Clone, Copy, Debug)]
pub struct DocumentStatus {
    pub unsaved: bool,
    pub differs_from_device_slot: bool,
}

impl DocumentStatus {
    pub fn show(self, ui: &mut egui::Ui) {
        Self::show_labels(
            ui,
            self.unsaved,
            self.differs_from_device_slot
                .then_some("Modified · not stored on device"),
        );
    }

    pub fn show_file_revision(ui: &mut egui::Ui, unsaved: bool, differs_from_original: bool) {
        Self::show_labels(
            ui,
            unsaved,
            differs_from_original.then_some("Modified from original"),
        );
    }

    fn show_labels(ui: &mut egui::Ui, unsaved: bool, modification: Option<&str>) {
        if unsaved || modification.is_some() {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let Some(label) = modification {
                    ui.add(egui::Label::new(RichText::new(label).small()).extend());
                }
                if unsaved {
                    ui.colored_label(AMBER, UNSAVED_DOCUMENT);
                }
            });
        }
    }
}

/// The family handles each response through its typed close actions.
pub struct CloseButtons {
    pub save: egui::Response,
    pub keep_editing: egui::Response,
    pub discard: egui::Response,
}

pub fn close_buttons(ui: &mut egui::Ui, save_unavailable: Option<&str>) -> CloseButtons {
    let buttons = ui
        .horizontal(|ui| {
            let keep_editing = ui.button("Keep editing");
            let discard = ui.button("Discard");
            let save = match save_unavailable {
                Some(reason) => ui
                    .add_enabled(false, egui::Button::new("Save"))
                    .on_disabled_hover_text(reason),
                None => ui.button("Save"),
            };
            CloseButtons {
                save,
                keep_editing,
                discard,
            }
        })
        .inner;
    if let Some(reason) = save_unavailable {
        ui.label(reason);
    }
    buttons
}

#[cfg(test)]
mod close_button_tests {
    use super::*;

    #[test]
    fn close_buttons_follow_cancel_discard_save_order_and_disable_unavailable_save() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let buttons = close_buttons(ui, Some("The draft cannot be saved here."));
                assert!(buttons.keep_editing.rect.left() < buttons.discard.rect.left());
                assert!(buttons.discard.rect.left() < buttons.save.rect.left());
                assert!(!buttons.save.enabled());
            });
        });
    }
}

/// A document tab. The active tab is a filled plate plus its family accent.
/// Dirty state is the word `Unsaved`. Close is a 32px control.
pub struct DocumentTab<'a> {
    pub title: &'a str,
    pub family: Family,
    pub active: bool,
    pub unsaved: bool,
}

pub struct TabOutput {
    pub response: egui::Response,
    pub close: egui::Response,
}

impl DocumentTab<'_> {
    pub fn show(self, ui: &mut egui::Ui) -> TabOutput {
        ui.horizontal(|ui| {
            let painter = ui.painter().clone();
            let title =
                painter.layout_no_wrap(self.title.into(), egui::FontId::proportional(BODY), TEXT);
            let marker = self.unsaved.then(|| {
                painter.layout_no_wrap(
                    UNSAVED_DOCUMENT.into(),
                    egui::FontId::proportional(COMPACT),
                    TEXT,
                )
            });
            let marker_width = marker.as_ref().map_or(0.0, |marker| marker.size().x + 8.0);
            let width = (12.0 + title.size().x + marker_width + 8.0).clamp(240.0, 360.0);
            let (rect, response) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
            let fill = if response.hovered() {
                Color32::from_rgb(0x2c, 0x31, 0x38)
            } else if self.active {
                RAISED
            } else {
                BG
            };
            painter.rect_filled(rect, RADIUS_CONTROL, fill);
            let accent = egui::Rect::from_min_size(rect.min, vec2(4.0, rect.height()));
            painter.rect_filled(
                accent,
                0.0,
                if self.active {
                    self.family.accent()
                } else {
                    LINE
                },
            );
            let title_start = rect.left_center() + vec2(12.0, 0.0);
            if let Some(marker) = marker {
                painter.galley(
                    rect.right_center() - vec2(8.0 + marker.size().x, marker.size().y / 2.0),
                    marker,
                    TEXT,
                );
            }
            let title_width = width - 12.0 - marker_width - 8.0;
            let title = if title.size().x > title_width {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    self.title.into(),
                    egui::FontId::proportional(BODY),
                    TEXT,
                );
                job.wrap.max_width = title_width;
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                painter.layout_job(job)
            } else {
                title
            };
            let elided = title.elided;
            painter.galley(title_start - vec2(0.0, title.size().y / 2.0), title, TEXT);
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    response.enabled(),
                    self.active,
                    self.title,
                )
            });
            let response = if elided {
                response.on_hover_text(self.title)
            } else {
                response
            };
            if response.has_focus() {
                painter.rect_stroke(
                    rect.expand(FOCUS_RING),
                    RADIUS_CONTROL,
                    Stroke::new(FOCUS_RING, FOCUS),
                    egui::StrokeKind::Outside,
                );
            }
            let close = ui
                .add(
                    egui::Button::new(RichText::new("×").size(BODY)).min_size(vec2(TARGET, TARGET)),
                )
                .on_hover_text("Close");
            TabOutput { response, close }
        })
        .inner
    }
}

/// Text button for the top bar. A disabled button explains itself in hover text.
pub fn toolbar_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    disabled_reason: &str,
) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).size(BODY)).min_size(vec2(TARGET, TARGET));
    let response = ui.add_enabled(enabled, button);
    if enabled {
        response
    } else {
        response.on_disabled_hover_text(disabled_reason)
    }
}

/// Short connection phrase. The sentence is the signal. Colour is not required.
pub fn status_chip(ui: &mut egui::Ui, state: LinkState) -> egui::Response {
    Frame::new()
        .fill(BAR)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(RADIUS_CONTROL)
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.label(RichText::new(state.chip()).size(STATUS).color(MUTED))
        })
        .response
}

pub struct DialogButton<'a> {
    pub label: &'a str,
    pub safe: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogEvent {
    Pressed(usize),
    Dismissed,
}

pub struct DialogOutput {
    pub event: Option<DialogEvent>,
    /// Input at the chosen button, backdrop, or Escape dismissal.
    pub input: Option<WidgetInput>,
    /// True when the safe button already holds keyboard focus this frame.
    pub safe_focused: bool,
}

/// Raised dialog on a scrim. Focus starts on the safe button. Escape cancels.
/// Tab cycles the buttons through egui. Enter activates the focused button.
///
/// The title is the dialog id. Closing clears the first-focus flag so the next
/// open focuses the safe button again.
pub fn dialog(
    ctx: &egui::Context,
    open: &mut bool,
    title: &str,
    message: &str,
    buttons: &[DialogButton<'_>],
) -> DialogOutput {
    let id = egui::Id::new(("shared-ui-dialog", title));
    let arm_id = id.with("focus-safe");
    if !*open {
        ctx.data_mut(|data| {
            data.remove::<bool>(arm_id);
        });
        return DialogOutput {
            event: None,
            input: None,
            safe_focused: false,
        };
    }
    let arm = ctx.data(|data| data.get_temp::<bool>(arm_id).unwrap_or(true));
    let frame = Frame::new()
        .fill(RAISED)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(RADIUS_PANEL)
        .inner_margin(Margin::same(16));
    let mut pressed = None;
    let mut safe_focused = false;
    let any_safe = buttons.iter().any(|button| button.safe);
    let modal = egui::Modal::new(id).frame(frame).show(ctx, |ui| {
        ui.set_min_width(360.0);
        ui.set_max_width(720.0);
        ui.label(RichText::new(title).size(TITLE).strong().color(TEXT));
        egui::ScrollArea::vertical()
            .id_salt(("dialog-body", title))
            .max_height(420.0)
            .show(ui, |ui| {
                ui.label(RichText::new(message).size(BODY).color(TEXT));
            });
        ui.horizontal(|ui| {
            let mut arm_focus = arm;
            for (index, button) in buttons.iter().enumerate() {
                let response = ui.add(
                    egui::Button::new(RichText::new(button.label).size(BODY))
                        .min_size(vec2(TARGET, TARGET)),
                );
                let focus_target = button.safe || (!any_safe && index == 0);
                if arm_focus && focus_target {
                    response.request_focus();
                    arm_focus = false;
                }
                if response.has_focus() && focus_target {
                    safe_focused = true;
                }
                if let Some(input) = button_input(&response) {
                    pressed = Some((DialogEvent::Pressed(index), input));
                }
            }
        });
    });
    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    let interaction = if modal.should_close() {
        let input = button_input(&modal.backdrop_response).unwrap_or_else(|| {
            if escape && !modal.response.should_close() {
                WidgetInput::Keyboard
            } else {
                WidgetInput::Other
            }
        });
        Some((DialogEvent::Dismissed, input))
    } else {
        pressed
    };
    if interaction.is_some() {
        *open = false;
        ctx.data_mut(|data| {
            data.remove::<bool>(arm_id);
        });
    } else if arm {
        ctx.data_mut(|data| data.insert_temp(arm_id, false));
    }
    DialogOutput {
        event: interaction.map(|(event, _)| event),
        input: interaction.map(|(_, input)| input),
        safe_focused,
    }
}

/// Outer rect and the heading rect of a section.
///
/// The heading is the first child. Its top is the panel top plus the 16px
/// inner margin. There is no spacer above it.
pub struct SectionPanel {
    pub outer: egui::Rect,
    pub heading: egui::Rect,
}

pub fn section_panel(
    ui: &mut egui::Ui,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
) -> SectionPanel {
    let mut heading = egui::Rect::NOTHING;
    let shown = Frame::new()
        .fill(RAISED)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(RADIUS_PANEL)
        .inner_margin(Margin::same(SPACE_16 as i8))
        .show(ui, |ui| {
            let label = ui.label(RichText::new(title).size(SECTION).strong().color(TEXT));
            heading = label.rect;
            body(ui);
        });
    SectionPanel {
        outer: shown.response.rect,
        heading,
    }
}
