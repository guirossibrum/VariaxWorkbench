//! Offline Guitar XT tone files.
//!
//! The container is the shared Workbench IFF patch, not a Variax model program
//! and not a firmware resource-directory or region-17 record. `L6ToneFileIFFMap`
//! sends FORM/L6PA, FORM/L6FS, and FORM/L6AS to `L6Patch`. `L6ProductConstants.PODXT_LIVE`
//! is 196618 (`0x0003000A`). `L6Patch.UpdateMetaAmpName` reads model slot 196608
//! (`0x00030000`) for a Sharc tone. `UpdateMetaNotesForSetup` reads slot 196609
//! (`0x00030001`) only when the patch type is 2 (L6AS). Asset names are the
//! PODxt Live `GetAssetName` results in `pod_assets`. A 12-byte MINF carries
//! the signed ordinal, two raw reserved bytes, and `m_enabled`. `L6Buffer.Read8`
//! returns a Java signed byte on both mac and Windows. `L6Model` stores that
//! byte in `int m_ordinal` and sets enabled from `Read8() > 0`, so bytes
//! `0x80` through `0xFF` are negative and disabled. The file bytes stay as
//! stored. A 12-byte PARM carries an id, a value type, and raw bits. For the
//! PODxt product, Line6Edit 3.06 maps six amp selectors to shared semantic
//! PARM ids and finite 0..=1 host-scale definitions. Rust allows these edits
//! for source-listed amp models except the `No Amp` association, and only when
//! each existing 12-byte PARM has the expected id, prefix and float type. This
//! is not a device-accepted-domain or model-entitlement claim. Explicit source-
//! backed model-enable edits patch only the selected existing model's canonical
//! MINF enabled byte; the other file bytes are preserved.
//!
//! The MIDI hardware id `L6HW_ID_PODXTLIVE` (18000) is a different namespace.
//! The archived firmware version `0x03010000` is not a requirement of a tone file.

mod bass_translation;

use super::*;
use crate::pod_assets::{self, SlotRole};
use line6_devices::family::podxt::profile::{SharcLayout, SharcProfile};

const GUITARPORT_TONE_ID: u32 = 0x0008_0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContainerKind {
    /// `L6Patch` type 0.
    L6pa,
    /// `L6Patch` type 1.
    L6fs,
    /// `L6Patch` type 2. The only container that exposes the cab slot.
    L6as,
}

impl ContainerKind {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::L6pa => "L6PA",
            Self::L6fs => "L6FS",
            Self::L6as => "L6AS",
        }
    }

    pub const fn exposes_cab(self) -> bool {
        matches!(self, Self::L6as)
    }

    fn from_bytes(tag: &[u8]) -> Option<Self> {
        match tag {
            b"L6PA" => Some(Self::L6pa),
            b"L6FS" => Some(Self::L6fs),
            b"L6AS" => Some(Self::L6as),
            _ => None,
        }
    }
}

/// Value stored in a 12-byte PARM record. The bits are not a knob position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterValue {
    /// `L6ModelParam` value type 0. The bits are the Java `int`.
    Int { bits: u32 },
    /// `L6ModelParam` value type 1. The bits are an IEEE-754 `float`.
    Float { bits: u32 },
    /// Any other type word. Both words stay raw.
    Other { type_word: u32, bits: u32 },
}

/// One PARM chunk. Only the 12-byte `L6ModelParam` record is structured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelParameter {
    Recorded {
        /// High byte of the stored first word. A write uses `0x3F`. A read keeps any byte.
        prefix: u8,
        /// Low 24 bits of the first word.
        id: u32,
        value: ParameterValue,
    },
    /// A PARM chunk whose length is not 12. Its bytes stay in the tone file.
    Opaque { len: usize },
}

