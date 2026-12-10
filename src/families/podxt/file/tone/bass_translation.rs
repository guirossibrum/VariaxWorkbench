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

// Line 6 Edit runs its version-dependent compatibility repairs before model
// substitution. Those general PODxt repairs are tracked by #606; older or
// unknown-creator inputs are not yet repaired here.
fn legacy_repairs_before_substitution(tone: PodTone) -> PodTone {
    tone
}

pub(super) fn translate(tone: PodTone) -> Result<PodTone, ToneError> {
    let tone = legacy_repairs_before_substitution(tone);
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
