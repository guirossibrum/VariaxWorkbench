//! Closed control and value domains for shared Workbench widgets.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetInput {
    Pointer,
    Keyboard,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetGesture {
    Button,
    Switch,
    Dial,
    Slider,
    Choice,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TuningString {
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
}

impl TuningString {
    pub fn from_index(index: usize) -> Option<Self> {
        [
            Self::One,
            Self::Two,
            Self::Three,
            Self::Four,
            Self::Five,
            Self::Six,
        ]
        .get(index)
        .copied()
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pickup {
    First,
    Second,
}

impl Pickup {
    pub fn from_index(index: usize) -> Option<Self> {
        [Self::First, Self::Second].get(index).copied()
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TunerView {
    Digital,
    Analog,
}

macro_rules! bounded_value {
    ($name:ident, $ty:ty, $min:literal, $max:literal) => {
        #[derive(Clone, Copy, Debug, Serialize)]
        #[serde(transparent)]
        pub struct $name($ty);

        impl $name {
            pub fn new(value: $ty) -> Option<Self> {
                ($min..=$max).contains(&value).then_some(Self(value))
            }
        }
    };
}

bounded_value!(Semitones, i32, -12, 12);
bounded_value!(MixFraction, f32, 0.0, 1.0);
bounded_value!(DetuneCents, f32, -100.0, 100.0);
bounded_value!(PickupInches, f32, 0.1, 9.5);
bounded_value!(PickupDegrees, f32, -45.0, 45.0);

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "id", rename_all = "snake_case")]
pub enum SharedWidget {
    TuningEnable {
        old: bool,
        new: bool,
    },
    TuningPresets,
    TuningMixLock {
        old: bool,
        new: bool,
    },
    TuningReset,
    TuningFlatten,
    TuningSharpen,
    TuningShiftField {
        string: TuningString,
        old: Option<Semitones>,
        new: Semitones,
    },
    TuningShiftLane {
        string: TuningString,
        old: Option<Semitones>,
        new: Semitones,
    },
    TuningMix {
        string: TuningString,
        old: Option<MixFraction>,
        new: MixFraction,
    },
    TuningDetune {
        string: TuningString,
        old: Option<DetuneCents>,
        new: DetuneCents,
    },
    BodySelect,
    PickupSelect {
        pickup: Pickup,
    },
    PickupEnable {
        pickup: Pickup,
        old: bool,
        new: bool,
    },
    PickupPosition {
        pickup: Pickup,
        old: Option<PickupInches>,
        new: PickupInches,
    },
    PickupAngle {
        pickup: Pickup,
        old: Option<PickupDegrees>,
        new: PickupDegrees,
    },
    TunerView {
        old: TunerView,
        new: TunerView,
    },
}

impl SharedWidget {
    pub const fn gesture(self) -> WidgetGesture {
        match self {
            Self::TuningEnable { .. } | Self::TuningMixLock { .. } | Self::PickupEnable { .. } => {
                WidgetGesture::Switch
            }
            Self::TuningShiftField { .. }
            | Self::TuningMix { .. }
            | Self::TuningDetune { .. }
            | Self::PickupAngle { .. } => WidgetGesture::Dial,
            Self::TuningShiftLane { .. } | Self::PickupPosition { .. } => WidgetGesture::Slider,
            Self::TunerView { .. } => WidgetGesture::Choice,
            Self::TuningPresets
            | Self::TuningReset
            | Self::TuningFlatten
            | Self::TuningSharpen
            | Self::BodySelect
            | Self::PickupSelect { .. } => WidgetGesture::Button,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::UiAction;
    use serde_json::json;

    #[test]
    fn widget_records_keep_valid_edits_when_the_stored_value_is_outside_the_domain() {
        let widget = SharedWidget::TuningShiftLane {
            string: TuningString::from_index(0).unwrap(),
            old: Semitones::new(13),
            new: Semitones::new(-12).unwrap(),
        };
        let action = UiAction::SharedWidget {
            input: WidgetInput::Keyboard,
            gesture: widget.gesture(),
            widget,
        };
        assert_eq!(
            serde_json::to_value(action).unwrap(),
            json!({
                "kind": "shared_widget", "id": "tuning_shift_lane",
                "input": "keyboard", "gesture": "slider",
                "string": "one", "old": null, "new": -12
            }),
        );
        assert!(TuningString::from_index(6).is_none());
        assert!(Pickup::from_index(2).is_none());
        assert!(MixFraction::new(f32::NAN).is_none());
        assert!(DetuneCents::new(f32::INFINITY).is_none());
        assert!(PickupInches::new(0.0).is_none());
        assert!(PickupDegrees::new(-46.0).is_none());
    }
}
