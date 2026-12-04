//! Guitar body with pickup sprites.
//!
//! The caller owns each pickup's position, angle, and on/off state. This
//! canvas paints the body and reports gestures. Position is inches along the
//! approved map, angle is degrees, and a drag does not write either value.
//! A selected pickup is painted last. The body draws no selection box.
//!
//! #189 hits a pickup only where the transformed pixel's alpha is above 204,
//! measures the move circle on the padded image buffer, drags from the press
//! point, rebases rotation when Ctrl changes, and selects on mouse press.
//! A rotate drag starts with precision off. The first sample that sees Ctrl
//! held rebases the offset and adds no angle. Later samples use fine rotation.
//! #190 places a pickup from that body's `UpdateBodyImage` limits. #191 paints
//! each body's wireframe on the Body tab at its native size ([`paint_body_outline`]).
//! That drawing is not stretched over the guitar photo.
//! [`fitted_stage`] is the uniform size of the photo in a well. The caller
//! chooses the well; this canvas does not change pickup placement.

use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2, vec2};

use crate::session_log::{
    Disposition, Endpoint, Pickup, PickupDegrees, PickupInches, SharedWidget,
};

use super::assets::{self, UiImage};
use super::interaction::{self, WidgetInput};
use super::theme::{BG, LINE, RADIUS_PANEL};

/// Spank body art, and the art size the default placement uses.
pub const DEFAULT_ART: Vec2 = vec2(426.0, 412.0);
/// Horizontal pixel of 0.1 inches on [`DEFAULT_ART`].
pub const DEFAULT_X_AT_MIN: f32 = 68.0;
/// Pixel span from 0.1 inches to 9.5 inches on [`DEFAULT_ART`].
pub const DEFAULT_X_SPAN: f32 = 318.0;
/// Vertical center of every pickup on [`DEFAULT_ART`].
pub const DEFAULT_Y: f32 = 215.0;
pub const POSITION_MIN: f32 = 0.1;
pub const POSITION_MAX: f32 = 9.5;
pub const ANGLE_MIN: f32 = -45.0;
pub const ANGLE_MAX: f32 = 45.0;
/// Earlier move-circle fraction of the sprite height.
///
/// Hit testing no longer uses this. Workbench measures the circle on the
/// padded buffer: `(buffer_side / 2) as f64 * 0.5`, and the inside test is
/// strict.
pub const MOVE_RADIUS_OF_HEIGHT: f32 = 0.25;
/// One percent of the −45°…+45° range, per screen pixel. Up increases the angle.
pub const ROTATE_DEGREES_PER_PIXEL: f32 = 0.9;
/// Ctrl uses this fraction of [`ROTATE_DEGREES_PER_PIXEL`].
pub const FINE_ROTATE: f32 = 0.1;
/// Sprite width, as a fraction of the art width, when the image has no pixels.
///
/// 120 / 426 is the Spank pickup on the Spank body.
pub const FALLBACK_SPRITE_WIDTH: f32 = 120.0 / 426.0;
/// Body-panel origin of the wireframe (`l6Panel2.Add(..., 44, 3, 238, 148)`).
pub const OUTLINE_X: f32 = 44.0;
pub const OUTLINE_Y: f32 = 3.0;
/// Size of that label before `SetImage` replaces it with the file's size.
pub const OUTLINE_SLOT: Vec2 = vec2(238.0, 148.0);

/// Body photo origin on the Workbench panel, in parent pixels.
pub const BODY_IMAGE_X: i32 = 12;
pub const BODY_IMAGE_Y: i32 = 132;
/// Pickup row added at y = 267 with height 160. Its center is art y = 215.
pub const PICKUP_ROW_Y: i32 = 267;
pub const PICKUP_ROW_HEIGHT: i32 = 160;
/// `L6PickupControl.Update` places the picture in a fixed 120px slot.
pub const PICKUP_SLOT_PX: i32 = 120;

const _: () = assert!(PICKUP_ROW_Y + PICKUP_ROW_HEIGHT / 2 - BODY_IMAGE_Y == 215);

/// `UpdateBodyImage` component bounds, in parent pixels.
///
/// `setBounds(left, y, right − left, height)` keeps the pickup row's y and
/// height. An id missing from that switch uses 20…458.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickupLimits {
    pub left: i32,
    pub right: i32,
}

impl PickupLimits {
    /// Art centers for these bounds.
    ///
    /// The image center is `left − 12 + (int)((right − left − 120) * t) + 60`
    /// at art y = 215. `t` is inches normalized from 0.1…9.5.
    pub fn placement(self) -> PickupPlacement {
        let travel = (self.right - self.left - PICKUP_SLOT_PX) as f32;
        let x_min = (self.left - BODY_IMAGE_X + PICKUP_SLOT_PX / 2) as f32;
        PickupPlacement {
            art: DEFAULT_ART,
            x_min,
            x_max: x_min + travel,
            y: DEFAULT_Y,
        }
    }
}

