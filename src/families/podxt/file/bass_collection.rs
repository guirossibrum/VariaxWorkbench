//! Read-only access to Bass PODxt Live collection members.
use super::*;

#[derive(Clone, Debug)]
pub struct BassPodCollection {
    banks: Vec<BassPodBank>,
}

#[derive(Clone, Debug)]
pub struct BassPodBank {
    pub name: String,
    pub entries: Vec<BassPodEntry>,
}

#[derive(Clone, Debug)]
pub struct BassPodEntry {
    pub name: String,
    bytes: Option<Vec<u8>>,
}

impl BassPodCollection {
    pub fn parse(bytes: &[u8]) -> Result<Self, ToneError> {
        if bytes.len() as u64 > BUNDLE_BYTES_CEILING
            || bytes.len() < 12
            || &bytes[..4] != b"FORM"
            || !matches!(&bytes[8..12], b"L6CO" | b"L6BA")
            || preset::word(bytes, 4) as usize != bytes.len() - 8
        {
            return Err(ToneError::format("expected a bounded POD collection"));
        }
        let outer = preset::chunks(bytes, 12..bytes.len()).map_err(ToneError::format)?;
        let mut banks = Vec::new();
        let mut found = false;
        for bank in outer.iter().filter(|c| {
            c.data.len() >= 4
                && (preset::container(bytes, c, b"BANK") || preset::container(bytes, c, b"FLDR"))
        }) {
            let children = preset::chunks(bytes, bank.data.start + 4..bank.data.end)
                .map_err(ToneError::format)?;
            let info = preset::unique(&children, b"BINF").map_err(ToneError::format)?;
            if info.data.len() < 68 {
                return Err(ToneError::format("truncated bank information"));
            }
            let words: Vec<_> = bytes[info.data.start + 4..info.data.start + 68]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| u16::from_be_bytes(*v))
                .take_while(|v| *v != 0)
                .collect();
            let name = String::from_utf16(&words)
                .map_err(|_| ToneError::format("invalid bank name"))?
                .trim_end()
                .to_owned();
            let mut entries = Vec::new();
            for child in &children {
                if child.id == *b"LIST"
                    && child.data.len() >= 4
                    && matches!(
                        &bytes[child.data.start..child.data.start + 4],
                        b"L6PA" | b"L6AS" | b"L6FS"
                    )
                {
                    return Err(ToneError::format("tone must use FORM framing"));
                }
                if child.id != *b"FORM" {
                    continue;
                }
                if child.data.len() < 4 {
                    return Err(ToneError::format("truncated FORM type"));
                }
                if !matches!(
                    &bytes[child.data.start..child.data.start + 4],
                    b"L6PA" | b"L6AS" | b"L6FS"
                ) {
                    continue;
                }
                let raw = bytes[child.data.start - 8..child.data.end].to_vec();
                let bass = PodTone::needs_bass_live_translation(&raw);
                let tone = if bass {
                    PodTone::parse_bass_for_listing(raw.clone())?
                } else {
                    PodTone::parse(raw.clone())?
                };
                entries.push(BassPodEntry {
                    name: tone.name().to_owned(),
                    bytes: bass.then_some(raw),
                });
                found |= bass;
            }
            banks.push(BassPodBank { name, entries });
        }
        if !found {
            return Err(ToneError::format("collection has no Bass PODxt Live tones"));
        }
        Ok(Self { banks })
    }
    pub fn banks(&self) -> &[BassPodBank] {
        &self.banks
    }
    pub fn member(&self, bank: usize, tone: usize) -> Option<&[u8]> {
        self.banks.get(bank)?.entries.get(tone)?.bytes.as_deref()
    }
}
