//! Offline model substitution for a Bass PODxt Live patch. Derived from the
//! Line 6 Edit 3.06 Sharc tone translator; input files remain unchanged.
use super::*;

struct Model {
    slot: u32,
    id: u32,
    bytes: Vec<u8>,
}

impl Model {
    fn minf(&self) -> Result<Range<usize>, ToneError> {
        let chunks =
            preset::chunks(&self.bytes, 12..self.bytes.len()).map_err(ToneError::format)?;
        Ok(preset::unique(&chunks, b"MINF")
            .map_err(ToneError::format)?
            .data
            .clone())
    }

    fn set_slot(&mut self, slot: u32) -> Result<(), ToneError> {
        let start = self.minf()?.start;
        self.bytes[start + 4..start + 8].copy_from_slice(&slot.to_be_bytes());
        self.slot = slot;
        Ok(())
    }

    fn set_id(&mut self, id: u32) -> Result<(), ToneError> {
        let start = self.minf()?.start;
        self.bytes[start..start + 4].copy_from_slice(&id.to_be_bytes());
        self.id = id;
        Ok(())
    }

    fn parameter(&self, id: u32) -> Result<Option<usize>, ToneError> {
        let fields =
            preset::chunks(&self.bytes, 12..self.bytes.len()).map_err(ToneError::format)?;
        Ok(fields
            .iter()
            .rev()
            .find(|c| {
                c.id == *b"PARM"
                    && c.data.len() == 12
                    && preset::word(&self.bytes, c.data.start) & 0x00ff_ffff == id
            })
            .map(|c| c.data.start))
    }

    #[cfg(test)]
    fn move_parameter(&mut self, from: u32, to: u32) -> Result<(), ToneError> {
        let Some(mut source) = self.parameter(from)? else {
            return Ok(());
        };
        if let Some(dest) = self.parameter(to)? {
            iff_edit::splice_iff(&mut self.bytes, dest - 8..dest + 12, Vec::new(), &[4])?;
            if dest < source {
                source -= 20;
            }
        }
        let first = preset::word(&self.bytes, source);
        self.bytes[source..source + 4].copy_from_slice(&((first & 0xff00_0000) | to).to_be_bytes());
        Ok(())
    }

    #[cfg(test)]
    fn existing_float(&mut self, id: u32, value: f32) -> Result<(), ToneError> {
        if let Some(pos) = self.parameter(id)? {
            self.bytes[pos + 4..pos + 8].copy_from_slice(&1u32.to_be_bytes());
            let bits = if value.is_nan() {
                f32::NAN.to_bits()
            } else {
                value.to_bits()
            };
            self.bytes[pos + 8..pos + 12].copy_from_slice(&bits.to_be_bytes());
        }
        Ok(())
    }

    fn get_float(&self, id: u32) -> Result<f32, ToneError> {
        Ok(self.parameter(id)?.map_or(0.0, |start| {
            f32::from_bits(preset::word(&self.bytes, start + 8))
        }))
    }

    fn set_float(&mut self, id: u32, value: f32) -> Result<(), ToneError> {
        let bits = if value.is_nan() {
            f32::NAN.to_bits()
        } else {
            value.to_bits()
        };
        if let Some(start) = self.parameter(id)? {
            self.bytes[start + 4..start + 8].copy_from_slice(&1u32.to_be_bytes());
            self.bytes[start + 8..start + 12].copy_from_slice(&bits.to_be_bytes());
        } else {
            let mut data = Vec::new();
            data.extend_from_slice(&(0x3f00_0000 | id).to_be_bytes());
            data.extend_from_slice(&1u32.to_be_bytes());
            data.extend_from_slice(&bits.to_be_bytes());
            let chunk = iff_edit::iff_chunk(b"PARM", &data);
            let end = self.bytes.len();
            iff_edit::splice_iff(&mut self.bytes, end..end, chunk, &[4])?;
        }
        Ok(())
    }
}

fn fresh(slot: u32, id: u32, eq: bool) -> Model {
    let mut minf = Vec::new();
    minf.extend_from_slice(&id.to_be_bytes());
    minf.extend_from_slice(&slot.to_be_bytes());
    minf.extend_from_slice(&[0, 0, 0, 0]);
    let mut body = b"MODL".to_vec();
    body.extend(iff_edit::iff_chunk(b"MINF", &minf));
    let mut m = Model {
        slot,
        id,
        bytes: iff_edit::iff_chunk(b"LIST", &body),
    };
    let ids: &[u32] = if eq {
        &[0, 2, 4, 6, 1, 3, 5, 7]
    } else {
        &[0, 1, 2, 3, 4, 5]
    };
    if !eq {
        m.set_float(0x10001, 0.5).unwrap();
        m.set_float(0x10002, 0.5).unwrap();
        let mut data = Vec::new();
        data.extend_from_slice(&0x3f20_0000u32.to_be_bytes());
        data.extend_from_slice(&0u32.to_be_bytes());
        data.extend_from_slice(&6u32.to_be_bytes());
        let end = m.bytes.len();
        iff_edit::splice_iff(
            &mut m.bytes,
            end..end,
            iff_edit::iff_chunk(b"PARM", &data),
            &[4],
        )
        .unwrap();
    }
    for id in ids {
        m.set_float(0x100000 + id, 0.5).unwrap();
    }
    m
}

