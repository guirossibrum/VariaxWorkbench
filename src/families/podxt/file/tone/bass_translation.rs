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
fn creator_version(text: Option<&str>) -> u32 {
    let Some(text) = text else { return 0 };
    let mut fields = [0i32; 3];
    let mut lengths = [0usize; 3];
    let mut index = 0usize;
    let mut suffix = 0u32;
    for ch in text.encode_utf16() {
        if (u16::from(b'0')..=u16::from(b'9')).contains(&ch) {
            if index < 3 {
                fields[index] = fields[index]
                    .wrapping_mul(10)
                    .wrapping_add(i32::from(ch - u16::from(b'0')));
                lengths[index] += 1;
            }
        } else if ch == u16::from(b'.') {
            index += 1;
        } else {
            suffix = u32::from(ch);
            break;
        }
    }
    let major = fields[0].min(255);
    let minor = fields[1].min(99);
    let revision = fields[2].min(255);
    let mut result = (major as u32) << 24;
    if lengths[1] <= 1 {
        result |= ((minor % 10) as u32) << 20;
    } else {
        result |= ((minor / 10) as u32) << 20 | ((minor % 10) as u32) << 16;
    }
    if lengths[2] <= 1 && lengths[1] <= 1 {
        result |= (revision as u32) << 16;
    } else {
        result |= (revision as u32) << 8;
    }
    result | suffix
}

