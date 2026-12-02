//! Shared Workbench HD open and non-overwriting save operations.

use std::path::{Path, PathBuf};

use super::{
    bank_bundle::{BANKS_PER_BUNDLE, PRESETS_PER_BANK, Wb2Bank, Wb2Bundle, Wb2PresetRecord},
    model::Wb2ModelByte,
    preset::PresetParameter,
    preview::{FILE_BYTES_CEILING, FileKind},
};
use crate::shared::{document, file};

pub struct Document {
    source: PathBuf,
    kind: FileKind,
    names: Vec<String>,
    bytes: Vec<u8>,
}

/// A complete ordered parameter revision for one zero-based bank and slot.
pub struct PresetEdits<'a> {
    pub bank_index: usize,
    pub slot_index: usize,
    pub parameters: &'a [PresetParameter],
}

type BankEdits<'a> = [Option<&'a [PresetParameter]>; PRESETS_PER_BANK];

impl Document {
    pub fn open(source: PathBuf, expected: FileKind) -> Result<Self, String> {
        let bytes = file::open_candidate(&source, FILE_BYTES_CEILING)?;
        Self::parse(source, bytes, Some(expected))
    }

    pub fn parse(
        source: PathBuf,
        bytes: Vec<u8>,
        expected: Option<FileKind>,
    ) -> Result<Self, String> {
        if bytes.len() as u64 > FILE_BYTES_CEILING {
            return Err("File exceeds the offline open size limit.".into());
        }
        let kind = FileKind::identify(&bytes)
            .filter(|kind| expected.is_none_or(|expected| *kind == expected))
            .ok_or_else(|| match expected {
                Some(kind) => format!("Expected a {} (FORM/{}).", kind.label(), kind.tag()),
                None => "Expected a Workbench HD preset, bank, or bundle.".into(),
            })?;
        let names = kind.read_names(&bytes)?;
        Ok(Self {
            source,
            kind,
            names,
            bytes,
        })
    }

    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn kind(&self) -> FileKind {
        self.kind
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn preset_record(&self, bank: usize, slot: usize) -> Result<Wb2PresetRecord<'_>, String> {
        let record = match self.kind {
            FileKind::Preset if bank == 0 && slot == 0 => {
                return Wb2PresetRecord::parse(&self.bytes);
            }
            FileKind::Bank if bank == 0 => {
                Wb2Bank::parse(&self.bytes)?.presets().get(slot).cloned()
            }
            FileKind::Bundle => Wb2Bundle::parse(&self.bytes)?
                .banks()
                .get(bank)
                .and_then(|bank| bank.presets().get(slot))
                .cloned(),
            _ => None,
        };
        record.ok_or_else(|| "Workbench HD preset position is outside the open file.".into())
    }

    /// Adopt the new path only once publication has succeeded.
    pub fn save_as(&mut self, destination: PathBuf) -> Result<(), String> {
        self.save_as_with_edits(destination, &[])
    }

    /// Save the retained editor revision without changing its history or the
    /// original file. The caller can update its saved checkpoint on success.
    pub fn save_as_with_edits(
        &mut self,
        destination: PathBuf,
        edits: &[PresetEdits<'_>],
    ) -> Result<(), String> {
        let updated = (!edits.is_empty())
            .then(|| self.encode_edits(edits))
            .transpose()?;
        document::save_new(&destination, updated.as_deref().unwrap_or(&self.bytes))?;
        if let Some(updated) = updated {
            self.bytes = updated;
        }
        self.source = destination;
        Ok(())
    }

    fn encode_edits(&self, edits: &[PresetEdits<'_>]) -> Result<Vec<u8>, String> {
        let bank_count = if self.kind == FileKind::Bundle {
            BANKS_PER_BUNDLE
        } else {
            1
        };
        let slot_count = if self.kind == FileKind::Preset {
            1
        } else {
            PRESETS_PER_BANK
        };
        let mut revisions = [[None; PRESETS_PER_BANK]; BANKS_PER_BUNDLE];
        for edit in edits {
            if edit.bank_index >= bank_count || edit.slot_index >= slot_count {
                return Err("Workbench HD preset position is outside the open file.".into());
            }
            let slot = &mut revisions[edit.bank_index][edit.slot_index];
            if slot.replace(edit.parameters).is_some() {
                return Err(
                    "More than one revision was supplied for a Workbench HD preset.".into(),
                );
            }
        }

        match self.kind {
            FileKind::Preset => Ok(Wb2PresetRecord::parse(&self.bytes)?
                .with_parameters(revisions[0][0].expect("one standalone revision"))?
                .into_owned()),
            FileKind::Bank => encode_bank(&Wb2Bank::parse(&self.bytes)?, revisions[0]),
            FileKind::Bundle => {
                let bundle = Wb2Bundle::parse(&self.bytes)?;
                let banks = bundle
                    .banks()
                    .iter()
                    .zip(revisions)
                    .map(|(bank, edits)| encode_bank(bank, edits))
                    .collect::<Result<Vec<_>, _>>()?;
                bundle.encode_banks(banks)
            }
        }
    }
}

fn encode_bank(bank: &Wb2Bank<'_>, edits: BankEdits<'_>) -> Result<Vec<u8>, String> {
    let presets = bank
        .presets()
        .iter()
        .zip(edits)
        .map(|(record, parameters)| match parameters {
            Some(parameters) => record.with_parameters(parameters),
            None => Ok(std::borrow::Cow::Borrowed(record.as_bytes())),
        })
        .collect::<Result<Vec<_>, _>>()?;
    bank.encode_presets(presets)
}

#[derive(Clone, Copy)]
pub enum BackupLabel {
    User,
    Guitar(Option<Wb2ModelByte>),
}

/// H27 name using the shared UTC clock. The original format uses an
/// abbreviated month, a two-digit day and minute/second, and a 12-hour clock.
pub fn dated_bundle_name(label: BackupLabel, unix_seconds: u64) -> String {
    let label = match label {
        BackupLabel::User => "User",
        BackupLabel::Guitar(Some(model)) => model.backup_model_label(),
        BackupLabel::Guitar(None) => "JTV",
    };
    let (_, date) = line6_devices::backup::utc(unix_seconds);
    let (year, rest) = date.split_once('-').expect("UTC year");
    let (date, time) = rest.split_once(' ').expect("UTC date and time");
    let (month, day) = date.split_once('-').expect("UTC month and day");
    let month: usize = month.parse().expect("UTC month");
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][month - 1];
    let hour: u8 = time[..2].parse().expect("UTC hour");
    let clock_hour = (hour + 11) % 12 + 1;
    let minute = &time[3..5];
    let second = &time[6..8];
    let period = if hour < 12 { "AM" } else { "PM" };
    format!("{label} Backup {month}-{day}-{year} {clock_hour}.{minute}.{second}{period}.bun")
}

impl FileKind {
    pub const fn open_action(self) -> crate::session_log::ShellAction {
        use crate::session_log::ShellAction::*;
        match self {
            Self::Preset => OpenWb2Preset,
            Self::Bank => OpenWb2Bank,
            Self::Bundle => OpenWb2Bundle,
        }
    }

    pub const fn save_action(self) -> crate::session_log::ShellAction {
        use crate::session_log::ShellAction::*;
        match self {
            Self::Preset => SaveWb2PresetAs,
            Self::Bank => SaveWb2BankAs,
            Self::Bundle => SaveWb2BundleAs,
        }
    }
}

#[cfg(test)]
mod tests;
