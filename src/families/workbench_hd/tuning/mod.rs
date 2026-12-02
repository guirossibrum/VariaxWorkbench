//! Offline codec for a single Workbench HD 2.15 LIST/TUNE record.

use super::preset::PresetParameter;
use crate::shared::iff::{chunks, container, word};

const STRING_COUNT: usize = 6;
const STRG_SIZE: usize = 8;

/// The THDR name payload and the six stored offsets in slot order (high E to low E).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wb2Tuning<'a> {
    /// Raw THDR payload, including any terminators in the recorded name.
    pub name_payload: &'a [u8],
    /// IEEE-754 bits in host integer order. The stored unit and range are unverified.
    pub offset_bits: [u32; STRING_COUNT],
}

impl<'a> Wb2Tuning<'a> {
    /// Read a complete LIST/TUNE span, including its IFF header.
    ///
    /// Workbench HD 2.15's WB2AltTuning::FromStream supplies type 1 when
    /// assigning slots. Follow the Windows reader for out-of-range slots.
    /// Repeated slots use the last record, with unwritten slots left at zero.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let roots = chunks(bytes, 0..bytes.len())?;
        let [root] = roots.as_slice() else {
            return Err("expected one LIST/TUNE tuning record".into());
        };
        if root.id != *b"LIST" || !container(bytes, root, b"TUNE") {
            return Err("expected LIST/TUNE".into());
        }

        let children = chunks(bytes, root.data.start + 4..root.data.end)?;
        let Some((header, strings)) = children.split_first() else {
            return Err("missing TUNE THDR".into());
        };
        if header.id != *b"THDR" {
            return Err("TUNE must start with THDR".into());
        }
        if strings.len() != STRING_COUNT {
            return Err("TUNE must contain six STRG records".into());
        }

        let mut offset_bits = [0; STRING_COUNT];
        for string in strings {
            if string.id != *b"STRG" || string.data.len() != STRG_SIZE {
                return Err("TUNE expected an eight-byte STRG record".into());
            }
            let slot = bytes[string.data.start];
            let bits = offset_bits
                .get_mut(usize::from(slot))
                .ok_or_else(|| format!("TUNE STRG slot {slot} is out of range"))?;
            *bits = word(bytes, string.data.start + 4);
        }

        Ok(Self {
            name_payload: &bytes[header.data.clone()],
            offset_bits,
        })
    }

    /// Convert a zero-based TUNE slot to a type-1 WB2P ALTT parameter.
    pub fn altt_parameter(&self, slot: usize) -> Result<PresetParameter, String> {
        let &value_bits = self
            .offset_bits
            .get(slot)
            .ok_or_else(|| format!("TUNE STRG slot {slot} is out of range"))?;
        Ok(PresetParameter {
            group: *b"ALTT",
            index: slot as u32 + 1,
            type_tag: 1,
            value_bits,
        })
    }

    /// Encode one tuning as WB2AltTuning::ToStream does, with ascending slots
    /// and zero STRG padding. The caller supplies the THDR name bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let name_len =
            u32::try_from(self.name_payload.len()).map_err(|_| "TUNE exceeds IFF size capacity")?;
        let fixed_size = 4 + 8 + STRING_COUNT * (8 + STRG_SIZE); // TUNE type and child headers.
        let list_len = name_len
            .checked_add((name_len & 1) + fixed_size as u32)
            .ok_or("TUNE exceeds IFF size capacity")?;

        let mut bytes = b"LIST".to_vec();
        bytes.extend_from_slice(&list_len.to_be_bytes());
        bytes.extend_from_slice(b"TUNE");
        bytes.extend_from_slice(b"THDR");
        bytes.extend_from_slice(&name_len.to_be_bytes());
        bytes.extend_from_slice(self.name_payload);
        if name_len & 1 != 0 {
            bytes.push(0);
        }
        for (slot, bits) in self.offset_bits.iter().enumerate() {
            bytes.extend_from_slice(b"STRG");
            bytes.extend_from_slice(&(STRG_SIZE as u32).to_be_bytes());
            bytes.extend_from_slice(&[slot as u8, 0, 0, 0]);
            bytes.extend_from_slice(&bits.to_be_bytes());
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests;
