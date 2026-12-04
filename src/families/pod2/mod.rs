//! Offline POD2 tone conversion for source-verified post-amp tones.
//!
//! The original sources are Line 6 Edit 3.06 build 104,
//! `L6POD2MIDITranscoder.DecodePatch`, `L6POD2ParamMap`, and
//! `L6Patch`/`L6Model`/`L6ModelParam` IFF serialization. File target 768
//! describes the normalized tone. The read's source remains separate.

use crate::{pod_assets, preset::PresetFile, shared::iff::iff_chunk};
use line6_devices::family::pod2::{Product, ReadTarget, ReadTone};

/// The patch metadata is supplied by the creator, independently of the device.
pub struct Pod2ToneMetadata<'a> {
    pub creator: &'a str,
    pub version: &'a str,
    pub modified_unix_seconds: u64,
}

pub struct NormalizedPod2Tone {
    pub source: Product,
    pub location: ReadTarget,
    pub file: PresetFile,
}

/// Convert a decoded tone in memory. Supports Compressor, Swell, Tremolo,
/// Chorus, Flanger, Rotary and Bypass with post-amp volume and ASCII names.
/// The original pre-amp volume move produces duplicate records. Conversion
/// refuses that placement until their serialized order is verified.
pub fn normalize_pod2_tone(
    read: &ReadTone,
    metadata: Pod2ToneMetadata<'_>,
) -> Result<NormalizedPod2Tone, String> {
    let bytes = &read.packed;
    // DecodePatch calls MapFXType in decode mode before FXModelCoder. The
    // Its combined-delay aliases select the same models independently of
    // the delay-enable byte.
    let half_knob = |offset: usize| (f32::from(bytes[offset]) / 63.0).to_bits();
    let unit = |offset: usize| (f32::from(bytes[offset]) / 127.0).to_bits();
    let word = |offset: usize| u16::from_be_bytes([bytes[offset], bytes[offset + 1]]);
    let (effect_id, effect_parameters) = match bytes[46] {
        // Selector 6 decodes to 10. The bypass model has no FX parameters.
        6 | 10 => (0x7fffffff, vec![]),
        7 | 11 => {
            let ratio = (f32::from(bytes[48]) / 127.0 * 5.0) as u32;
            (0x02000000, vec![(0x100000, ratio)])
        }
        14 => (0x02000008, vec![(0x100000, half_knob(48))]),
        5 | 9 => (
            0x02030003,
            vec![
                (0x100000, modulation_speed(word(48) & 0x0fff)),
                (0x100001, unit(50)),
            ],
        ),
        selector @ (4 | 8 | 0 | 12 | 1 | 13 | 3 | 15) => {
            let model = match selector {
                4 | 8 => 0x02030000,
                0 | 12 => 0x0203000f,
                1 | 13 => 0x02030001,
                _ => 0x02030010,
            };
            let depth = f32::from(word(50) & 0x01ff) / 312.0;
            let feedback = f32::from(bytes[52]) / 127.0 * 2.0 - 1.0;
            let predelay = (f32::from(word(53) & 0x03ff) - 1.0) / 779.0;
            (
                model,
                vec![
                    (0x100000, modulation_speed(word(48) & 0x1fff)),
                    (0x100001, depth.to_bits()),
                    (0x100002, feedback.to_bits()),
                    (0x100003, predelay.to_bits()),
                ],
            )
        }
        2 => (
            0x02030002,
            vec![
                (0x100000, u32::from(bytes[48] != 0)),
                (0x100001, modulation_speed(word(49) & 0x0fff)),
                // DecodePatch visits slow speed and then depth. Both
                // definitions use the same ID, so FindParam reuses the
                // record and only the depth from byte 47 survives.
                (0x100002, half_knob(47)),
            ],
        ),
        selector => {
            return Err(format!(
                "POD2 effect selector {selector} is outside the verified mappings"
            ));
        }
    };
    if bytes[24] == 0 {
        return Err("POD2 pre-amp volume slot is outside the verified conversion".into());
    }
    if let Some(offset) = [21, 25, 30, 31, 32, 33, 35, 37]
        .into_iter()
        .find(|&offset| bytes[offset] != 0)
    {
        return Err(format!(
            "no verified mapping for POD2 payload byte {offset}"
        ));
    }
    let amp = u32::from(bytes[8]);
    let amp_name = pod_assets::asset_name(amp)
        .filter(|_| amp < 32)
        .ok_or("POD2 amp index is outside the verified catalog")?;
    let cab = u32::from(bytes[44]);
    if cab >= 16 {
        return Err("POD2 cab index is outside the verified catalog".into());
    }

    // The original strips only trailing spaces and NULs before ASCII decoding.
    let name_bytes = &bytes[55..];
    let name_len = name_bytes
        .iter()
        .rposition(|&byte| byte != 0 && byte != b' ')
        .map_or(0, |last| last + 1);
    let name = &name_bytes[..name_len];
    if !name.is_ascii() || name.contains(&0) {
        return Err("POD2 name is outside the verified ASCII file mapping".into());
    }
    let name = std::str::from_utf8(name).expect("validated ASCII");
    let mut info = Vec::from(1_u32.to_be_bytes());
    info.extend(768_u32.to_be_bytes());
    info.extend(utf16(name, Some(32)));
    info.extend(0_u32.to_be_bytes());

    // Slot and local parameter IDs come from GetModelForParam and ParamToPID.
    let enabled = |offset: usize| bytes[offset] != 0;
    let boolean = |offset| u32::from(enabled(offset));
    let delay_word = u32::from_be_bytes(bytes[26..30].try_into().expect("four delay bytes"));
    let delay_ms = ((delay_word & 0x1ffff) / 6) as f32 / 16383.0 * 3150.0;
    let gate_threshold = (f32::from(bytes[16]) / 96.0 * 96.0 - 96.0).to_bits();

    let mut patch = b"PATC".to_vec();
    model(
        &mut patch,
        0x030000,
        amp,
        true,
        &[
            (0x100003, half_knob(9)),
            (0x100006, half_knob(10)),
            (0x100000, half_knob(11)),
            (0x100001, half_knob(12)),
            (0x100002, half_knob(13)),
            (0x100004, half_knob(14)),
            (0x100005, half_knob(15)),
            (7, boolean(0)),
            (8, boolean(1)),
            (9, boolean(2)),
            (10, boolean(7)),
        ],
    );
    model(&mut patch, 0x030001, 0x01000000 + cab, true, &[]);
    model(
        &mut patch,
        0x030003,
        0x020b0002,
        true,
        &[(0x100000, half_knob(45))],
    );
    model(
        &mut patch,
        0x020000,
        0x02000001,
        enabled(6),
        &[(0, gate_threshold), (3, half_knob(17))],
    );
    // The wah enable has no SysEx mapping. The model starts disabled.
    model(
        &mut patch,
        0x020002,
        0x02060001,
        false,
        &[(1, unit(18)), (3, unit(19)), (2, unit(20))],
    );
    model(
        &mut patch,
        0x050002,
        0x02070001,
        true,
        &[(3, unit(22)), (4, unit(23))],
    );
    model(
        &mut patch,
        0x050004,
        0x02020000,
        enabled(3),
        &[
            (0x100000, delay_ms.to_bits()),
            (0x100001, half_knob(34)),
            (0x010001, half_knob(36)),
        ],
    );
    let reverb = if enabled(38) { 0x02040000 } else { 0x02040001 };
    model(
        &mut patch,
        0x050005,
        reverb,
        enabled(5),
        &[
            (0x100000, half_knob(39)),
            (0x100002, half_knob(40)),
            (0x100003, half_knob(41)),
            (0x100004, half_knob(42)),
            (0x010002, half_knob(43)),
        ],
    );
    // GetFXParamDef emits only this model's declared parameters.
    model(
        &mut patch,
        0x050003,
        effect_id,
        enabled(4),
        &effect_parameters,
    );

    let mut tags = b"UNFO".to_vec();
    let date = metadata.modified_unix_seconds.to_string();
    for (tag, value) in [
        (b"IAPP", metadata.creator),
        (b"IAPV", metadata.version),
        (b"IAMP", amp_name),
        (b"IDAT", date.as_str()),
    ] {
        tags.extend(iff_chunk(tag, &utf16(value, None)));
    }
    let mut form = b"L6PA".to_vec();
    form.extend(iff_chunk(b"PINF", &info));
    form.extend(iff_chunk(b"LIST", &patch));
    form.extend(iff_chunk(b"LIST", &tags));

    Ok(NormalizedPod2Tone {
        source: read.source,
        location: read.location,
        file: PresetFile::parse(iff_chunk(b"FORM", &form))?,
    })
}

