//! Offline reader for Workbench HD 2.15 FORM/WB2P records.

use crate::shared::iff::{chunks, container, word};

/// The three big-endian words in PINF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresetInfo {
    pub version: u32,
    /// The two remaining words are preserved without assigning a device identity.
    pub opaque_words: [u32; 2],
}

/// One PARM in its enclosing parameter group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresetParameter {
    pub group: [u8; 4],
    pub index: u32,
    pub type_tag: u32,
    pub value_bits: u32,
}

/// Stored fields from one preset. Parameter records retain their file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wb2Preset<'a> {
    pub info: PresetInfo,
    pub parameters: Vec<PresetParameter>,
    /// The INAM bytes before the first NUL, when present. The caller can choose
    /// how to display them without losing names in an unconfirmed encoding.
    pub name: Option<&'a [u8]>,
}

impl<'a> Wb2Preset<'a> {
    /// Read one complete FORM/WB2P span, including its IFF header.
    ///
    /// Workbench HD 2.15's WB2Preset::FromStream checks PINF first, then
    /// LIST/PRST. ReadParamGroup uses 12-byte records in eight known groups.
    /// This file reader leaves parameter interpretation to callers, including
    /// the editor's index and type checks against model definitions.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        Self::parse_with_parameter_offsets(bytes, |_, _| {})
    }

    pub(super) fn parse_with_parameter_offsets(
        bytes: &'a [u8],
        mut visit: impl FnMut(&PresetParameter, usize),
    ) -> Result<Self, String> {
        let roots = chunks(bytes, 0..bytes.len())?;
        let [root] = roots.as_slice() else {
            return Err("expected one FORM/WB2P preset".into());
        };
        if root.id != *b"FORM" || !container(bytes, root, b"WB2P") {
            return Err("expected FORM/WB2P".into());
        }

        let children = chunks(bytes, root.data.start + 4..root.data.end)?;
        let Some((pinf, rest)) = children.split_first() else {
            return Err("missing WB2P PINF".into());
        };
        if pinf.id != *b"PINF" || pinf.data.len() != 12 {
            return Err("WB2P must start with a 12-byte PINF".into());
        }
        let info = PresetInfo {
            version: word(bytes, pinf.data.start),
            opaque_words: [
                word(bytes, pinf.data.start + 4),
                word(bytes, pinf.data.start + 8),
            ],
        };
        if info.version <= 2 {
            return Err(format!("unsupported WB2P version {}", info.version));
        }

        let Some((prst, rest)) = rest.split_first() else {
            return Err("missing WB2P LIST/PRST".into());
        };
        if prst.id != *b"LIST" || !container(bytes, prst, b"PRST") {
            return Err("expected WB2P LIST/PRST after PINF".into());
        }
        let mut parameters = Vec::new();
        for group in chunks(bytes, prst.data.start + 4..prst.data.end)? {
            if group.id != *b"LIST" {
                continue;
            }
            let group_id: [u8; 4] = bytes[group.data.start..group.data.start + 4]
                .try_into()
                .expect("IFF container type");
            if !matches!(
                &group_id,
                b"PUP1" | b"PUP2" | b"PUP3" | b"BODY" | b"STRG" | b"ALTT" | b"PIFX" | b"SYST"
            ) {
                continue;
            }
            for param in chunks(bytes, group.data.start + 4..group.data.end)? {
                if param.id != *b"PARM" {
                    continue;
                }
                if param.data.len() != 12 {
                    return Err("WB2P PARM must contain 12 bytes".into());
                }
                let value_offset = param.data.start + 8;
                let parameter = PresetParameter {
                    group: group_id,
                    index: word(bytes, param.data.start),
                    type_tag: word(bytes, param.data.start + 4),
                    value_bits: word(bytes, value_offset),
                };
                visit(&parameter, value_offset);
                parameters.push(parameter);
            }
        }

        let mut name = None;
        if let Some(meta) = rest
            .first()
            .filter(|meta| meta.id == *b"LIST" && container(bytes, meta, b"META"))
        {
            for entry in chunks(bytes, meta.data.start + 4..meta.data.end)? {
                if entry.id == *b"INAM" {
                    let payload = &bytes[entry.data];
                    let end = payload
                        .iter()
                        .position(|&byte| byte == 0)
                        .ok_or("WB2P INAM is missing its NUL terminator")?;
                    name = Some(&payload[..end]);
                }
            }
        }

        Ok(Self {
            info,
            parameters,
            name,
        })
    }
}

#[cfg(test)]
mod tests;