/// The seventeen `UpdateBodyImage` ranges. Any other id uses 20…458.
pub fn pickup_limits(model_id: u32) -> PickupLimits {
    let (left, right) = match model_id {
        0x0310_0000..=0x0310_0002 => (-5, 458),
        0x0310_0003 => (-15, 483),
        0x0310_0004 => (-8, 503),
        0x0310_0005 => (-10, 488),
        0x0310_0006 => (-25, 547),
        0x0310_0007 => (-74, 546),
        0x0310_0008 => (-28, 457),
        0x0310_0009 => (40, 458),
        0x0310_000A => (8, 499),
        0x0310_000B => (0, 458),
        0x0310_000C..=0x0310_000D => (-5, 458),
        0x0310_000E => (17, 503),
        0x0310_000F => (10, 458),
        0x0310_0010 => (0, 477),
        0x0310_0011 => (8, 428),
        0x0310_0018 => (27, 415),
        0x0310_0019 => (20, 458),
        _ => (20, 458),
    };
    PickupLimits { left, right }
}

/// Placement for one body model. The editor passes this to [`BodyCanvas::placement`].
pub fn placement_for_body(model_id: u32) -> PickupPlacement {
    pickup_limits(model_id).placement()
}

/// Where inches land on one body's artwork.
///
/// `x_min` and `x_max` are the art-pixel centers at 0.1 and 9.5 inches.
/// The default is Workbench's unmatched-body limits (20…458), which is
/// `68 + (int)(318 * t)` at `y = 215`. Spank (`0x03100003`) has its own
/// limits; use [`placement_for_body`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickupPlacement {
    pub art: Vec2,
    pub x_min: f32,
    pub x_max: f32,
    pub y: f32,
}

impl Default for PickupPlacement {
    fn default() -> Self {
        Self {
            art: DEFAULT_ART,
            x_min: DEFAULT_X_AT_MIN,
            x_max: DEFAULT_X_AT_MIN + DEFAULT_X_SPAN,
            y: DEFAULT_Y,
        }
    }
}

impl PickupPlacement {
    /// Art-pixel center for `inches`, clamped to 0.1…9.5.
    ///
    /// The horizontal pixel is `x_min + (int)((x_max − x_min) * t)`, the same
    /// truncating cast as `L6PickupControl.Update`. The endpoints are exact.
    pub fn position_to_art(self, inches: f32) -> Pos2 {
        let inches = if inches.is_finite() {
            inches.clamp(POSITION_MIN, POSITION_MAX)
        } else {
            POSITION_MIN
        };
        let span = POSITION_MAX - POSITION_MIN;
        let t = (inches - POSITION_MIN) / span;
        let travel = self.x_max - self.x_min;
        let dx = if travel.is_finite() {
            trunc_toward_zero(travel * t)
        } else {
            0.0
        };
        Pos2::new(self.x_min + dx, self.y)
    }

    /// Continuous inverse of the endpoint map, before the truncating cast.
    pub fn art_x_to_position(self, x: f32) -> f32 {
        let span = self.x_max - self.x_min;
        if !span.is_finite() || span == 0.0 || !x.is_finite() {
            return POSITION_MIN;
        }
        let t = (x - self.x_min) / span;
        (POSITION_MIN + t * (POSITION_MAX - POSITION_MIN)).clamp(POSITION_MIN, POSITION_MAX)
    }

    pub fn screen_scale(self, art_rect: Rect) -> f32 {
        if self.art.x <= f32::EPSILON {
            1.0
        } else {
            art_rect.width() / self.art.x
        }
    }

    /// Screen center of the fixed pickup slot at `inches` inside the art rect.
    pub fn screen_point(self, art_rect: Rect, inches: f32) -> Pos2 {
        art_rect.min + self.position_to_art(inches).to_vec2() * self.screen_scale(art_rect)
    }

    /// Rotation and hit-test anchor for the actual pickup image.
    pub fn pickup_screen_point(self, art_rect: Rect, inches: f32, pixels: [usize; 2]) -> Pos2 {
        let padded = padded_side(pixels[0], pixels[1]) as i64;
        let slot = i64::from(PICKUP_SLOT_PX);
        // The original truncates each signed division separately.
        let offset_x = (padded / 2 - (padded - slot) / 2 - slot / 2) as f32;
        self.screen_point(art_rect, inches) + vec2(offset_x * self.screen_scale(art_rect), 0.0)
    }
}

/// Java `(int)` cast: truncate toward zero.
fn trunc_toward_zero(value: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    (value as i32) as f32
}

fn drag_divisor(placement: PickupPlacement, source_px: [usize; 2]) -> f32 {
    // Drawing subtracts the fixed slot from the component width. Dragging
    // subtracts the square image buffer of the pickup at the press point.
    let component_width = placement.x_max - placement.x_min + PICKUP_SLOT_PX as f32;
    component_width - padded_side(source_px[0], source_px[1]) as f32
}