// Line 6 Edit 3.06 L6TonePatcher.TranslatePatch runs these repairs before
// the target-device parameter-map normalization.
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
    if known_edit
        && (version as i32) < 0x0210_0200
        && let Some(m) = models.iter_mut().find(|m| m.slot == 0x10000)
    {
        for id in [
            0x20000a, 0x20000c, 0x20000d, 0x20000f, 0x200010, 0x200011, 0x200013, 0x200015,
        ] {
            if let Some(p) = m.parameter(id)?
                && preset::word(&m.bytes, p + 4) == 1
            {
                let v = f32::from_bits(preset::word(&m.bytes, p + 8)) * 127.0;
                let n = (f64::from(v) + 0.5).floor() as i32;
                m.bytes[p + 4..p + 8].copy_from_slice(&0u32.to_be_bytes());
                m.bytes[p + 8..p + 12].copy_from_slice(&n.to_be_bytes());
            }
        }
    }
    if known_edit || unknown {
        if tone.device_id == 0x0003_000b
            && (version as i32) < 0x0210_0000
            && let Some(m) = models.iter_mut().find(|m| m.slot == 0x10000)
        {
            m.move_parameter(0x200008, 0x200019)?;
            m.move_parameter(0x200009, 0x20001a)?;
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
        if (version as i32) < 0x0209_0900
            && let Some(m) = models.iter_mut().find(|m| m.slot == 0x20000)
        {
            m.move_parameter(1, 3)?;
            if let Some(p) = m.parameter(0)? {
                let f = f32::from_bits(preset::word(&m.bytes, p + 8));
                if f >= 0.0 {
                    m.existing_float(0, ((1.0 - f) * -96.0).clamp(-96.0, 0.0))?;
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
    PodTone::parse_file(bytes, true)
}

// The first 18 selectors in L6SharcToneParamMap.ALL_PARAMS cover amp,
// cab, AIR, compressor, and gate for a PODxt Live target.
fn normalize_first_groups(tone: &PodTone) -> Result<Vec<Model>, ToneError> {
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
    for (slot, default_id, enabled, fixed, parameters) in [
        (
            0x30000,
            u32::MAX,
            true,
            false,
            &[
                (0x100003, true),
                (0x100000, true),
                (0x100001, true),
                (0x100002, true),
                (0x100004, true),
                (0x100005, true),
            ][..],
        ),
        (0x30001, u32::MAX, true, false, &[(0, false)][..]),
        (0x30003, 0x020b0002, false, true, &[(0x100000, true)][..]),
        (
            0x50000,
            0x020b0001,
            false,
            true,
            &[(0x100001, true), (0x100000, true), (0x100000, true)][..],
        ),
        (
            0x20000,
            0x020b0000,
            false,
            true,
            &[(0, true), (3, true)][..],
        ),
    ] {
        let index = match models.iter().position(|m| m.slot == slot) {
            Some(index) => index,
            None => {
                models.push(normalization_new_model(slot, default_id, enabled));
                models.len() - 1
            }
        };
        if fixed && models[index].id != default_id {
            models[index] = normalization_new_model(slot, default_id, enabled);
        }
        let model = &mut models[index];
        let minf = model.minf()?;
        if minf.len() < 12 {
            return Err(ToneError::format("Truncated normalization model"));
        }
        // AMP, COMP and GATE enable selectors round-trip the Java boolean.
        if matches!(slot, 0x30000 | 0x50000 | 0x20000) {
            model.bytes[minf.start + 11] = u8::from((model.bytes[minf.start + 11] as i8) > 0);
        }
        for &(id, is_float) in parameters {
            if let Some(pos) = model.parameter(id)? {
                model.bytes[pos + 4..pos + 8].copy_from_slice(&u32::from(is_float).to_be_bytes());
            } else {
                let mut data = Vec::from((0x3f00_0000 | id).to_be_bytes());
                data.extend_from_slice(&u32::from(is_float).to_be_bytes());
                data.extend_from_slice(&0u32.to_be_bytes());
                let end = model.bytes.len();
                iff_edit::splice_iff(
                    &mut model.bytes,
                    end..end,
                    iff_edit::iff_chunk(b"PARM", &data),
                    &[4],
                )?;
            }
        }
    }
    Ok(models)
}

// Continue the PODxt Live map pass after the first 18 selectors.
fn normalize_all_groups(tone: &PodTone) -> Result<Vec<Model>, ToneError> {
    let mut models = normalize_first_groups(tone)?;
    for ordinal in 18..97 {
        let Some(provisional) = super::super::parameters::normalization_spec(ordinal, None) else {
            continue;
        };
        let slot = provisional.slots[0];
        let Some((default_id, enabled, fixed)) =
            super::super::parameters::normalization_model_default(slot)
        else {
            continue;
        };
        let index = match provisional
            .slots
            .iter()
            .find_map(|slot| models.iter().position(|m| m.slot == *slot))
        {
            Some(index) => index,
            None => {
                models.push(normalization_new_model(slot, default_id, enabled));
                models.len() - 1
            }
        };
        if fixed && models[index].id != default_id {
            models[index] = normalization_new_model(slot, default_id, enabled);
        }
        let model = &mut models[index];
        let spec = super::super::parameters::normalization_spec(ordinal, Some(model.id))
            .expect("known selector");
        if spec.enabled {
            let minf = model.minf()?;
            if minf.len() < 12 {
                return Err(ToneError::format("Truncated normalization model"));
            }
            model.bytes[minf.start + 11] = u8::from((model.bytes[minf.start + 11] as i8) > 0);
        }
        if let Some(id) = spec.parameter {
            if let Some(pos) = model.parameter(id)? {
                model.bytes[pos + 4..pos + 8]
                    .copy_from_slice(&u32::from(spec.is_float).to_be_bytes());
            } else {
                let mut data = Vec::from((0x3f00_0000 | id).to_be_bytes());
                data.extend_from_slice(&u32::from(spec.is_float).to_be_bytes());
                data.extend_from_slice(&0u32.to_be_bytes());
                let end = model.bytes.len();
                iff_edit::splice_iff(
                    &mut model.bytes,
                    end..end,
                    iff_edit::iff_chunk(b"PARM", &data),
                    &[4],
                )?;
            }
        }
    }
    Ok(models)
}

fn apply_normalization(tone: PodTone) -> Result<PodTone, ToneError> {
    let models = normalize_all_groups(&tone)?;
    let mut remaining = models.into_iter();
    let mut children = Vec::new();
    let mut start = tone.patch_children.start;
    for range in &tone.model_chunk_ranges {
        children.extend_from_slice(&tone.bytes[start..range.start]);
        if let Some(model) = remaining.next() {
            children.extend(model.bytes);
        }
        start = range.end;
    }
    children.extend_from_slice(&tone.bytes[start..tone.patch_children.end]);
    for model in remaining {
        children.extend(model.bytes);
    }
    let mut bytes = tone.bytes;
    iff_edit::splice_iff(
        &mut bytes,
        tone.patch_children.clone(),
        children,
        &[4, tone.patch_children.start - 8],
    )?;
    PodTone::parse_file(bytes, true)
}

fn normalization_new_model(slot: u32, id: u32, enabled: bool) -> Model {
    let mut minf = Vec::from(id.to_be_bytes());
    minf.extend_from_slice(&slot.to_be_bytes());
    minf.extend_from_slice(&[0, 0, 0, u8::from(enabled)]);
    let mut body = b"MODL".to_vec();
    body.extend(iff_edit::iff_chunk(b"MINF", &minf));
    Model {
        slot,
        id,
        bytes: iff_edit::iff_chunk(b"LIST", &body),
    }
}

pub(super) fn legacy_pipeline(tone: PodTone) -> Result<PodTone, ToneError> {
    if tone.device_id == GUITARPORT_TONE_ID {
        return Ok(tone);
    }
    // L6Patch.Init installs editor defaults; reading an INFO/UNFO container
    // replaces those defaults, including when the container has no tags.
    let has_metadata = tone.metadata_container()?.is_some();
    let (creator, version) = tone.creator_metadata()?;
    let creator = if has_metadata {
        creator.as_deref()
    } else {
        Some("Line 6 Edit")
    };
    let version = creator_version(if has_metadata {
        version.as_deref()
    } else {
        Some("3.06.0")
    });
    let needs_map = !matches!(
        creator,
        Some("Line 6 Monkey" | "GuitarPort" | "Variax Workbench")
    ) && (version as i32) < 0x0209_1200;
    let tone = legacy_repairs(tone, creator, version)?;
    if needs_map {
        apply_normalization(tone)
    } else {
        Ok(tone)
    }
}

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
    fn initial_normalization_groups_match_synthetic_java_projection() {
        let gate = record(0, 1, 0.25f32.to_bits());
        let models = [BuiltModel {
            slot: 0x20000,
            model_id: 0,
            tail: &[0, 0, 0, 0],
            parameters: &[&gate],
        }];
        let tone = PodTone::parse(custom_tone(ContainerKind::L6pa, &models)).unwrap();
        let normalized = normalize_all_groups(&tone).unwrap();
        let project = |slot: u32, id: u32| {
            let model = normalized.iter().find(|m| m.slot == slot).unwrap();
            let p = model.parameter(id).unwrap().unwrap();
            (
                preset::word(&model.bytes, p + 4),
                preset::word(&model.bytes, p + 8),
            )
        };
        assert_eq!(
            normalized.iter().find(|m| m.slot == 0x30000).unwrap().id,
            u32::MAX
        );
        assert_eq!(project(0x30000, 0x100003), (1, 0));
        assert_eq!(project(0x30001, 0), (0, 0));
        assert_eq!(
            normalized.iter().find(|m| m.slot == 0x30003).unwrap().id,
            0x020b0002
        );
        assert_eq!(project(0x30003, 0x100000), (1, 0));
        assert_eq!(project(0x50000, 0x100000), (1, 0));
        assert_eq!(project(0x50000, 0x100001), (1, 0));
        assert_eq!(
            normalized.iter().find(|m| m.slot == 0x20000).unwrap().id,
            0x020b0000
        );
        assert_eq!(project(0x20000, 0), (1, 0));
        assert_eq!(project(0x20000, 3), (1, 0));
    }

    #[test]
    fn later_normalization_groups_match_synthetic_java_projection() {
        let system = record(0x20000a, 1, 0.5f32.to_bits());
        let rev0 = record(0x100000, 1, 0.25f32.to_bits());
        let rev1 = record(0x100001, 1, 0.75f32.to_bits());
        let models = [
            BuiltModel {
                slot: 0x10000,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&system],
            },
            BuiltModel {
                slot: 0x50005,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&rev0, &rev1],
            },
        ];
        let tone = PodTone::parse(custom_tone(ContainerKind::L6pa, &models)).unwrap();
        let normalized = normalize_all_groups(&tone).unwrap();
        let model = |slot: u32| normalized.iter().find(|m| m.slot == slot).unwrap();
        let value = |slot: u32, id: u32| {
            let m = model(slot);
            let p = m.parameter(id).unwrap().unwrap();
            (preset::word(&m.bytes, p + 4), preset::word(&m.bytes, p + 8))
        };
        assert_eq!(model(0x20003).id, u32::MAX);
        assert_eq!(value(0x20003, 0x100001), (0, 0));
        assert_eq!(value(0x20004, 0x100000), (1, 0));
        assert_eq!(value(0x20004, 0x100001), (0, 0));
        assert_eq!(value(0x20004, 0x200000), (0, 0));
        assert_eq!(value(0x20005, 0x100000), (1, 0));
        assert!(normalized.iter().all(|m| m.slot != 0x20006));
        assert_eq!(model(0x20002).id, 0x02060000);
        assert_eq!(value(0x20002, 1), (1, 0));
        assert_eq!(model(0x20001).id, 0x02070000);
        assert_eq!(value(0x20001, 3), (1, 0));
        assert_eq!(model(0x30004).id, 0x020c0002);
        assert_eq!(value(0x30004, 0x100008), (0, 0));
        assert_eq!(value(0x10000, 0x200001), (1, 0));
        assert_eq!(value(0x10000, 0x200009), (0, 0));
        assert_eq!(value(0x10000, 0x20000a), (0, 0.5f32.to_bits()));
    }

    #[test]
    fn emit_synthetic_normalization_projection() {
        let sys_a = record(0x20000a, 1, 0.5f32.to_bits());
        let sys_b = record(0x200008, 0, 42);
        let sys_c = record(0x200019, 0, 99);
        let gate = record(0, 1, 0.25f32.to_bits());
        let gate_old = record(1, 0, 12);
        let rev_a = record(0x100000, 1, 0.25f32.to_bits());
        let rev_b = record(0x100001, 1, 0.75f32.to_bits());
        let models = [
            BuiltModel {
                slot: 0x10000,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&sys_a, &sys_b, &sys_c],
            },
            BuiltModel {
                slot: 0x20000,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&gate, &gate_old],
            },
            BuiltModel {
                slot: 0x50005,
                model_id: 0,
                tail: &[0, 0, 0, 0],
                parameters: &[&rev_a, &rev_b],
            },
        ];
        let tone = if let Some(path) = std::env::var_os("PODXT_NORMALIZATION_FIXTURE") {
            PodTone::parse_file(std::fs::read(path).unwrap(), true).unwrap()
        } else {
            PodTone::parse(custom_tone(ContainerKind::L6pa, &models)).unwrap()
        };
        if let Some(path) = std::env::var_os("PODXT_NORMALIZATION_OUTPUT") {
            std::fs::write(
                path,
                apply_normalization(tone.clone()).unwrap().into_bytes(),
            )
            .unwrap();
        }
        let models = if std::env::var_os("PODXT_IMPORT_ORACLE").is_some()
            || std::env::var_os("PODXT_READ_ORACLE").is_some()
        {
            let tone = if std::env::var_os("PODXT_IMPORT_ORACLE").is_some() {
                PodTone::import_editor_tone(tone.into_bytes()).unwrap().0
            } else {
                tone
            };
            let (creator, version) = tone.creator_metadata().unwrap();
            println!(
                "PROJECTION CREATOR {} {:08x}",
                creator.as_deref().unwrap_or("null"),
                creator_version(version.as_deref())
            );
            if let Some(path) = std::env::var_os("PODXT_PATCHER_OUTPUT") {
                std::fs::write(path, tone.as_bytes()).unwrap();
            }
            tone.models
                .iter()
                .zip(&tone.model_chunk_ranges)
                .map(|(m, r)| Model {
                    slot: m.slot,
                    id: m.model_id,
                    bytes: tone.bytes[r.clone()].to_vec(),
                })
                .collect()
        } else if std::env::var_os("PODXT_PATCHER_ORACLE").is_some() {
            let no_metadata = tone.metadata_container().unwrap().is_none();
            let (creator, version) = tone.creator_metadata().unwrap();
            let creator = if no_metadata {
                Some("Line 6 Edit")
            } else {
                creator.as_deref()
            };
            let version = if no_metadata {
                creator_version(Some("3.06.0"))
            } else {
                creator_version(version.as_deref())
            };
            let sharc = tone.device_id != GUITARPORT_TONE_ID;
            let old = !matches!(
                creator,
                Some("Line 6 Monkey" | "GuitarPort" | "Variax Workbench")
            ) && (version as i32) < 0x0209_1200;
            let tone = if sharc {
                legacy_repairs(tone, creator, version).unwrap()
            } else {
                tone
            };
            if sharc && old {
                normalize_all_groups(&tone).unwrap()
            } else {
                tone.models
                    .iter()
                    .zip(&tone.model_chunk_ranges)
                    .map(|(m, r)| Model {
                        slot: m.slot,
                        id: m.model_id,
                        bytes: tone.bytes[r.clone()].to_vec(),
                    })
                    .collect()
            }
        } else {
            normalize_all_groups(&tone).unwrap()
        };
        for m in models {
            let minf = m.minf().unwrap();
            println!(
                "PROJECTION MODEL {:08x} {:08x} {}",
                m.slot,
                m.id,
                u8::from((m.bytes[minf.start + 11] as i8) > 0)
            );
            let fields = preset::chunks(&m.bytes, 12..m.bytes.len()).unwrap();
            for field in fields
                .iter()
                .filter(|field| field.id == *b"PARM" && field.data.len() == 12)
            {
                let p = field.data.start;
                println!(
                    "PROJECTION PARM {:08x} {:08x} {} {:08x}",
                    m.slot,
                    preset::word(&m.bytes, p) & 0x00ff_ffff,
                    preset::word(&m.bytes, p + 4),
                    preset::word(&m.bytes, p + 8)
                );
            }
        }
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
        let pipeline = legacy_pipeline(source.clone()).unwrap();
        assert_eq!(value(&pipeline, 0x10000, 0x200019), Some((0, 99)));
        let mut metadata_bytes = source.as_bytes().to_vec();
        metadata_bytes.extend(iff_edit::iff_chunk(b"LIST", b"UNFO"));
        let length = (metadata_bytes.len() - 8) as u32;
        metadata_bytes[4..8].copy_from_slice(&length.to_be_bytes());
        let unknown = PodTone::parse_file(metadata_bytes, true).unwrap();
        let pipeline = legacy_pipeline(unknown).unwrap();
        assert_eq!(value(&pipeline, 0x10000, 0x200019), Some((1, 42)));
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
