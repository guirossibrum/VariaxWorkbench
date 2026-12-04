//! Offline Workbench HD 2.15 bank and bundle files (inventory row H19).
//!
//! The factory bundle has HEAD + LIST/BANK, and each bank has HEAD +
//! LIST/PRST. Header payloads and complete WB2P records are retained so that
//! writing or regrouping presets does not normalize unknown fields.

use std::{borrow::Cow, path::Path};

use crate::shared::{
    document,
    iff::{chunks, container},
};

use super::preset::{PresetParameter, Wb2Preset};

mod backup;
pub use backup::{BackupLabel, LocalCalendar, dated_backup_basename};

mod host_calendar;
mod upload;
pub use upload::{
    Upload, UploadOutcome, UploadPreset, UploadTransport, upload_presets,
    upload_presets_with_calendar,
};

pub use line6_devices::family::workbench_hd::{BANKS_PER_BUNDLE, PRESETS_PER_BANK};

/// A validated preset and the complete WB2P bytes used when writing it.
#[derive(Clone, Debug)]
pub struct Wb2PresetRecord<'a> {
    bytes: &'a [u8],
    preset: Wb2Preset<'a>,
}

impl<'a> Wb2PresetRecord<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        Ok(Self {
            bytes,
            preset: Wb2Preset::parse(bytes)?,
        })
    }

    pub fn preset(&self) -> &Wb2Preset<'a> {
        &self.preset
    }

    pub fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// Patch value words in place while retaining every other source byte.
    pub(super) fn with_parameters(
        &self,
        parameters: &[PresetParameter],
    ) -> Result<Cow<'a, [u8]>, String> {
        let original = &self.preset.parameters;
        if original.len() != parameters.len()
            || original.iter().zip(parameters).any(|(before, after)| {
                (before.group, before.index, before.type_tag)
                    != (after.group, after.index, after.type_tag)
            })
        {
            return Err(
                "WB2P edits must retain the source PARM groups, indices, and types.".into(),
            );
        }
        let mut bytes = Cow::Borrowed(self.bytes);
        if original != parameters {
            let mut edited = parameters.iter();
            Wb2Preset::parse_with_parameter_offsets(self.bytes, |before, offset| {
                let after = edited.next().expect("validated original PARM count");
                if before.value_bits != after.value_bits {
                    bytes.to_mut()[offset..offset + 4]
                        .copy_from_slice(&after.value_bits.to_be_bytes());
                }
            })?;
        }
        Ok(bytes)
    }
}

#[derive(Clone, Debug)]
pub struct Wb2Bank<'a> {
    header: Header<'a>,
    presets: [Wb2PresetRecord<'a>; PRESETS_PER_BANK],
}

impl<'a> Wb2Bank<'a> {
    /// Build a bank from a HEAD payload and five validated presets in file order.
    pub fn new(
        header: &'a [u8],
        presets: [Wb2PresetRecord<'a>; PRESETS_PER_BANK],
    ) -> Result<Self, String> {
        Ok(Self {
            header: Header::new(header)?,
            presets,
        })
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let (header, presets) = read_form(bytes, b"WB2K", b"PRST", Wb2PresetRecord::parse)?;
        Ok(Self { header, presets })
    }

    pub fn header(&self) -> &'a [u8] {
        self.header.payload
    }

    pub fn presets(&self) -> &[Wb2PresetRecord<'a>; PRESETS_PER_BANK] {
        &self.presets
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        self.encode_presets(self.presets.iter().map(Wb2PresetRecord::as_bytes))
    }

    pub(super) fn encode_presets(
        &self,
        presets: impl IntoIterator<Item = impl AsRef<[u8]>>,
    ) -> Result<Vec<u8>, String> {
        write_form(b"WB2K", b"PRST", self.header, presets)
    }

    /// Atomically save a new bank file without replacing an existing path.
    pub fn save_new(&self, path: &Path) -> Result<(), String> {
        document::save_new(path, &self.to_bytes()?)
    }
}

#[derive(Clone, Debug)]
pub struct Wb2Bundle<'a> {
    header: Header<'a>,
    banks: [Wb2Bank<'a>; BANKS_PER_BUNDLE],
}