fn position_after_drag(origin: f32, art_dx: f32, divisor: f32) -> f32 {
    // An image that fills or exceeds the component has no usable travel.
    // Returning to the press point also restores the exact starting value.
    if !divisor.is_finite() || divisor <= 0.0 || !art_dx.is_finite() || art_dx == 0.0 {
        return origin;
    }
    let span = POSITION_MAX - POSITION_MIN;
    let normalized_origin = (origin - POSITION_MIN) / span;
    let normalized = (normalized_origin + art_dx / divisor).clamp(0.0, 1.0);
    normalized * span + POSITION_MIN
}

/// New angle after a vertical drag. `screen_dy` is positive downward.
pub fn rotate_degrees(origin: f32, screen_dy: f32, fine: bool) -> f32 {
    if !origin.is_finite() || !screen_dy.is_finite() {
        return ANGLE_MIN;
    }
    let per_pixel = if fine {
        ROTATE_DEGREES_PER_PIXEL * FINE_ROTATE
    } else {
        ROTATE_DEGREES_PER_PIXEL
    };
    (origin - screen_dy * per_pixel).clamp(ANGLE_MIN, ANGLE_MAX)
}

/// Sprite size in art pixels. A missing image uses the Spank fraction of `art`.
pub fn sprite_art_size(pixels: [usize; 2], art: Vec2) -> Vec2 {
    if pixels[0] == 0 || pixels[1] == 0 {
        let width = art.x * FALLBACK_SPRITE_WIDTH;
        return vec2(width, width);
    }
    vec2(pixels[0] as f32, pixels[1] as f32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickupZone {
    Move,
    Rotate,
}

/// Workbench hits a transformed pixel only when its alpha is above this.
pub const PICKUP_ALPHA_MIN: u8 = 204;

/// `local` is the pointer relative to the sprite center, in the same units as
/// `sprite`. `sprite` is the source image size at one screen pixel per image
/// pixel, and the image is an opaque rectangle. The move circle is the padded
/// buffer's circle, which does not depend on rotation.
pub fn zone_at(local: Vec2, sprite: Vec2) -> Option<PickupZone> {
    if sprite.x <= 0.0 || sprite.y <= 0.0 || !local.x.is_finite() || !local.y.is_finite() {
        return None;
    }
    let source = [sprite.x.round() as usize, sprite.y.round() as usize];
    pickup_hit(Pos2::ZERO + local, Pos2::ZERO, source, 1.0, 0.0, None)
}

/// One painted pickup. The last entry is the topmost, so the canvas passes
/// selected sprites last.
#[derive(Clone, Copy, Debug)]
pub struct SpriteHit {
    pub index: usize,
    pub center: Pos2,
    pub sprite: Vec2,
    pub angle_degrees: f32,
    pub selected: bool,
}

/// Topmost sprite under `pointer`. `paint_order` is back to front.
///
/// Each sprite is an opaque rectangle at one screen pixel per image pixel.
/// The canvas itself calls [`pickup_hit`] with the image scale and pixels.
pub fn hit_sprite(pointer: Pos2, paint_order: &[SpriteHit]) -> Option<(usize, PickupZone)> {
    if !pointer.x.is_finite() || !pointer.y.is_finite() {
        return None;
    }
    for sprite in paint_order.iter().rev() {
        if sprite.sprite.x <= 0.0 || sprite.sprite.y <= 0.0 {
            continue;
        }
        let source = [
            sprite.sprite.x.round() as usize,
            sprite.sprite.y.round() as usize,
        ];
        if let Some(zone) = pickup_hit(
            pointer,
            sprite.center,
            source,
            1.0,
            sprite.angle_degrees,
            None,
        ) {
            return Some((sprite.index, zone));
        }
    }
    None
}

/// Hit one pickup the way `L6PickupControl` does.
///
/// `source_px` is the unrotated image. `scale` is screen pixels per image
/// pixel. `rgba` is unmultiplied row-major RGBA of that image. `None`, or a
/// buffer whose length is not `width * height * 4`, is an opaque rectangle.
/// The editor gets that rectangle until it passes bytes to [`BodyCanvas::alphas`].
///
/// The image is centered in a square buffer of `(max(width, height) * 1.15)`
/// pixels, truncated toward zero. The pointer's buffer pixel is that
/// transformed image. It misses unless the pixel's alpha is above
/// [`PICKUP_ALPHA_MIN`]. Inside that pixel, the move circle has radius
/// `(buffer_side / 2) * 0.5` around the buffer center, and the comparison is
/// strict. Rotation matches the painted sprite (`to_radians`), not Workbench's
/// `3.14159` constant; the two differ by less than a thousandth of a pixel.
pub fn pickup_hit(
    pointer: Pos2,
    center: Pos2,
    source_px: [usize; 2],
    scale: f32,
    angle_degrees: f32,
    rgba: Option<&[u8]>,
) -> Option<PickupZone> {
    let pad = padded_side(source_px[0], source_px[1]);
    if pad == 0
        || !scale.is_finite()
        || scale <= f32::EPSILON
        || !angle_degrees.is_finite()
        || !pointer.x.is_finite()
        || !pointer.y.is_finite()
        || !center.x.is_finite()
        || !center.y.is_finite()
    {
        return None;
    }
    let anchor = (pad / 2) as f32;
    let buffer = (pointer - center) / scale + vec2(anchor, anchor);
    let ix = buffer.x.floor() as i32;
    let iy = buffer.y.floor() as i32;
    if ix < 0 || iy < 0 || ix >= pad as i32 || iy >= pad as i32 {
        return None;
    }
    let alpha = transformed_alpha(ix, iy, pad, source_px, angle_degrees, rgba);
    if alpha <= PICKUP_ALPHA_MIN {
        return None;
    }
    Some(zone_for_pixel(ix, iy, pad))
}

fn padded_side(width: usize, height: usize) -> usize {
    let side = width.max(height);
    if side == 0 {
        0
    } else {
        (side as f64 * 1.15) as usize
    }
}

fn zone_for_pixel(ix: i32, iy: i32, pad: usize) -> PickupZone {
    let half = (pad / 2) as f64;
    let dx = ix as f64 - half;
    let dy = iy as f64 - half;
    let radius = half * 0.5;
    if dx * dx + dy * dy < radius * radius {
        PickupZone::Move
    } else {
        PickupZone::Rotate
    }
}

fn transformed_alpha(
    ix: i32,
    iy: i32,
    pad: usize,
    source_px: [usize; 2],
    angle_degrees: f32,
    rgba: Option<&[u8]>,
) -> u8 {
    let anchor = (pad / 2) as f32;
    let inverse = egui::emath::Rot2::from_angle(-angle_degrees.to_radians());
    let sample = inverse * vec2(ix as f32 + 0.5 - anchor, iy as f32 + 0.5 - anchor);
    let buffer = sample + vec2(anchor, anchor);
    let origin_x = ((pad / 2) - (source_px[0] / 2)) as f32;
    let origin_y = ((pad / 2) - (source_px[1] / 2)) as f32;
    let x = buffer.x - origin_x;
    let y = buffer.y - origin_y;
    let width = source_px[0];
    let height = source_px[1];
    let expected = width.saturating_mul(height).saturating_mul(4);
    if let Some(rgba) = rgba.filter(|rgba| rgba.len() == expected) {
        // The inverse transform projects pixel centers. Interpolation indexes
        // the source pixels by integers, whose centers are half a pixel in.
        bilinear_alpha(rgba, width, height, x - 0.5, y - 0.5)
    } else if (0.0..width as f32).contains(&x) && (0.0..height as f32).contains(&y) {
        255
    } else {
        0
    }
}

fn bilinear_alpha(rgba: &[u8], width: usize, height: usize, x: f32, y: f32) -> u8 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let sample = |px: i32, py: i32| -> f32 {
        if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
            return 0.0;
        }
        let index = (py as usize * width + px as usize) * 4 + 3;
        rgba[index] as f32
    };
    let alpha = sample(x0, y0) * (1.0 - tx) * (1.0 - ty)
        + sample(x0 + 1, y0) * tx * (1.0 - ty)
        + sample(x0, y0 + 1) * (1.0 - tx) * ty
        + sample(x0 + 1, y0 + 1) * tx * ty;
    alpha.round().clamp(0.0, 255.0) as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragKind {
    Move,
    Rotate,
}

/// A gesture. The value is the proposed position or angle, already clamped.
/// The caller stores it, including grouping one drag into one undo step.
/// Indices identify the logical pickup slots when set with
/// [`BodyCanvas::pickup_slots`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BodyEvent {
    DragStarted {
        index: usize,
        kind: DragKind,
    },
    Moved {
        index: usize,
        inches: f32,
    },
    Rotated {
        index: usize,
        degrees: f32,
    },
    DragFinished {
        index: usize,
        kind: DragKind,
    },
    /// A click on a pickup. The caller selects it and shows Pickups.
    PickupClicked {
        index: usize,
    },
    /// A double-click. The caller toggles that pickup and keeps one enabled.
    PickupToggled {
        index: usize,
    },
    /// A click on the body, away from every pickup. The caller shows Body type.
    BodyClicked,
}