/// One model slot copied from MINF. Bytes outside the decoded fields stay in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSlot {
    pub slot: u32,
    pub model_id: u32,
    /// MINF byte 8 as the Java signed byte stored in `int m_ordinal`.
    /// `0x80` is -128 and `0xFF` is -1. The file byte is not rewritten.
    pub ordinal: Option<i8>,
    /// MINF bytes 9 and 10 when the chunk is at least 12 bytes. Not rewritten.
    pub reserved: Option<[u8; 2]>,
    /// MINF byte 11 as `Read8() > 0`. A byte from `0x80` through `0xFF` is not
    /// enabled. This is `m_enabled`, not a bypass flag, and it is not rewritten.
    pub enabled: Option<bool>,
    pub parameters: Vec<ModelParameter>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PodTone {
    pub(super) bytes: Vec<u8>,
    pub(super) name_offset: usize,
    pub(super) name: String,
    pub(super) device_id: u32,
    pub(super) device_version: u32,
    pub(super) pinf_data_len: usize,
    pub(super) container: ContainerKind,
    pub(super) models: Vec<ModelSlot>,
    /// Parsed MINF body ranges parallel to `models`; never extend into padding.
    pub(super) model_minfo_ranges: Vec<std::ops::Range<usize>>,
    patch_children: std::ops::Range<usize>,
    /// Complete MODL chunk spans parallel to `models`, including their padding.
    pub(super) model_chunk_ranges: Vec<std::ops::Range<usize>>,
    pub(super) parameter_value_offsets: Vec<Vec<Option<usize>>>,
    /// Semantic ids decoded from the first word when an opaque PARM is at least four bytes.
    pub(super) opaque_parameter_id_hints: Vec<Vec<Option<u32>>>,
}

/// Model data held in the local editor's Swap Buffer.
#[derive(PartialEq, Eq)]
pub struct PodToneSettings {
    container: ContainerKind,
    device_id: u32,
    model_chunks: Vec<Vec<u8>>,
}

impl ParameterValue {
    fn label(self) -> String {
        match self {
            Self::Int { bits } => format!("int {bits:08x}"),
            Self::Float { bits } => format!("float {bits:08x}"),
            Self::Other { type_word, bits } => format!("type {type_word:08x} bits {bits:08x}"),
        }
    }
}

fn read_parameters(
    bytes: &[u8],
    fields: &[preset::Chunk],
) -> (Vec<ModelParameter>, Vec<Option<usize>>, Vec<Option<u32>>) {
    let parameters = fields
        .iter()
        .filter(|chunk| chunk.id == *b"PARM")
        .map(|chunk| {
            if chunk.data.len() != 12 {
                return ModelParameter::Opaque {
                    len: chunk.data.len(),
                };
            }
            let word0 = preset::word(bytes, chunk.data.start);
            let type_word = preset::word(bytes, chunk.data.start + 4);
            let bits = preset::word(bytes, chunk.data.start + 8);
            let value = match type_word {
                0 => ParameterValue::Int { bits },
                1 => ParameterValue::Float { bits },
                other => ParameterValue::Other {
                    type_word: other,
                    bits,
                },
            };
            ModelParameter::Recorded {
                prefix: (word0 >> 24) as u8,
                id: word0 & 0x00ff_ffff,
                value,
            }
        })
        .collect();
    let offsets = fields
        .iter()
        .filter(|chunk| chunk.id == *b"PARM")
        .map(|chunk| (chunk.data.len() == 12).then_some(chunk.data.start + 8))
        .collect();
    let id_hints = fields
        .iter()
        .filter(|chunk| chunk.id == *b"PARM")
        .map(|chunk| {
            (chunk.data.len() >= 4).then(|| preset::word(bytes, chunk.data.start) & 0x00ff_ffff)
        })
        .collect();
    (parameters, offsets, id_hints)
}

impl PodTone {
    /// Read a Guitar XT file while preserving its stored target.
    pub fn parse(bytes: Vec<u8>) -> Result<Self, ToneError> {
        Self::parse_file(bytes, false)
    }

    pub(crate) fn parse_live(bytes: Vec<u8>) -> Result<Self, ToneError> {
        let tone = Self::parse(bytes)?;
        tone.require_live_target()?;
        Ok(tone)
    }