// L6Version.ParseVersionString packs the major, decimal minor digits,
// revision and suffix into a signed Java int. Missing tags mean zero.
#[cfg(test)]
fn creator_version(text: Option<&str>) -> u32 {
    let Some(text) = text else { return 0 };
    let mut fields = [0u32; 3];
    let mut lengths = [0usize; 3];
    let mut index = 0usize;
    let mut suffix = 0u32;
    for ch in text.chars() {
        if let Some(digit) = ch.to_digit(10).filter(|_| ch.is_ascii_digit()) {
            if index < 3 {
                fields[index] = fields[index].saturating_mul(10).saturating_add(digit);
                lengths[index] += 1;
            }
        } else if ch == '.' {
            index += 1;
        } else {
            suffix = ch as u32;
            break;
        }
    }
    let major = fields[0].min(255);
    let minor = fields[1].min(99);
    let revision = fields[2].min(255);
    let mut result = major << 24;
    if lengths[1] <= 1 {
        result |= (minor % 10) << 20;
    } else {
        result |= (minor / 10) << 20 | (minor % 10) << 16;
    }
    if lengths[2] <= 1 && lengths[1] <= 1 {
        result |= revision << 16;
    } else {
        result |= revision << 8;
    }
    result | suffix
}

// Phase A: direct rules in L6TonePatcher.TranslatePatch. Target-map
// normalization remains pending (#606); this stage does not claim full repair.
#[cfg(test)]
fn legacy_repairs(
    tone: PodTone,
    creator: Option<&str>,
    version: u32,
) -> Result<PodTone, ToneError> {
    let known_edit = creator == Some("Line 6 Edit");
    let unknown = !matches!(
        creator,
        Some("Line 6 Edit" | "Line 6 Monkey" | "GuitarPort" | "Variax Workbench")
    );
    let mut models: Vec<Model> = tone
        .models
        .iter()
        .zip(&tone.model_chunk_ranges)
        .map(|(m, r)| Model {
            slot: m.slot,
            id: m.model_id,
            bytes: tone.bytes[r.clone()].to_vec(),
        })
        .collect();
    if known_edit && (version as i32) < 0x0210_0200 {
        if let Some(m) = models.iter_mut().find(|m| m.slot == 0x10000) {
            for id in [
                0x20000a, 0x20000c, 0x20000d, 0x20000f, 0x200010, 0x200011, 0x200013, 0x200015,
            ] {
                if let Some(p) = m.parameter(id)? {
                    if preset::word(&m.bytes, p + 4) == 1 {
                        let v = f32::from_bits(preset::word(&m.bytes, p + 8)) * 127.0;
                        let n = (f64::from(v) + 0.5).floor() as i32;
                        m.bytes[p + 4..p + 8].copy_from_slice(&0u32.to_be_bytes());
                        m.bytes[p + 8..p + 12].copy_from_slice(&n.to_be_bytes());
                    }
                }
            }
        }
    }
    if known_edit || unknown {
        if tone.device_id == 0x0003_000b && (version as i32) < 0x0210_0000 {
            if let Some(m) = models.iter_mut().find(|m| m.slot == 0x10000) {
                m.move_parameter(0x200008, 0x200019)?;
                m.move_parameter(0x200009, 0x20001a)?;
            }
        }
        if (version as i32) < 0x0212_0c00 {
            let slot = if models.iter().any(|m| m.slot == 0x50005) {
                0x50005
            } else {
                0x20006
            };
            if let Some(m) = models.iter_mut().find(|m| m.slot == slot) {
                let a = m.get_float(0x100000)?;
                let b = m.get_float(0x100001)?;
                m.existing_float(0x100000, b)?;
                m.existing_float(0x100001, a)?;
            }
        }
        if (version as i32) < 0x0209_0900 {
            if let Some(m) = models.iter_mut().find(|m| m.slot == 0x20000) {
                m.move_parameter(1, 3)?;
                if let Some(p) = m.parameter(0)? {
                    let f = f32::from_bits(preset::word(&m.bytes, p + 8));
                    if f >= 0.0 {
                        m.existing_float(0, ((1.0 - f) * -96.0).clamp(-96.0, 0.0))?;
                    }
                }
            }
        }
    }
    let mut children = Vec::new();
    let mut start = tone.patch_children.start;
    for (range, model) in tone.model_chunk_ranges.iter().zip(models) {
        children.extend_from_slice(&tone.bytes[start..range.start]);
        children.extend(model.bytes);
        start = range.end;
    }
    children.extend_from_slice(&tone.bytes[start..tone.patch_children.end]);
    let mut bytes = tone.bytes;
    iff_edit::splice_iff(
        &mut bytes,
        tone.patch_children.clone(),
        children,
        &[4, tone.patch_children.start - 8],
    )?;
    let repaired = PodTone::parse_file(bytes, true)?;
    Ok(
        if (known_edit || unknown) && (version as i32) < 0x0209_1200 {
            normalization_pending(repaired)
        } else {
            repaired
        },
    )
}