impl<'a> Wb2Bundle<'a> {
    /// Build a bundle from a HEAD payload and twelve banks in file order.
    pub fn new(header: &'a [u8], banks: [Wb2Bank<'a>; BANKS_PER_BUNDLE]) -> Result<Self, String> {
        Ok(Self {
            header: Header::new(header)?,
            banks,
        })
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let (header, banks) = read_form(bytes, b"WB2B", b"BANK", Wb2Bank::parse)?;
        Ok(Self { header, banks })
    }

    pub fn header(&self) -> &'a [u8] {
        self.header.payload
    }

    pub fn banks(&self) -> &[Wb2Bank<'a>; BANKS_PER_BUNDLE] {
        &self.banks
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let banks = self.banks.iter().map(Wb2Bank::to_bytes);
        self.encode_banks(banks.collect::<Result<Vec<_>, _>>()?)
    }

    pub(super) fn encode_banks(
        &self,
        banks: impl IntoIterator<Item = impl AsRef<[u8]>>,
    ) -> Result<Vec<u8>, String> {
        write_form(b"WB2B", b"BANK", self.header, banks)
    }

    /// Atomically save a new bundle file without replacing an existing path.
    pub fn save_new(&self, path: &Path) -> Result<(), String> {
        document::save_new(path, &self.to_bytes()?)
    }
}

#[derive(Clone, Copy, Debug)]
struct Header<'a> {
    payload: &'a [u8],
    padding: u8,
}

impl<'a> Header<'a> {
    fn new(payload: &'a [u8]) -> Result<Self, String> {
        if payload.len() < 12 {
            return Err("Workbench HD HEAD must contain at least 12 bytes".into());
        }
        Ok(Self {
            payload,
            padding: 0,
        })
    }
}

fn read_form<'a, T, const N: usize>(
    bytes: &'a [u8],
    kind: &[u8; 4],
    list_kind: &[u8; 4],
    read_record: impl Fn(&'a [u8]) -> Result<T, String>,
) -> Result<(Header<'a>, [T; N]), String> {
    let kind_label = String::from_utf8_lossy(kind);
    let roots = chunks(bytes, 0..bytes.len())?;
    let [root] = roots.as_slice() else {
        return Err(format!("expected one FORM/{kind_label}"));
    };
    if root.id != *b"FORM" || !container(bytes, root, kind) {
        return Err(format!("expected FORM/{kind_label}"));
    }
    let children = chunks(bytes, root.data.start + 4..root.data.end)?;
    let [head, list] = children.as_slice() else {
        return Err(format!("{kind_label} must contain HEAD and a record list"));
    };
    let list_label = String::from_utf8_lossy(list_kind);
    if head.id != *b"HEAD" || list.id != *b"LIST" || !container(bytes, list, list_kind) {
        return Err(format!(
            "{kind_label} must contain HEAD followed by LIST/{list_label}"
        ));
    }
    let mut header = Header::new(&bytes[head.data.clone()])?;
    if !header.payload.len().is_multiple_of(2) {
        header.padding = bytes[head.data.end];
    }

    let records = chunks(bytes, list.data.start + 4..list.data.end)?;
    let count = records.len();
    if count != N {
        return Err(format!(
            "{kind_label} requires {N} records in LIST/{list_label}, found {count}"
        ));
    }
    let records = records
        .into_iter()
        .enumerate()
        .map(|(index, record)| {
            let end = record.data.end + (record.data.len() & 1);
            read_record(&bytes[record.data.start - 8..end])
                .map_err(|error| format!("{kind_label} {list_label} record {}: {error}", index + 1))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let Ok(records) = records.try_into() else {
        unreachable!("validated record count");
    };
    Ok((header, records))
}

fn write_form(
    kind: &[u8; 4],
    list_kind: &[u8; 4],
    header: Header<'_>,
    records: impl IntoIterator<Item = impl AsRef<[u8]>>,
) -> Result<Vec<u8>, String> {
    let mut list = list_kind.to_vec();
    for record in records {
        list.extend_from_slice(record.as_ref());
    }
    let mut form = kind.to_vec();
    append_chunk(&mut form, b"HEAD", header.payload, header.padding)?;
    append_chunk(&mut form, b"LIST", &list, 0)?;
    let mut bytes = Vec::new();
    append_chunk(&mut bytes, b"FORM", &form, 0)?;
    Ok(bytes)
}

fn append_chunk(
    bytes: &mut Vec<u8>,
    id: &[u8; 4],
    payload: &[u8],
    padding: u8,
) -> Result<(), String> {
    let size =
        u32::try_from(payload.len()).map_err(|_| "Workbench HD file exceeds IFF size capacity")?;
    bytes.extend_from_slice(id);
    bytes.extend_from_slice(&size.to_be_bytes());
    bytes.extend_from_slice(payload);
    if !size.is_multiple_of(2) {
        bytes.push(padding);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