    /// Check admission to the existing PODxt Live file-to-device workflows.
    pub fn require_live_target(&self) -> Result<(), ToneError> {
        if self.device_id == PODXT_LIVE_TONE_ID {
            Ok(())
        } else {
            Err(ToneError::WrongTarget {
                device_id: self.device_id,
            })
        }
    }

    /// Whether this individual tone uses the original's Bass-to-guitar substitution.
    pub fn needs_bass_live_translation(bytes: &[u8]) -> bool {
        Self::parse_file(bytes.to_vec(), true).is_ok_and(|tone| tone.device_id == 0x0003_000b)
    }

    /// Read a Bass PODxt Live member for display without translating it.
    pub(super) fn parse_bass_for_listing(bytes: Vec<u8>) -> Result<Self, ToneError> {
        let tone = Self::parse_file(bytes, true)?;
        if tone.device_id != 0x0003_000b {
            return Err(ToneError::WrongTarget {
                device_id: tone.device_id,
            });
        }
        Ok(tone)
    }

    /// Preserve Guitar XT targets on open. The legacy GuitarPort import still
    /// makes a Live draft that must be saved to a new path.
    pub fn import_editor_tone(bytes: Vec<u8>) -> Result<(Self, bool), ToneError> {
        let tone = Self::parse_file(bytes, true)?;
        let mut tone = bass_translation::legacy_pipeline(tone)?;
        // L6TonePatcher.OverwriteCreatorInfo uses the Line 6 Edit 3.06 defaults.
        tone.set_metadata_tag(b"IAPP", "Line 6 Edit")?;
        tone.set_metadata_tag(b"IAPV", "3.06.00")?;
        if tone.device_id == 0x0003_000b {
            return Ok((bass_translation::translate(tone)?, true));
        }
        let guitarport = tone.device_id == GUITARPORT_TONE_ID;
        Ok((
            if guitarport {
                tone.into_live_target()
            } else {
                tone
            },
            guitarport,
        ))
    }

    /// Explicitly translate a compatible file to the Live target. The PINF
    /// product word is the only change.
    pub fn into_live_target(mut self) -> Self {
        self.bytes[self.name_offset - 4..self.name_offset]
            .copy_from_slice(&PODXT_LIVE_TONE_ID.to_be_bytes());
        self.device_id = PODXT_LIVE_TONE_ID;
        self
    }