// The target-device parameter-map get/set pass remains phase B work (#606).
#[cfg(test)]
fn normalization_pending(tone: PodTone) -> PodTone {
    tone
}

#[cfg(test)]
fn test_legacy_pipeline(tone: PodTone) -> Result<PodTone, ToneError> {
    if tone.device_id == GUITARPORT_TONE_ID {
        return Ok(tone);
    }
    let (creator, version) = tone.creator_metadata()?;
    legacy_repairs(
        tone,
        creator.as_deref(),
        creator_version(version.as_deref()),
    )
}

// Version-dependent repairs are verified only in tests until normalization lands (#606).
pub(super) fn translate(tone: PodTone) -> Result<PodTone, ToneError> {
    let mut models: Vec<Model> = tone
        .models
        .iter()
        .zip(&tone.model_chunk_ranges)
        .map(|(model, range)| Model {
            slot: model.slot,
            id: model.model_id,
            bytes: tone.bytes[range.clone()].to_vec(),
        })
        .collect();
    if let Some(m) = models
        .iter_mut()
        .find(|m| m.slot == 0x30000 && m.id == 0x30000)
    {
        m.set_id(0x20000)?;
    }
    if let Some(m) = models
        .iter_mut()
        .find(|m| m.slot == 0x30001 && m.id == 0x1030000)
    {
        m.set_id(0x1020000)?;
    }
    if let Some(m) = models
        .iter_mut()
        .find(|m| m.slot == 0x20003 && m.id == 0x20a000a)
    {
        let a = m.get_float(0x100002)?;
        let b = m.get_float(0x100003)?;
        m.set_float(0x100001, a)?;
        m.set_float(0x100002, b)?;
    }
    let mod_slot = [0x20004, 0x50003]
        .into_iter()
        .find(|slot| models.iter().any(|m| m.slot == *slot));
    if let Some(m) = models
        .iter_mut()
        .find(|m| Some(m.slot) == mod_slot && m.id == 33751062)
    {
        m.set_id(33751044)?;
        m.set_float(0x100002, 0.5)?;
        m.set_float(0x100003, 0.5)?;
    }
    let delay_slot = [0x20005, 0x50004]
        .into_iter()
        .find(|slot| models.iter().any(|m| m.slot == *slot));
    if let Some(slot) = delay_slot {
        let index = models.iter().position(|m| m.slot == slot).unwrap();
        let reverb = models[index].id & 0x00ff_0000 == 0x40000;
        let dest = if reverb {
            if slot == 0x50004 { 0x50005 } else { 0x20006 }
        } else {
            slot
        };
        if dest != slot {
            if let Some(other) = models.iter().position(|m| m.slot == dest) {
                models[other].set_slot(slot)?;
            }
            models[index].set_slot(dest)?;
        }
        if reverb {
            let a = models[index].get_float(0x100002)?;
            let b = models[index].get_float(0x100003)?;
            models[index].set_float(0x100000, a)?;
            models[index].set_float(0x100002, b)?;
        }
        let (new_slot, new_id) = if reverb {
            (0x50004, 0x2020002)
        } else {
            (0x50005, 33816581)
        };
        models.retain(|m| m.slot != new_slot);
        models.push(fresh(new_slot, new_id, false));
    }
    models.retain(|m| ![0x50006, 0x20007, 0x30004].contains(&m.slot));
    models.push(fresh(0x30004, 0x20c0002, true));
    if let Some(m) = models.iter_mut().find(|m| m.slot == 0x50000) {
        let v = m.get_float(0x100000)?;
        m.set_float(0x100000, 1.0 - v)?;
    }
    let mut children = Vec::new();
    let mut start = tone.patch_children.start;
    let mut replacement = models.into_iter();
    for range in &tone.model_chunk_ranges {
        children.extend_from_slice(&tone.bytes[start..range.start]);
        if let Some(model) = replacement.next() {
            children.extend(model.bytes);
        }
        start = range.end;
    }
    for model in replacement {
        children.extend(model.bytes);
    }
    children.extend_from_slice(&tone.bytes[start..tone.patch_children.end]);
    let mut bytes = tone.bytes;
    bytes[tone.name_offset - 4..tone.name_offset]
        .copy_from_slice(&PODXT_LIVE_TONE_ID.to_be_bytes());
    iff_edit::splice_iff(
        &mut bytes,
        tone.patch_children.clone(),
        children,
        &[4, tone.patch_children.start - 8],
    )?;
    PodTone::parse(bytes)
}

