//! Read-only metadata view for heterogeneous Guitar XT collections.
use super::*;

/// A view that deliberately exposes no document bytes, tone objects or mutations.
#[derive(Clone, Debug)]
pub struct MixedPodCollection {
    banks: Vec<MixedPodBank>,
}

#[derive(Clone, Debug)]
pub struct MixedPodBank {
    pub name: String,
    pub entries: Vec<MixedPodEntry>,
}

#[derive(Clone, Debug)]
pub struct MixedPodEntry {
    pub name: String,
    pub target: u32,
    pub target_name: &'static str,
    pub form: &'static str,
}

impl MixedPodCollection {
    /// Parse only collections mixing PODxt Live with PODxt or PODxt Pro.
    pub fn parse(bytes: &[u8]) -> Result<Self, ToneError> {
        if bytes.len() as u64 > BUNDLE_BYTES_CEILING
            || bytes.len() < 12
            || &bytes[..4] != b"FORM"
            || &bytes[8..12] != b"L6CO"
            || preset::word(bytes, 4) as usize != bytes.len() - 8
        {
            return Err(ToneError::format("expected a bounded FORM/L6CO collection"));
        }
        let outer = preset::chunks(bytes, 12..bytes.len()).map_err(ToneError::format)?;
        let mut banks = Vec::new();
        let mut live = false;
        let mut other = false;
        for bank in outer.iter().filter(|chunk| {
            chunk.data.len() >= 4
                && (preset::container(bytes, chunk, b"BANK")
                    || preset::container(bytes, chunk, b"FLDR"))
        }) {
            let children = preset::chunks(bytes, bank.data.start + 4..bank.data.end)
                .map_err(ToneError::format)?;
            let info = preset::unique(&children, b"BINF").map_err(ToneError::format)?;
            if info.data.len() < 68 {
                return Err(ToneError::format("truncated bank information"));
            }
            let words: Vec<u16> = bytes[info.data.start + 4..info.data.start + 68]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|unit| u16::from_be_bytes(*unit))
                .take_while(|&word| word != 0)
                .collect();
            let name = String::from_utf16(&words)
                .map_err(|_| ToneError::format("invalid UTF-16 bank name"))?
                .trim_end()
                .to_owned();
            let mut entries = Vec::new();
            for child in &children {
                if child.id == *b"LIST"
                    && child.data.len() >= 4
                    && matches!(
                        &bytes[child.data.start..child.data.start + 4],
                        b"L6PA" | b"L6FS" | b"L6AS"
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
                let form = match &bytes[child.data.start..child.data.start + 4] {
                    b"L6PA" => "L6PA",
                    b"L6FS" => "L6FS",
                    b"L6AS" => "L6AS",
                    _ => continue,
                };
                let tone = PodTone::parse(bytes[child.data.start - 8..child.data.end].to_vec())?;
                let (is_live, target_name) = match tone.device_id() {
                    0x0003_000a => (true, "PODxt Live"),
                    0x0003_0002 => (false, "PODxt"),
                    0x0003_0005 => (false, "PODxt Pro"),
                    _ => return Err(ToneError::format("unsupported collection target")),
                };
                live |= is_live;
                other |= !is_live;
                entries.push(MixedPodEntry {
                    name: tone.name().to_owned(),
                    target: tone.device_id(),
                    target_name,
                    form,
                });
            }
            banks.push(MixedPodBank { name, entries });
        }
        if !live || !other {
            return Err(ToneError::format(
                "collection is not mixed PODxt Live and PODxt/PODxt Pro",
            ));
        }
        Ok(Self { banks })
    }

    pub fn banks(&self) -> &[MixedPodBank] {
        &self.banks
    }
}
