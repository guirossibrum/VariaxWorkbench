//! Model-byte selectors for Workbench HD 2.15 (product 0x00070005).
//!
//! The Device Info, backup, knob and bank mappings follow the macOS and
//! Windows host tables documented in docs/reference/jtv-capabilities.md (#507).
//! The knob and bank names are the editor's ordered labels.

use std::borrow::Cow;

use super::bank_bundle::BANKS_PER_BUNDLE;

#[cfg(test)]
mod tests;

const CLASSIC_KNOB_NAMES: [&str; 11] = [
    "STANDARD", "DROP D", "1/2 DOWN", "DROP Db", "1 DOWN", "DADGAD", "OPEN D", "BLUES G", "RESO G",
    "OPEN A", "BARITONE",
];
const JTV_89_KNOB_NAMES: [&str; 11] = [
    "STANDARD", "DROP D", "1/2 DOWN", "DROP Db", "1 DOWN", "DROP C", "m3 DOWN", "DROP B",
    "M3 DOWN", "DROP Bb", "BARITONE",
];
const SHURIKEN_KNOB_NAMES: [&str; 11] = [
    "STANDARD", "USER I", "USER II", "USER III", "USER IV", "1 DOWN", "2 DOWN", "DROP C",
    "BARITONE", "DROP A", "OCTAVE",
];

const CLASSIC_BANK_NAMES: [&str; BANKS_PER_BUNDLE] = [
    "Custom 1", "T-Model", "Spank", "Lester", "Special", "R-Billy", "Chime", "Semi", "Jazzbox",
    "Acoustic", "Reso", "Custom 2",
];
const SHURIKEN_BANK_NAMES: [&str; BANKS_PER_BUNDLE] = [
    "User I", "User II", "User III", "User IV", "Shuriken", "T-Model", "Spank", "Lester",
    "Acoustic", "Jazz", "World", "Twang",
];

/// The raw Workbench HD model byte, including values that use the host fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wb2ModelByte(u8);

/// How Workbench HD displays the model in Device Info.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceInfoLabel {
    AppendModel(&'static str),
    ReplaceProduct(&'static str),
}

impl DeviceInfoLabel {
    /// Apply the model label to the base product label.
    pub fn apply(self, product_label: &str) -> Cow<'static, str> {
        match self {
            Self::AppendModel(model) => Cow::Owned(format!("{product_label} ({model})")),
            Self::ReplaceProduct(model) => Cow::Borrowed(model),
        }
    }
}

impl Wb2ModelByte {
    pub const fn from_byte(byte: u8) -> Self {
        Self(byte)
    }

    pub const fn as_byte(self) -> u8 {
        self.0
    }

    pub const fn device_info_label(self) -> DeviceInfoLabel {
        use DeviceInfoLabel::{AppendModel, ReplaceProduct};

        match self.0 {
            1 => AppendModel("JTV-69"),
            2 => AppendModel("JTV-89"),
            3 => AppendModel("JTV-59"),
            4 => AppendModel("JTV-89F"),
            5 => ReplaceProduct("Variax Standard"),
            6 => ReplaceProduct("Shuriken Variax SR270"),
            7 => ReplaceProduct("Shuriken Variax SR250"),
            _ => AppendModel("JTV-59"),
        }
    }

    /// The dated backup's model label when the backup flag is set and a guitar ID is present.
    pub const fn backup_model_label(self) -> &'static str {
        if self.0 == 5 {
            return "Variax Std";
        }
        match self.device_info_label() {
            DeviceInfoLabel::AppendModel(model) | DeviceInfoLabel::ReplaceProduct(model) => model,
        }
    }

    /// Knob names in editor index order. Index 0 is STANDARD and MODEL has no row.
    pub const fn knob_names(self) -> &'static [&'static str; 11] {
        match self.0 {
            2 | 4 => &JTV_89_KNOB_NAMES,
            6 | 7 => &SHURIKEN_KNOB_NAMES,
            _ => &CLASSIC_KNOB_NAMES,
        }
    }

    /// Default names in editor bundle order, starting at bank index 0.
    pub const fn bank_names(self) -> &'static [&'static str; BANKS_PER_BUNDLE] {
        match self.0 {
            6 | 7 => &SHURIKEN_BANK_NAMES,
            _ => &CLASSIC_BANK_NAMES,
        }
    }
}