pub struct PickupSprite<'a> {
    pub position_inches: f32,
    pub angle_degrees: f32,
    pub enabled: bool,
    pub selected: bool,
    pub image: &'a UiImage,
}

pub struct BodyCanvas<'a> {
    body: &'a UiImage,
    pickups: &'a [PickupSprite<'a>],
    pickup_slots: Option<&'a [Pickup]>,
    /// One unmultiplied RGBA buffer per pickup, in pickup order.
    alphas: &'a [Option<&'a [u8]>],
    placement: PickupPlacement,
    interactive: bool,
}

/// Size of `art` fitted inside `available` with one scale, capped at 64.
///
/// The tighter side wins, so the picture is not stretched. A non-positive
/// art side is treated as 1.
pub fn fitted_stage(art: Vec2, available: Vec2) -> Vec2 {
    let art = art.max(vec2(1.0, 1.0));
    let scale = (available.x / art.x)
        .min(available.y / art.y)
        .clamp(0.0, 64.0);
    art * scale
}

impl<'a> BodyCanvas<'a> {
    pub fn new(body: &'a UiImage, pickups: &'a [PickupSprite<'a>]) -> Self {
        Self {
            body,
            pickups,
            pickup_slots: None,
            alphas: &[],
            placement: PickupPlacement::default(),
            interactive: true,
        }
    }

    /// Identify the pickup represented by each sprite. Pass the slots in the
    /// same order as the sprites, omitting the slot of any missing sprite.
    /// Without a mapping, events use the sprite slice order.
    pub fn pickup_slots(mut self, slots: &'a [Pickup]) -> Self {
        assert_eq!(slots.len(), self.pickups.len());
        assert!(
            slots.len() <= 2
                && !matches!(
                    slots,
                    [Pickup::First, Pickup::First] | [Pickup::Second, Pickup::Second]
                )
        );
        self.pickup_slots = Some(slots);
        self
    }

    /// Per-pickup hit pixels, in pickup order. Each buffer is unmultiplied
    /// RGBA with `width * height * 4` bytes, the same pixels as the texture.
    /// A missing entry is an opaque rectangle of `image.pixels`.
    pub fn alphas(mut self, alphas: &'a [Option<&'a [u8]>]) -> Self {
        self.alphas = alphas;
        self
    }

