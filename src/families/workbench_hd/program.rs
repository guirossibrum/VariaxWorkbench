//! Offline Workbench HD 2.15 program rendering.
//!
//! The writer follows WB2Preset::UpdatePatchStruct as mapped in #504 and
//! research/jtv-math-word-map.json. The asset inputs use MINFO IDs, independent
//! of the detected guitar model byte.

use serde::Serialize;

use super::preset::{PresetParameter, Wb2Preset};
use crate::math::engine_wb2_pow10;
use crate::workbench_asset::{AssetModelId, CallerSuppliedDecodedModel, ModelCategory};

pub const PROGRAM_WORDS: usize = 1092;
pub const DEFAULT_EQ_WORDS: usize = 60;
const PICKUP_WORDS: usize = 30;
const PITCH_FX_FLAG: u32 = 0x80010;
const PICKUP_ENABLE_WORD: usize = 998;
const WORD_MASK: u32 = 0xff_ffff;

#[derive(Clone, Copy)]
enum Writer {
    BodyAsset,
    PickupAsset(usize),
    Integer(usize),
    Scalar(usize),
    Pitch(usize),
    Decibels(usize, f64),
    VxFloat(usize),
    Tone,
    ToneGate,
    PickupEnable(usize),
    PitchEnable,
    ScalarWithComplement(usize, usize),
}

use Writer::*;

const BODY: [Writer; 11] = [
    BodyAsset,
    Integer(1000),
    Integer(1001),
    Integer(1002),
    Integer(1003),
    Tone,
    ToneGate,
    Integer(1005),
    Integer(999),
    Decibels(875, 0.5),
    ScalarWithComplement(1067, 1066),
];

const fn pickup(position: usize) -> [Writer; 5] {
    [
        PickupAsset(position),
        PickupEnable(position),
        VxFloat(1011 + position * 2),
        VxFloat(1017 + position * 2),
        Decibels(771 + position, 0.0625),
    ]
}

const GROUPS: [(&str, &[Writer]); 8] = [
    ("BODY", &BODY),
    ("PUP1", &pickup(0)),
    ("PUP2", &pickup(1)),
    ("PUP3", &pickup(2)),
    (
        "STRG",
        &[
            Scalar(1059),
            Scalar(1060),
            Scalar(1061),
            Scalar(1062),
            Scalar(1063),
            Scalar(1064),
        ],
    ),
    (
        "ALTT",
        &[
            Integer(1058),
            Pitch(1052),
            Pitch(1053),
            Pitch(1054),
            Pitch(1055),
            Pitch(1056),
            Pitch(1057),
        ],
    ),
    (
        "PIFX",
        &[
            PitchEnable,
            Pitch(680),
            Pitch(681),
            Pitch(682),
            Pitch(683),
            Pitch(684),
            Pitch(685),
            ScalarWithComplement(758, 752),
            ScalarWithComplement(759, 753),
            ScalarWithComplement(760, 754),
            ScalarWithComplement(761, 755),
            ScalarWithComplement(762, 756),
            ScalarWithComplement(763, 757),
        ],
    ),
    ("SYST", &[Integer(1091)]),
];

/// A parameter address from the editable groups of the #523 writer table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ParameterKey {
    group: &'static str,
    index: u32,
}

impl ParameterKey {
    pub fn new(group: &str, index: u32) -> Result<Self, String> {
        let (group, writers) = GROUPS
            .into_iter()
            .find(|(code, _)| *code == group)
            .ok_or("Unknown WB2P parameter group.")?;
        if group == "SYST" {
            return Err("WB2P SYST is preserved as system data.".into());
        }
        if writers.get(index as usize).is_none() {
            return Err(parameter_error(group, index as usize, "unknown index"));
        }
        Ok(Self { group, index })
    }

    pub fn all() -> impl Iterator<Item = Self> {
        GROUPS
            .into_iter()
            .filter(|(group, _)| *group != "SYST")
            .flat_map(|(group, writers)| {
                (0..writers.len() as u32).map(move |index| Self { group, index })
            })
    }