    pub(super) fn parse_file(bytes: Vec<u8>, allow_guitarport: bool) -> Result<Self, ToneError> {
        if bytes.len() as u64 > TONE_BYTES_CEILING {
            return Err(ToneError::format(
                "tone file exceeds the 1 MiB offline librarian ceiling",
            ));
        }
        if bytes.len() < 12 || &bytes[..4] != b"FORM" {
            return Err(ToneError::format(
                "expected an individual FORM tone; banks and collections are not POD presets",
            ));
        }
        let Some(container) = ContainerKind::from_bytes(&bytes[8..12]) else {
            return Err(ToneError::format(
                "expected FORM/L6PA, FORM/L6FS, or FORM/L6AS",
            ));
        };
        if preset::word(&bytes, 4) as usize != bytes.len() - 8 {
            return Err(ToneError::format("FORM length does not match the file"));
        }
        let children = preset::chunks(&bytes, 12..bytes.len()).map_err(ToneError::format)?;
        let info = preset::unique(&children, b"PINF").map_err(ToneError::format)?;
        if info.data.len() < 76 {
            return Err(ToneError::format("truncated PINF chunk"));
        }
        let start = info.data.start;
        if preset::word(&bytes, start) != 1 {
            return Err(ToneError::format(
                "unsupported PINF version; the shared layout uses version word 1",
            ));
        }
        let source_target = preset::word(&bytes, start + 4);
        // Line 6 Edit 3.06 L6ToneFileIFFMap.CreateContainer shares these
        // containers. L6ToneCompatibilityFilter.IsDataCompatible groups their
        // products with GuitarPort. Keep the file ID until explicit translation.
        if !(guitar_xt_target_label(source_target).is_some()
            || allow_guitarport && matches!(source_target, GUITARPORT_TONE_ID | 0x0003_000b))
        {
            return Err(ToneError::WrongTarget {
                device_id: source_target,
            });
        }
        let name_offset = start + 8;
        let name = utf16_name(&bytes[name_offset..name_offset + 64])?;
        let device_version = preset::word(&bytes, start + 72);
        let patch_containers: Vec<_> = children
            .iter()
            .filter(|chunk| preset::container(&bytes, chunk, b"PATC"))
            .collect();
        if patch_containers.len() != 1 {
            return Err(ToneError::format("expected exactly one PATC container"));
        }
        let patch = patch_containers[0];
        let model_chunks = preset::chunks(&bytes, patch.data.start + 4..patch.data.end)
            .map_err(ToneError::format)?;
        let mut models = Vec::new();
        let mut model_minfo_ranges = Vec::new();
        let mut model_chunk_ranges = Vec::new();
        let mut parameter_value_offsets = Vec::new();
        let mut opaque_parameter_id_hints = Vec::new();
        for entry in model_chunks
            .iter()
            .filter(|chunk| preset::container(&bytes, chunk, b"MODL"))
        {
            let fields = preset::chunks(&bytes, entry.data.start + 4..entry.data.end)
                .map_err(ToneError::format)?;
            let minf = preset::unique(&fields, b"MINF").map_err(ToneError::format)?;
            if minf.data.len() < 8 {
                return Err(ToneError::format("truncated MINF chunk"));
            }
            let slot = preset::word(&bytes, minf.data.start + 4);
            if models.iter().any(|model: &ModelSlot| model.slot == slot) {
                return Err(ToneError::format(format!(
                    "ambiguous duplicate model slot {slot:08x}"
                )));
            }
            let (ordinal, reserved, enabled) = if minf.data.len() >= 12 {
                let ordinal_byte = bytes[minf.data.start + 8];
                let enabled_byte = bytes[minf.data.start + 11];
                (
                    Some(ordinal_byte as i8),
                    Some([bytes[minf.data.start + 9], bytes[minf.data.start + 10]]),
                    Some((enabled_byte as i8) > 0),
                )
            } else {
                (None, None, None)
            };
            let (parameters, offsets, id_hints) = read_parameters(&bytes, &fields);
            model_minfo_ranges.push(minf.data.clone());
            model_chunk_ranges.push(entry.data.start - 8..entry.data.end + (entry.data.len() & 1));
            models.push(ModelSlot {
                slot,
                model_id: preset::word(&bytes, minf.data.start),
                ordinal,
                reserved,
                enabled,
                parameters,
            });
            parameter_value_offsets.push(offsets);
            opaque_parameter_id_hints.push(id_hints);
        }
        Ok(Self {
            bytes,
            name_offset,
            name,
            device_id: source_target,
            device_version,
            pinf_data_len: info.data.len(),
            container,
            models,
            model_minfo_ranges,
            patch_children: patch.data.start + 4..patch.data.end,
            model_chunk_ranges,
            parameter_value_offsets,
            opaque_parameter_id_hints,
        })
    }

    pub fn settings(&self) -> PodToneSettings {
        PodToneSettings {
            container: self.container,
            device_id: self.device_id,
            model_chunks: self
                .model_chunk_ranges
                .iter()
                .map(|range| self.bytes[range.clone()].to_vec())
                .collect(),
        }
    }

    /// Replace model data while preserving the destination's name, tags and
    /// other chunks, including opaque data between model chunks.
    pub fn with_settings(&self, settings: &PodToneSettings) -> Result<Self, ToneError> {
        if self.container != settings.container {
            return Err(ToneError::format(
                "Swap Buffer settings belong to a different tone or setup type.",
            ));
        }
        self.replace_models(settings)
    }

    /// Replace the model data from another patch, keeping the destination format.
    pub fn with_patch_models(&self, source: &Self) -> Result<Self, ToneError> {
        self.replace_models(&source.settings())
    }