    pub fn placement(mut self, placement: PickupPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> BodyOutput {
        let placement = self.placement;
        let available = ui.available_size();
        let size = fitted_stage(placement.art, available);
        let (stage, _) = ui.allocate_exact_size(
            vec2(available.x.max(size.x), size.y.max(1.0)),
            Sense::hover(),
        );
        let art_rect = Rect::from_center_size(stage.center(), size);
        paint_well(ui, stage);

        let paint_order = paint_order(self.pickups);
        let scale = placement.screen_scale(art_rect);
        let placed: Vec<SpriteHit> = paint_order
            .iter()
            .copied()
            .map(|index| placed_sprite(self.pickups, index, placement, art_rect, scale))
            .collect();
        if self.body.missing || self.body.texture.is_none() {
            let visible_art = art_rect.intersect(ui.clip_rect());
            assets::paint_placeholder(
                ui.painter(),
                &self.body.name,
                art_rect,
                body_placeholder_label_bounds(visible_art, &placed),
            );
        } else {
            paint_image(ui, self.body, art_rect);
        }
        for sprite in &placed {
            paint_pickup(
                ui,
                self.pickups[sprite.index].image,
                sprite,
                self.pickups[sprite.index].enabled,
                scale,
            );
        }

        let id = ui.id().with("variax-body-canvas");
        let sense = if self.interactive {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(art_rect, id, sense);
        let mut events = Vec::new();
        if self.interactive {
            interact(
                ui,
                &Gesture {
                    response: &response,
                    id,
                    art_rect,
                    placed: &placed,
                    pickups: self.pickups,
                    pickup_slots: self.pickup_slots,
                    alphas: self.alphas,
                    placement,
                    scale,
                },
                &mut events,
            );
        } else if let Some(drag) = ui.data(|data| data.get_temp::<ActiveDrag>(id)) {
            ui.data_mut(|data| data.remove::<ActiveDrag>(id));
            events.push(BodyEvent::DragFinished {
                index: drag.index,
                kind: drag.kind,
            });
        }
        BodyOutput {
            response,
            events,
            art_rect,
        }
    }
}

pub struct BodyOutput {
    pub response: egui::Response,
    pub events: Vec<BodyEvent>,
    pub art_rect: Rect,
}

#[derive(Clone, Copy)]
struct ActiveDrag {
    index: usize,
    kind: DragKind,
    /// Pointer position where the button went down.
    press: Pos2,
    origin_inches: f32,
    /// Angle at the last Ctrl change, in degrees.
    angle_origin: f32,
    /// Screen dy from `press` at that Ctrl change. Positive is downward.
    dy_origin: f32,
    fine: bool,
    reported_inches: f32,
    reported_degrees: f32,
    scale: f32,
    drag_divisor: f32,
}

fn paint_order(pickups: &[PickupSprite<'_>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..pickups.len())
        .filter(|&index| {
            let pickup = &pickups[index];
            pickup.position_inches.is_finite() && pickup.angle_degrees.is_finite()
        })
        .collect();
    order.sort_by_key(|&index| pickups[index].selected);
    order
}

fn placed_sprite(
    pickups: &[PickupSprite<'_>],
    index: usize,
    placement: PickupPlacement,
    art_rect: Rect,
    scale: f32,
) -> SpriteHit {
    let pickup = &pickups[index];
    SpriteHit {
        index,
        center: placement.pickup_screen_point(
            art_rect,
            pickup.position_inches,
            pickup.image.pixels,
        ),
        sprite: sprite_art_size(pickup.image.pixels, placement.art) * scale,
        angle_degrees: pickup.angle_degrees,
        selected: pickup.selected,
    }
}

fn body_placeholder_label_bounds(art: Rect, pickups: &[SpriteHit]) -> Rect {
    if pickups.is_empty() {
        return art;
    }
    // Keep the label clear of the pickup row, including rotated sprites.
    let mut above = art;
    let mut below = art;
    for pickup in pickups {
        let (sin, cos) = pickup.angle_degrees.to_radians().sin_cos();
        let rotated_height = pickup.sprite.x * sin.abs() + pickup.sprite.y * cos.abs();
        let half_height = rotated_height.max(pickup.sprite.y) * 0.5;
        above.max.y = above.max.y.min(pickup.center.y - half_height);
        below.min.y = below.min.y.max(pickup.center.y + half_height);
    }
    if above.height() >= below.height() {
        above
    } else {
        below
    }
}

fn paint_well(ui: &egui::Ui, stage: Rect) {
    let painter = ui.painter();
    painter.rect_filled(stage, RADIUS_PANEL, BG);
    painter.rect_stroke(
        stage,
        RADIUS_PANEL,
        Stroke::new(1.0_f32, LINE),
        egui::StrokeKind::Inside,
    );
}

/// `Images.GetBodyWireImagePath`. An id with no entry is
/// `bodies/wireframe/strat.png`. Spank (`0x0310_0003`) is that file too.
pub fn wireframe_path(model_id: u32) -> &'static str {
    match model_id {
        0x0310_0000..=0x0310_0001 => "bodies/wireframe/tele.png",
        0x0310_0002 => "bodies/wireframe/thinline.png",
        0x0310_0003 => "bodies/wireframe/strat.png",
        0x0310_0004..=0x0310_0006 => "bodies/wireframe/lespaul.png",
        0x0310_0007 => "bodies/wireframe/juniorsinglecut.png",
        0x0310_0008 => "bodies/wireframe/lpspecial.png",
        0x0310_0009 => "bodies/wireframe/firebird.png",
        0x0310_000A => "bodies/wireframe/gretsch6120.png",
        0x0310_000B => "bodies/wireframe/sparklejet.png",
        0x0310_000C => "bodies/wireframe/ric6.png",
        0x0310_000D => "bodies/wireframe/ric12.png",
        0x0310_000E => "bodies/wireframe/es335.png",
        0x0310_000F => "bodies/wireframe/casino.png",
        0x0310_0010 => "bodies/wireframe/es175.png",
        0x0310_0011 => "bodies/wireframe/super400.png",
        0x0310_0012 => "bodies/wireframe/martind28.png",
        0x0310_0013 => "bodies/wireframe/martind12_28.png",
        0x0310_0014 => "bodies/wireframe/martin018.png",
        0x0310_0015 => "bodies/wireframe/guildf212.png",
        0x0310_0016 => "bodies/wireframe/j200.png",
        0x0310_0017 => "bodies/wireframe/dobro.png",
        0x0310_0018 => "bodies/wireframe/sitar.png",
        0x0310_0019 => "bodies/wireframe/danelectro.png",
        0x0310_001A => "bodies/wireframe/banjo.png",
        0x0310_001B => "bodies/wireframe/tricone.png",
        _ => "bodies/wireframe/strat.png",
    }
}

/// Where the Body-tab wireframe is drawn.
///
/// Workbench adds the label at (44, 3) with a 238×148 slot, then
/// `L6ImageLabel.SetImage(image, true)` resizes it to the file's width and
/// height. A missing file, or one with no pixels, keeps the slot. `scale`
/// multiplies the offset and the size. A non-positive or non-finite scale
/// is 1.
pub fn outline_rect(panel_min: Pos2, image: &UiImage, scale: f32) -> Rect {
    let scale = outline_scale(scale);
    let origin = panel_min + vec2(OUTLINE_X, OUTLINE_Y) * scale;
    Rect::from_min_size(origin, outline_pixels(image) * scale)
}

/// Paint one body's wireframe on the Body tab, at the file's native size.
///
/// `panel_min` is the body panel's top-left, not the guitar photo. `paintIcon`
/// draws the image 1:1 from the label origin, so a loaded file is not fitted
/// into 238×148 and is not drawn on the photo. A missing file paints its name
/// in that slot.
pub fn paint_body_outline(ui: &egui::Ui, image: &UiImage, panel_min: Pos2, scale: f32) {
    paint_image(ui, image, outline_rect(panel_min, image, scale));
}

fn outline_pixels(image: &UiImage) -> Vec2 {
    if !image.missing && image.pixels[0] > 0 && image.pixels[1] > 0 {
        vec2(image.pixels[0] as f32, image.pixels[1] as f32)
    } else {
        OUTLINE_SLOT
    }
}

fn outline_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn paint_image(ui: &egui::Ui, image: &UiImage, rect: Rect) {
    let Some(texture) = image.texture.as_ref().filter(|_| !image.missing) else {
        assets::paint(ui, image, rect);
        return;
    };
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn paint_pickup(ui: &egui::Ui, image: &UiImage, sprite: &SpriteHit, enabled: bool, scale: f32) {
    if let Some(texture) = image.texture.as_ref().filter(|_| !image.missing) {
        let [width, height] = image.pixels;
        let origin = -vec2((width / 2) as f32, (height / 2) as f32) * scale;
        let far = origin + sprite.sprite;
        let rotation = egui::emath::Rot2::from_angle(sprite.angle_degrees.to_radians());
        let corners = [origin, vec2(far.x, origin.y), far, vec2(origin.x, far.y)];
        let color = Color32::from_white_alpha(if enabled { 255 } else { 102 });
        let uvs = [
            Pos2::new(0.0, 0.0),
            Pos2::new(1.0, 0.0),
            Pos2::new(1.0, 1.0),
            Pos2::new(0.0, 1.0),
        ];
        let mut mesh = egui::Mesh::with_texture(texture.id());
        for (corner, uv) in corners.into_iter().zip(uvs) {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: sprite.center + rotation * corner,
                uv,
                color,
            });
        }
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        ui.painter().add(egui::Shape::mesh(mesh));
    } else {
        assets::paint(
            ui,
            image,
            Rect::from_center_size(sprite.center, sprite.sprite),
        );
    }
}

#[derive(Clone, Copy)]
struct Gesture<'a> {
    response: &'a egui::Response,
    id: egui::Id,
    art_rect: Rect,
    placed: &'a [SpriteHit],
    pickups: &'a [PickupSprite<'a>],
    pickup_slots: Option<&'a [Pickup]>,
    alphas: &'a [Option<&'a [u8]>],
    placement: PickupPlacement,
    scale: f32,
}