    pub fn group(self) -> &'static str {
        self.group
    }

    pub fn index(self) -> u32 {
        self.index
    }

    pub(super) fn matches(self, parameter: &PresetParameter) -> bool {
        parameter.group == self.group.as_bytes() && parameter.index == self.index
    }

    pub(super) fn validate(self, replacement: &PresetParameter) -> Result<(), String> {
        let (_, writers) = GROUPS
            .into_iter()
            .find(|(group, _)| *group == self.group)
            .expect("validated WB2P parameter group");
        let writer = writers[self.index as usize];
        let bits = writer.read(replacement)?;
        let category = match writer {
            BodyAsset => ModelCategory::Body,
            PickupAsset(_) => ModelCategory::Pickup,
            _ => return Ok(()),
        };
        if AssetModelId(bits).category() != Some(category) {
            return Err(parameter_error(
                self.group,
                self.index as usize,
                "asset ID belongs to the wrong model category",
            ));
        }
        Ok(())
    }

    pub(super) fn missing(self) -> String {
        parameter_error(self.group, self.index as usize, "missing")
    }
}

/// Render a complete, named WB2P preset into 1,092 low-24-bit host words.
///
/// Supply decoded 2.15 body and pickup payloads and the 60 coefficients from
/// the 2.15 default 12-string EQ. The six preceding header words are part of
/// the writer. The result retains the SYST value from the preset.
pub fn render_program(
    preset: &Wb2Preset<'_>,
    models: &[CallerSuppliedDecodedModel<'_>],
    default_eq: &[u32; DEFAULT_EQ_WORDS],
) -> Result<[u32; PROGRAM_WORDS], String> {
    let name = preset.name.ok_or("missing WB2P program name")?;
    let mut padded_name = [b' '; 18];
    padded_name
        .get_mut(..name.len())
        .ok_or("WB2P program name exceeds 18 bytes")?
        .copy_from_slice(name);

    let mut image = [0; PROGRAM_WORDS];
    for (group, writers) in GROUPS {
        if group == "PUP1" {
            image[PICKUP_ENABLE_WORD] = 0;
        }
        let mut parameters = [None; 13];
        for parameter in preset
            .parameters
            .iter()
            .filter(|parameter| parameter.group == group.as_bytes())
        {
            let index = parameter.index as usize;
            let writer = writers
                .get(index)
                .ok_or_else(|| parameter_error(group, index, "unknown index"))?;
            parameters[index] = Some(writer.read(parameter)?);
        }
        for (index, writer) in writers.iter().enumerate() {
            let bits = parameters[index].ok_or_else(|| parameter_error(group, index, "missing"))?;
            writer.write(&mut image, bits, models, default_eq)?;
        }
    }
    for (word, &[a, b, c]) in image[851..857]
        .iter_mut()
        .zip(padded_name.as_chunks::<3>().0)
    {
        *word = u32::from_be_bytes([0, a, b, c]);
    }
    Ok(image.map(|word| word & WORD_MASK))
}

impl Writer {
    fn read(self, parameter: &PresetParameter) -> Result<u32, String> {
        let float = matches!(
            self,
            Scalar(_) | Pitch(_) | Decibels(..) | VxFloat(_) | Tone | ScalarWithComplement(..)
        );
        let error = |reason| {
            parameter_error(
                &String::from_utf8_lossy(&parameter.group),
                parameter.index as usize,
                reason,
            )
        };
        if parameter.type_tag != u32::from(float) {
            return Err(error("unexpected type"));
        }
        if float && !f32::from_bits(parameter.value_bits).is_finite() {
            return Err(error("non-finite float"));
        }
        Ok(parameter.value_bits)
    }

    fn write(
        self,
        image: &mut [u32; PROGRAM_WORDS],
        bits: u32,
        models: &[CallerSuppliedDecodedModel<'_>],
        default_eq: &[u32; DEFAULT_EQ_WORDS],
    ) -> Result<(), String> {
        let value = f32::from_bits(bits);
        match self {
            BodyAsset => {
                let bytes = model_payload::<PROGRAM_WORDS>(
                    models,
                    AssetModelId(bits),
                    ModelCategory::Body,
                )?;
                copy_words(image, bytes);
                if image[1] & PITCH_FX_FLAG != PITCH_FX_FLAG {
                    image[686..692].copy_from_slice(&[0x174, 0x174, 0x174, 0x151, 0x151, 0x14f]);
                    image[692..752].copy_from_slice(default_eq);
                }
            }
            PickupAsset(position) => {
                let bytes = model_payload::<PICKUP_WORDS>(
                    models,
                    AssetModelId(bits),
                    ModelCategory::Pickup,
                )?;
                let (first, rest) = bytes.split_first().expect("30-word pickup");
                image[905 + position] = u32::from_le_bytes(*first);
                let start = 911 + 29 * position;
                copy_words(&mut image[start..start + 29], rest);
            }
            Integer(word) => image[word] = bits,
            Scalar(word) => image[word] = quantize(value),
            Pitch(word) => image[word] = quantize(value / 12.0),
            Decibels(word, scale) => {
                let linear = engine_wb2_pow10(f64::from(value) / 20.0) * scale;
                image[word] = quantize(linear as f32);
            }
            VxFloat(word) => image[word..word + 2].copy_from_slice(&vxfloat(bits)),
            Tone => {
                let rounded = (f64::from(value) * 255.0 + 0.5) as f32;
                let byte = rounded as i32 as u32 & 0xff;
                image[36] = (image[36] & !0xff) | byte;
            }
            ToneGate => {
                if bits == 0 {
                    image[36] |= 0x1ff;
                } else {
                    image[36] &= !0x100;
                }
            }
            PickupEnable(position) => {
                let mut mask = swap_pickup_codes(image[PICKUP_ENABLE_WORD]);
                let bit = 1 << position;
                if bits == 0 {
                    mask &= !bit;
                } else {
                    mask |= bit;
                }
                if mask == 7 {
                    mask = if position == 0 { 3 } else { 6 };
                }
                image[PICKUP_ENABLE_WORD] = swap_pickup_codes(mask);
            }
            PitchEnable => {
                if bits == 0 {
                    image[1] &= !PITCH_FX_FLAG;
                } else {
                    image[1] |= PITCH_FX_FLAG;
                }
            }
            ScalarWithComplement(word, complement) => {
                image[word] = quantize(value);
                image[complement] = quantize(1.0 - value);
            }
        }
        Ok(())
    }
}

fn parameter_error(group: &str, index: usize, reason: &str) -> String {
    format!("WB2P {group} parameter {index}: {reason}")
}

fn model_payload<'a, const WORDS: usize>(
    models: &[CallerSuppliedDecodedModel<'a>],
    id: AssetModelId,
    category: ModelCategory,
) -> Result<&'a [[u8; 4]; WORDS], String> {
    let model = models
        .iter()
        .find(|model| model.model_id == id && id.category() == Some(category))
        .ok_or_else(|| format!("missing WB2P {category:?} asset {:08x}", id.0))?;
    let (words, remainder) = model.bytes.as_chunks::<4>();
    if remainder.is_empty()
        && let Ok(words) = words.try_into()
    {
        return Ok(words);
    }
    Err(format!(
        "WB2P asset {:08x} must contain {WORDS} words",
        id.0
    ))
}

fn copy_words(destination: &mut [u32], source: &[[u8; 4]]) {
    for (word, bytes) in destination.iter_mut().zip(source) {
        *word = u32::from_le_bytes(*bytes);
    }
}

fn quantize(value: f32) -> u32 {
    let scaled = f64::from(value.clamp(-1.0, 1.0)) * 8_388_607.0;
    (scaled + 0.5_f64.copysign(scaled)) as i32 as u32
}

fn vxfloat(bits: u32) -> [u32; 2] {
    if bits & 0x7fff_ffff == 0 {
        return [0, 0];
    }
    let exponent = ((bits >> 23) & 0xff) + 1;
    let fraction = (bits >> 1) & 0x3f_ffff;
    let mantissa = if bits & 0x8000_0000 == 0 {
        fraction | 0x40_0000
    } else {
        (fraction ^ 0x3f_ffff) | 0x80_0000
    };
    [exponent, mantissa]
}

fn swap_pickup_codes(value: u32) -> u32 {
    match value {
        3 => 4,
        4 => 3,
        value => value,
    }
}

#[cfg(test)]
mod tests;