    fn replace_models(&self, settings: &PodToneSettings) -> Result<Self, ToneError> {
        if self.device_id != settings.device_id {
            return Err(ToneError::format(
                "Model data belongs to a different Guitar XT file target.",
            ));
        }
        let mut models = settings.model_chunks.iter();
        let mut children = Vec::new();
        let mut start = self.patch_children.start;
        for range in &self.model_chunk_ranges {
            children.extend_from_slice(&self.bytes[start..range.start]);
            if let Some(model) = models.next() {
                children.extend_from_slice(model);
            }
            start = range.end;
        }
        for model in models {
            children.extend_from_slice(model);
        }
        children.extend_from_slice(&self.bytes[start..self.patch_children.end]);

        let mut bytes = self.bytes.clone();
        iff_edit::splice_iff(
            &mut bytes,
            self.patch_children.clone(),
            children,
            &[4, self.patch_children.start - 8],
        )?;
        Self::parse(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn device_id(&self) -> u32 {
        self.device_id
    }

    pub fn target_label(&self) -> &'static str {
        guitar_xt_target_label(self.device_id).expect("validated Guitar XT file target")
    }

    pub fn sharc_layout(&self) -> SharcLayout {
        guitar_xt_profile(self.device_id)
            .expect("validated Guitar XT file target")
            .layout
    }

    pub fn device_version(&self) -> u32 {
        self.device_version
    }

    pub fn container(&self) -> ContainerKind {
        self.container
    }

    pub fn models(&self) -> &[ModelSlot] {
        &self.models
    }
    /// Asset name for the exposed cab model id.
    pub fn cab_asset_name(&self) -> Option<&'static str> {
        self.cab_model_id().and_then(pod_assets::asset_name)
    }

    /// Slots whose id is not in `kGPXTSlot_*`.
    pub fn undecoded_slots(&self) -> usize {
        self.models
            .iter()
            .filter(|model| SlotRole::from_id(model.slot).is_none())
            .count()
    }

    /// PARM chunks whose length is the 12-byte record. Their ranges are still unknown.
    pub fn recorded_parameter_chunks(&self) -> usize {
        self.models
            .iter()
            .flat_map(|model| &model.parameters)
            .filter(|parameter| matches!(parameter, ModelParameter::Recorded { .. }))
            .count()
    }

    /// PARM chunks that are not the 12-byte record.
    pub fn undecoded_parameter_chunks(&self) -> usize {
        self.models
            .iter()
            .flat_map(|model| &model.parameters)
            .filter(|parameter| matches!(parameter, ModelParameter::Opaque { .. }))
            .count()
    }

    /// One line per model, then one line per parameter. This does not edit the file.
    pub fn control_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for model in &self.models {
            lines.push(pod_assets::describe_model(
                model.slot,
                model.model_id,
                model.ordinal,
                model.reserved,
                model.enabled,
            ));
            for parameter in &model.parameters {
                lines.push(match parameter {
                    ModelParameter::Opaque { len } => format!("opaque parameter {len} bytes"),
                    ModelParameter::Recorded { prefix, id, value } => {
                        pod_assets::describe_parameter(*prefix, *id, &value.label())
                    }
                });
            }
        }
        lines
    }

    /// Hex id, with the asset name in front when the table has one.
    pub fn model_label(id: Option<u32>) -> String {
        match id {
            Some(id) => match pod_assets::asset_name(id) {
                Some(name) => format!("{name} {id:08x}"),
                None => format!("{id:08x}"),
            },
            None => "absent".into(),
        }
    }

    pub fn save_copy(&self, path: &Path) -> Result<(), ToneError> {
        document::save_new(path, &self.bytes).map_err(ToneError::format)
    }
}

pub(crate) fn guitar_xt_target_label(device_id: u32) -> Option<&'static str> {
    guitar_xt_profile(device_id).map(|profile| profile.name)
}

fn guitar_xt_profile(device_id: u32) -> Option<&'static SharcProfile> {
    SharcProfile::for_file_id(device_id)
}

fn utf16_name(bytes: &[u8]) -> Result<String, ToneError> {
    if bytes.len() != 64 {
        return Err(ToneError::format("PINF name field is not 64 bytes"));
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16(&units).map_err(|_| ToneError::format("invalid UTF-16 tone name"))
}