fn source_pixels(image: &UiImage, placement: PickupPlacement) -> [usize; 2] {
    if image.pixels[0] > 0 && image.pixels[1] > 0 {
        image.pixels
    } else {
        let art = sprite_art_size([0, 0], placement.art);
        [
            art.x.round().max(0.0) as usize,
            art.y.round().max(0.0) as usize,
        ]
    }
}

fn locate(
    pointer: Pos2,
    placed: &[SpriteHit],
    pickups: &[PickupSprite<'_>],
    alphas: &[Option<&[u8]>],
    placement: PickupPlacement,
    scale: f32,
) -> Option<(usize, PickupZone)> {
    if !pointer.x.is_finite() || !pointer.y.is_finite() {
        return None;
    }
    for sprite in placed.iter().rev() {
        let image = pickups[sprite.index].image;
        let rgba = alphas.get(sprite.index).copied().flatten();
        if let Some(zone) = pickup_hit(
            pointer,
            sprite.center,
            source_pixels(image, placement),
            scale,
            sprite.angle_degrees,
            rgba,
        ) {
            return Some((sprite.index, zone));
        }
    }
    None
}

fn interact(ui: &mut egui::Ui, gesture: &Gesture<'_>, events: &mut Vec<BodyEvent>) {
    let Gesture {
        response,
        id,
        art_rect,
        placed,
        pickups,
        pickup_slots,
        alphas,
        placement,
        scale,
    } = *gesture;
    let logical_index = |sprite_index| match pickup_slots.map(|slots| slots[sprite_index]) {
        Some(Pickup::First) => 0,
        Some(Pickup::Second) => 1,
        None => sprite_index,
    };
    let fine = ui.input(|input| input.modifiers.ctrl);
    let pointer = response.interact_pointer_pos();
    let hover = pointer.and_then(|pos| locate(pos, placed, pickups, alphas, placement, scale));
    let dragging = ui.data(|data| data.get_temp::<ActiveDrag>(id));
    if let Some(kind) = dragging
        .map(|drag| drag.kind)
        .or(hover.map(|(_, zone)| match zone {
            PickupZone::Move => DragKind::Move,
            PickupZone::Rotate => DragKind::Rotate,
        }))
    {
        let cursor = match kind {
            DragKind::Move => CursorIcon::ResizeHorizontal,
            DragKind::Rotate => CursorIcon::ResizeVertical,
        };
        ui.ctx().set_cursor_icon(cursor);
    }
    if let Some((_, zone)) = hover {
        let _ = response.clone().on_hover_text(match zone {
            PickupZone::Move => {
                "Drag horizontally to move this pickup. Double-click to turn it on or off."
            }
            PickupZone::Rotate => {
                "Drag vertically to rotate this pickup. Ctrl drags in finer steps. \
                 Double-click to turn it on or off."
            }
        });
    }

    if let Some(mut drag) = dragging {
        if response.dragged()
            && let Some(now) = pointer
        {
            if let Some(event) = step_drag(ui, &mut drag, now, fine) {
                events.push(event);
            }
            // Ctrl can rebase the angle without moving it. Keep that origin.
            ui.data_mut(|data| data.insert_temp(id, drag));
        }
        if response.drag_stopped() {
            ui.data_mut(|data| data.remove::<ActiveDrag>(id));
            events.push(BodyEvent::DragFinished {
                index: drag.index,
                kind: drag.kind,
            });
        }
        return;
    }

    // Workbench selects the tab in mousePressed, before a drag can start.
    if ui.input(|input| input.pointer.primary_pressed()) && response.is_pointer_button_down_on() {
        let pos = ui.input(|input| input.pointer.press_origin()).or(pointer);
        if let Some(pos) = pos {
            if let Some((index, _)) = locate(pos, placed, pickups, alphas, placement, scale) {
                let index = logical_index(index);
                events.push(BodyEvent::PickupClicked { index });
                if let Some(pickup) = Pickup::from_index(index) {
                    record(ui, SharedWidget::PickupSelect { pickup });
                }
            } else if art_rect.contains(pos) {
                events.push(BodyEvent::BodyClicked);
                record(ui, SharedWidget::BodySelect);
            }
        }
    }

    if response.drag_started() {
        let origin = ui.input(|input| input.pointer.press_origin()).or(pointer);
        if let Some(origin) = origin
            && let Some((index, zone)) = locate(origin, placed, pickups, alphas, placement, scale)
            && let Some(now) = pointer
        {
            let kind = match zone {
                PickupZone::Move => DragKind::Move,
                PickupZone::Rotate => DragKind::Rotate,
            };
            let inches = pickups[index].position_inches;
            let degrees = pickups[index].angle_degrees;
            let mut drag = ActiveDrag {
                index: logical_index(index),
                kind,
                press: origin,
                origin_inches: inches,
                angle_origin: degrees,
                dy_origin: 0.0,
                // Workbench's `m_precision_mode` starts false for a drag.
                // The first sample latches Ctrl below.
                fine: false,
                reported_inches: inches,
                reported_degrees: degrees,
                scale,
                drag_divisor: drag_divisor(
                    placement,
                    source_pixels(pickups[index].image, placement),
                ),
            };
            events.push(BodyEvent::DragStarted {
                index: drag.index,
                kind,
            });
            if let Some(event) = step_drag(ui, &mut drag, now, fine) {
                events.push(event);
            }
            ui.data_mut(|data| data.insert_temp(id, drag));
        }
        return;
    }

    // A double-click anywhere on this canvas is still one widget click. Only a
    // double-click that lands on a pickup toggles it. A second click on the
    // body, even inside the double-click window, is a body click. The press
    // already reported the tab, so release does not report it again.
    let pos = pointer.or(ui.input(|input| input.pointer.press_origin()));
    if response.double_clicked()
        && let Some(pos) = pos
        && let Some((index, _)) = locate(pos, placed, pickups, alphas, placement, scale)
    {
        let slot = logical_index(index);
        events.push(BodyEvent::PickupToggled { index: slot });
        if let Some(pickup) = Pickup::from_index(slot) {
            let old = pickups[index].enabled;
            record(
                ui,
                SharedWidget::PickupEnable {
                    pickup,
                    old,
                    new: !old,
                },
            );
        }
    }
}

fn record(ui: &egui::Ui, widget: SharedWidget) {
    interaction::record(
        ui.ctx(),
        Endpoint::Variax,
        widget,
        WidgetInput::Pointer,
        Disposition::Accepted,
    );
}

fn step_drag(ui: &egui::Ui, drag: &mut ActiveDrag, now: Pos2, fine: bool) -> Option<BodyEvent> {
    let total = now - drag.press;
    match drag.kind {
        DragKind::Move => {
            let art_dx = if drag.scale.abs() <= f32::EPSILON {
                0.0
            } else {
                total.x / drag.scale
            };
            let inches = position_after_drag(drag.origin_inches, art_dx, drag.drag_divisor);
            if (inches - drag.reported_inches).abs() <= 1.0e-4 {
                None
            } else {
                if let (Some(pickup), Some(new)) =
                    (Pickup::from_index(drag.index), PickupInches::new(inches))
                {
                    record(
                        ui,
                        SharedWidget::PickupPosition {
                            pickup,
                            old: PickupInches::new(drag.reported_inches),
                            new,
                        },
                    );
                }
                drag.reported_inches = inches;
                Some(BodyEvent::Moved {
                    index: drag.index,
                    inches,
                })
            }
        }
        DragKind::Rotate => {
            // Precision starts false. Ctrl on this sample, including the first
            // sample of a drag that already has Ctrl held, keeps the current
            // angle and measures the next pixels from here. That sample adds
            // no angle. Position is not rebased and does not use this flag.
            if fine != drag.fine {
                drag.angle_origin = drag.reported_degrees;
                drag.dy_origin = total.y;
                drag.fine = fine;
            }
            let degrees = rotate_degrees(drag.angle_origin, total.y - drag.dy_origin, drag.fine);
            if (degrees - drag.reported_degrees).abs() <= 1.0e-4 {
                None
            } else {
                if let (Some(pickup), Some(new)) =
                    (Pickup::from_index(drag.index), PickupDegrees::new(degrees))
                {
                    record(
                        ui,
                        SharedWidget::PickupAngle {
                            pickup,
                            old: PickupDegrees::new(drag.reported_degrees),
                            new,
                        },
                    );
                }
                drag.reported_degrees = degrees;
                Some(BodyEvent::Rotated {
                    index: drag.index,
                    degrees,
                })
            }
        }
    }
}