// ModSpeedCoder.Decode in SysEx mode takes a masked millisecond period.
fn modulation_speed(period: u16) -> u32 {
    let seconds = f32::from(period) / 1000.0;
    let speed = if seconds == 0.0 { 0.0 } else { 1.0 / seconds };
    speed.to_bits()
}

fn utf16(value: &str, width: Option<usize>) -> Vec<u8> {
    let mut bytes: Vec<u8> = value.encode_utf16().flat_map(u16::to_be_bytes).collect();
    if let Some(width) = width {
        bytes.resize(width * 2, 0);
    }
    bytes
}

fn model(patch: &mut Vec<u8>, slot: u32, id: u32, enabled: bool, fields: &[(u32, u32)]) {
    let mut info = id.to_be_bytes().to_vec();
    info.extend(slot.to_be_bytes());
    info.extend([0, 0, 0, u8::from(enabled)]);
    let mut model = b"MODL".to_vec();
    model.extend(iff_chunk(b"MINF", &info));
    for &(id, bits) in fields {
        let mut data = (0x3f000000 | id).to_be_bytes().to_vec();
        // Fresh L6ModelParam values start at type 0. SetValueBits changes
        // only their bits, even when a wire coder returns an IEEE-754 value.
        data.extend(0_u32.to_be_bytes());
        data.extend(bits.to_be_bytes());
        model.extend(iff_chunk(b"PARM", &data));
    }
    patch.extend(iff_chunk(b"LIST", &model));
}

#[cfg(test)]
mod tests;