#[cfg(test)]
mod legacy_tests {
    use super::*;
    use crate::families::podxt::file::tests::{BuiltModel, custom_tone};

    fn record(id: u32, ty: u32, bits: u32) -> Vec<u8> {
        [0x3f00_0000 | id, ty, bits]
            .into_iter()
            .flat_map(u32::to_be_bytes)
            .collect()
    }
    fn value(tone: &PodTone, slot: u32, id: u32) -> Option<(u32, u32)> {
        let model = tone.models.iter().find(|m| m.slot == slot)?;
        model.parameters.iter().rev().find_map(|p| match p {
            ModelParameter::Recorded {
                id: found, value, ..
            } if *found == id => Some(match value {
                ParameterValue::Int { bits } => (0, *bits),
                ParameterValue::Float { bits } => (1, *bits),
                ParameterValue::Other { type_word, bits } => (*type_word, *bits),
            }),
            _ => None,
        })
    }
    #[test]
    fn explicit_repair_order_and_version_boundaries() {
        let a = record(0x20000a, 1, 0.5f32.to_bits());
        let b = record(0x200008, 0, 42);
        let c = record(0x200019, 0, 99);
        let gate = record(0, 1, 0.25f32.to_bits());
        let old_gate = record(1, 0, 12);
        let reverb0 = record(0x100000, 1, 0.25f32.to_bits());
        let reverb1 = record(0x100001, 1, 0.75f32.to_bits());
        let models = [
            BuiltModel {
                slot: 0x10000,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&a, &b, &c],
            },
            BuiltModel {
                slot: 0x20000,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&gate, &old_gate],
            },
            BuiltModel {
                slot: 0x50005,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&reverb0, &reverb1],
            },
        ];
        let mut raw = custom_tone(ContainerKind::L6pa, &models);
        let pinf = raw.windows(4).position(|x| x == b"PINF").unwrap();
        raw[pinf + 12..pinf + 16].copy_from_slice(&0x0003_000bu32.to_be_bytes());
        let source = PodTone::parse_file(raw, true).unwrap();
        let repaired = legacy_repairs(
            source.clone(),
            Some("Line 6 Edit"),
            creator_version(Some("2.09.08")),
        )
        .unwrap();
        assert_eq!(value(&repaired, 0x10000, 0x20000a), Some((0, 64)));
        assert_eq!(value(&repaired, 0x10000, 0x200008), None);
        assert_eq!(value(&repaired, 0x10000, 0x200019), Some((0, 42)));
        assert_eq!(
            value(&repaired, 0x20000, 0),
            Some((1, (-72.0f32).to_bits()))
        );
        assert_eq!(value(&repaired, 0x20000, 1), None);
        assert_eq!(value(&repaired, 0x20000, 3), Some((0, 12)));
        assert_eq!(
            value(&repaired, 0x50005, 0x100000),
            Some((1, 0.75f32.to_bits()))
        );
        assert_eq!(
            value(&repaired, 0x50005, 0x100001),
            Some((1, 0.25f32.to_bits()))
        );
        let pipeline = test_legacy_pipeline(source.clone()).unwrap();
        assert_eq!(value(&pipeline, 0x10000, 0x200019), Some((0, 42)));
        let unchanged = legacy_repairs(source.clone(), Some("Line 6 Monkey"), 0).unwrap();
        assert_eq!(unchanged.as_bytes(), source.as_bytes());
        let recent = legacy_repairs(
            source.clone(),
            Some("Line 6 Edit"),
            creator_version(Some("2.12.12")),
        )
        .unwrap();
        assert_eq!(recent.as_bytes(), source.as_bytes());
        let unknown = legacy_repairs(source, None, 0).unwrap();
        assert_eq!(
            value(&unknown, 0x10000, 0x20000a),
            Some((1, 0.5f32.to_bits()))
        );
        assert_eq!(value(&unknown, 0x10000, 0x200019), Some((0, 42)));
    }
}
