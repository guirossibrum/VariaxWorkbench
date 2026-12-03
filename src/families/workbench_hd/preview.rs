//! Read-only Workbench HD file previews for the desktop and CLI.

use super::{
    bank_bundle::{Wb2Bank, Wb2Bundle},
    preset::Wb2Preset,
};

/// Input bound for all three Workbench HD preview formats.
pub const FILE_BYTES_CEILING: u64 = 16 * 1024 * 1024;

/// Identify the FORM type before handing the complete file to its reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Preset,
    Bank,
    Bundle,
}

impl FileKind {
    pub fn identify(bytes: &[u8]) -> Option<Self> {
        match (bytes.get(..4), bytes.get(8..12)) {
            (Some(b"FORM"), Some(b"WB2P")) => Some(Self::Preset),
            (Some(b"FORM"), Some(b"WB2K")) => Some(Self::Bank),
            (Some(b"FORM"), Some(b"WB2B")) => Some(Self::Bundle),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Preset => "whd",
            Self::Bank => "bnk",
            Self::Bundle => "bun",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Preset => "Workbench HD preset",
            Self::Bank => "Workbench HD bank",
            Self::Bundle => "Workbench HD bundle",
        }
    }

    pub const fn tag(self) -> &'static str {
        match self {
            Self::Preset => "WB2P",
            Self::Bank => "WB2K",
            Self::Bundle => "WB2B",
        }
    }

    /// Validate the file and return display names in bank and slot order.
    pub fn read_names(self, bytes: &[u8]) -> Result<Vec<String>, String> {
        self.map_presets(bytes, preset_name)
    }

    pub(super) fn map_presets<T>(
        self,
        bytes: &[u8],
        mut map: impl FnMut(&Wb2Preset<'_>) -> T,
    ) -> Result<Vec<T>, String> {
        Ok(match self {
            Self::Preset => vec![map(&Wb2Preset::parse(bytes)?)],
            Self::Bank => Wb2Bank::parse(bytes)?
                .presets()
                .iter()
                .map(|record| map(record.preset()))
                .collect(),
            Self::Bundle => Wb2Bundle::parse(bytes)?
                .banks()
                .iter()
                .flat_map(|bank| bank.presets())
                .map(|record| map(record.preset()))
                .collect(),
        })
    }
}

pub(super) fn preset_name(preset: &Wb2Preset<'_>) -> String {
    match preset.name {
        Some(name) if !name.is_empty() => String::from_utf8_lossy(name).into_owned(),
        _ => "Unnamed preset".into(),
    }
}
