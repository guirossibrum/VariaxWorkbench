//! Source-qualified WBAT user tuning names and offline collection state.

use super::{OwnedTuning, Wb2Tuning};
use crate::shared::iff::{chunks, container, word};

/// Decode the C string in a THDR safely, retaining arbitrary bytes before NUL.
/// The original ignores the first word; a missing in-bounds terminator is
/// rejected instead of reading beyond the allocation.
pub fn decode_name(payload: &[u8]) -> Result<Vec<u8>, &'static str> {
    let bytes = payload.get(4..).ok_or("THDR is shorter than its prefix")?;
    let end = bytes
        .iter()
        .position(|b| *b == 0)
        .ok_or("THDR name lacks a terminator")?;
    Ok(bytes[..end].to_vec())
}

/// Encode a C-string name with the original zero word and four-byte padding.
pub fn encode_name(name: &[u8]) -> Result<Vec<u8>, &'static str> {
    if name.contains(&0) {
        return Err("tuning name contains NUL");
    }
    let len = name.len().checked_add(8).ok_or("tuning name is too long")? & !3;
    let mut payload = vec![0; len];
    payload[4..4 + name.len()].copy_from_slice(name);
    Ok(payload)
}

/// User array loaded at startup. A partial read retains preceding valid rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserTuningCollection {
    pub tunings: Vec<OwnedTuning>,
    pub incomplete: bool,
    pub modified: bool,
}

impl UserTuningCollection {
    pub fn save_new(&self, destination: &std::path::Path) -> Result<(), String> {
        crate::shared::document::save_new(destination, &self.to_bytes()?)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let roots = chunks(bytes, 0..bytes.len())?;
        let [root] = roots.as_slice() else {
            return Err("expected one FORM/WBAT".into());
        };
        if root.id != *b"FORM" || !container(bytes, root, b"WBAT") {
            return Err("expected FORM/WBAT".into());
        }
        let mut cursor = root.data.start + 4;
        let end = root.data.end;
        let (header, next) = one_chunk(bytes, cursor, end)?;
        if header.id != *b"TINF" || header.data.len() != 12 || word(bytes, header.data.start) < 2 {
            return Err("unsupported or missing WBAT TINF".into());
        }
        cursor = next;
        let mut collection = Self::default();
        while cursor < end {
            let parsed: Result<(OwnedTuning, usize), String> = (|| {
                let (record, next) = one_chunk(bytes, cursor, end)?;
                if record.id != *b"LIST" || !container(bytes, &record, b"TUNE") {
                    return Err("unexpected collection child".into());
                }
                let children = chunks(bytes, record.data.start + 4..record.data.end)?;
                let Some((header, strings)) = children.split_first() else {
                    return Err("missing THDR".into());
                };
                if header.id != *b"THDR" {
                    return Err("missing THDR".into());
                }
                let name = decode_name(&bytes[header.data.clone()]).map_err(str::to_owned)?;
                let mut offset_bits = [0; 6];
                for string in strings {
                    if string.id != *b"STRG" {
                        continue;
                    }
                    if string.data.len() != 8 {
                        return Err("invalid STRG size".into());
                    }
                    let slot = usize::from(bytes[string.data.start]);
                    if let Some(value) = offset_bits.get_mut(slot) {
                        *value = word(bytes, string.data.start + 4);
                    }
                }
                Ok((OwnedTuning { name, offset_bits }, next))
            })();
            match parsed {
                Ok((tuning, next)) => {
                    collection.tunings.push(tuning);
                    cursor = next;
                }
                Err(_) => {
                    collection.incomplete = true;
                    break;
                }
            }
        }
        Ok(collection)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        if self.incomplete {
            return Err("refuse to publish an incompletely loaded collection".into());
        }
        let mut bytes =
            b"FORM\0\0\0\0WBATTINF\0\0\0\x0c\0\0\0\x02\xff\xff\xff\xff\0\0\0\0".to_vec();
        for tuning in &self.tunings {
            let name = encode_name(&tuning.name).map_err(str::to_owned)?;
            bytes.extend(
                Wb2Tuning {
                    name_payload: &name,
                    offset_bits: tuning.offset_bits,
                }
                .to_bytes()?,
            );
        }
        let size = u32::try_from(bytes.len() - 8).map_err(|_| "WBAT exceeds IFF size capacity")?;
        bytes[4..8].copy_from_slice(&size.to_be_bytes());
        Ok(bytes)
    }
}

fn one_chunk(
    bytes: &[u8],
    offset: usize,
    end: usize,
) -> Result<(crate::shared::iff::Chunk, usize), String> {
    let header = bytes
        .get(offset..offset + 8)
        .filter(|_| offset + 8 <= end)
        .ok_or("truncated chunk header")?;
    let size = u32::from_be_bytes(header[4..8].try_into().unwrap()) as usize;
    let stop = (offset + 8)
        .checked_add(size)
        .and_then(|x| x.checked_add(size & 1))
        .filter(|x| *x <= end)
        .ok_or("chunk exceeds collection")?;
    let chunk = chunks(bytes, offset..stop)?
        .into_iter()
        .next()
        .ok_or("missing chunk")?;
    Ok((chunk, stop))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_match_static_writer_and_reader_examples() {
        for (name, encoded) in [
            (&b""[..], &b"\0\0\0\0\0\0\0\0"[..]),
            (b"A", b"\0\0\0\0A\0\0\0"),
            (b"Ab", b"\0\0\0\0Ab\0\0"),
            (b"Abc", b"\0\0\0\0Abc\0"),
            (b"Abcd", b"\0\0\0\0Abcd\0\0\0\0"),
            ("é".as_bytes(), b"\0\0\0\0\xc3\xa9\0\0"),
        ] {
            assert_eq!(encode_name(name).unwrap(), encoded);
            assert_eq!(decode_name(encoded).unwrap(), name);
        }
        assert_eq!(decode_name(b"\x11\x22\x33\x44A\0B\0").unwrap(), b"A");
        assert!(decode_name(b"\0\0\0\0A").is_err());
        assert!(encode_name(b"A\0B").is_err());
    }
    #[test]
    fn partial_collection_retains_prior_record_but_cannot_be_written() {
        let item = OwnedTuning {
            name: b"first".to_vec(),
            offset_bits: [0; 6],
        };
        let collection = UserTuningCollection {
            tunings: vec![item.clone(), item.clone()],
            ..Default::default()
        };
        let mut bytes = collection.to_bytes().unwrap();
        let second = bytes.windows(4).rposition(|part| part == b"THDR").unwrap();
        bytes[second + 12..second + 20].fill(b'X');
        let parsed = UserTuningCollection::parse(&bytes).unwrap();
        assert_eq!(parsed.tunings, [item]);
        assert!(parsed.incomplete);
        assert!(parsed.to_bytes().is_err());
    }
    #[test]
    fn collection_resets_target_words_and_preserves_non_utf8_and_duplicates() {
        let c = UserTuningCollection {
            tunings: vec![
                OwnedTuning {
                    name: vec![0xff],
                    offset_bits: [0x80000000; 6]
                };
                2
            ],
            incomplete: false,
            modified: false,
        };
        let mut bytes = c.to_bytes().unwrap();
        bytes[24..32].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let read = UserTuningCollection::parse(&bytes).unwrap();
        assert_eq!(read, c);
        assert_eq!(
            &read.to_bytes().unwrap()[24..32],
            &[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]
        );
    }
}
