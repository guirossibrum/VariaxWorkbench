use super::{iff_edit::*, *};
use line6_devices::family::podxt::profile::SharcLayout;
use serde::Deserialize;
mod setup;
mod wire;
use std::{borrow::Cow, collections::BTreeMap, sync::OnceLock};
pub use wire::*;

const TABLE: &str = include_str!("../../../../research/podxt-live-parameters.json");

#[derive(Deserialize)]
pub struct PodParameterTable {
    schema_version: u32,
    pub parameters: Vec<PodParameter>,
    pub catalog: Vec<PodModelChoice>,
    model_names: Vec<ModelName>,
    layouts: Vec<Layout>,
    definitions: BTreeMap<String, Definition>,
    formats: BTreeMap<String, DisplayFormat>,
    tweak_targets: TweakTargets,
    note_sync: NoteSync,
}

#[derive(Deserialize)]
pub struct PodParameter {
    pub key: String,
    pub block: String,
    pub selector: Option<u32>,
    availability: Option<String>,
    file_field: Option<FileField>,
    parm: Option<u32>,
    #[serde(default)]
    slots: Vec<u32>,
    definition: Option<String>,
    pub catalog: Option<String>,
    #[serde(default)]
    bass_cab_ids: Vec<u32>,
    bass_cab_definition: Option<String>,
    #[serde(default)]
    applicable_amp_ids: Vec<u32>,
    pub variax_family: Option<u32>,
    tone_encoding: Option<String>,
    live_encoding: Option<String>,
    #[serde(default)]
    live_cc: Vec<u8>,
    #[serde(default)]
    pub tone_offsets: Vec<usize>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
enum FileField {
    #[serde(rename = "MINF model ID")]
    Model,
    #[serde(rename = "MINF enabled")]
    Enable,
    #[serde(rename = "MINF slot ID")]
    Slot,
    #[serde(rename = "PARM")]
    Parameter,
}

#[derive(Deserialize)]
pub struct PodModelChoice {
    pub block: String,
    pub index: u8,
    pub id: u32,
    pub pack: u8,
}

#[derive(Deserialize)]
struct ModelName {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
struct Layout {
    block: String,
    model_id: u32,
    knobs: BTreeMap<String, String>,
    editor_tweak_order: Vec<i32>,
}

#[derive(Deserialize)]
pub struct Definition {
    pub label: String,
    host_type: HostType,
    host_range: [f32; 2],
    format: String,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum HostType {
    Int,
    Float32,
}

#[derive(Deserialize)]
pub struct DisplayFormat {
    pub unit: Option<String>,
    pub decimals: Option<i32>,
    display_range: Option<[f32; 2]>,
    nine_points_hz: Option<[f64; 9]>,
    normalized_mapping_endpoints: Option<[f32; 2]>,
    alias: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Choice {
    Integer((u32, String)),
    Association((u8, String, u32)),
}

#[derive(Deserialize)]
struct TweakTargets {
    ordinals: Vec<TweakTarget>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TweakTarget {
    Fixed([u32; 1]),
    Selector(u32),
    Layout { block: String, knob: usize },
}

#[derive(Deserialize)]
struct NoteSync {
    ordinal_1_to_13: [f32; 13],
}

pub fn pod_parameter_table() -> &'static PodParameterTable {
    static PARSED: OnceLock<PodParameterTable> = OnceLock::new();
    PARSED.get_or_init(|| {
        let parsed: PodParameterTable =
            serde_json::from_str(TABLE).expect("the committed PODxt table must be valid");
        assert_eq!(parsed.schema_version, 1);
        parsed
    })
}

impl PodParameterTable {
    pub fn parameter(&self, key: &str) -> Option<&PodParameter> {
        self.parameters.iter().find(|row| row.key == key)
    }

    pub fn model_name(&self, id: u32) -> Option<&str> {
        self.model_names
            .iter()
            .find(|model| model.id == id)
            .map(|model| model.name.as_str())
    }

    fn layout(&self, block: &str, id: u32) -> Option<&Layout> {
        self.layouts
            .iter()
            .find(|layout| layout.block == block && layout.model_id == id)
    }
}

impl PodParameter {
    pub(crate) fn file_live_control(&self) -> Option<line6_devices::family::podxt::LiveControl> {
        self.file_field?;
        self.control_by_cc()
    }

    pub fn live_control(&self) -> Option<line6_devices::family::podxt::LiveControl> {
        if self.tone_encoding.as_deref() == Some("constant-127") {
            return None;
        }
        self.control_by_cc()
    }

    fn control_by_cc(&self) -> Option<line6_devices::family::podxt::LiveControl> {
        use line6_devices::family::podxt::{Control, LiveControl, Setting};
        let cc = *self.live_cc.first()?;
        if self.availability.as_deref() != Some("Live") {
            return None;
        }
        Control::ALL
            .into_iter()
            .map(LiveControl::Basic)
            .chain(Setting::ALL.into_iter().map(LiveControl::Additional))
            .find(|control| control.cc() == cc)
    }
}

/// Presentation for a controller in a PODxt Live tone dump. The device
/// library still decides which controllers may be sent.
#[cfg(feature = "usb")]
pub struct PodWireLabel<'a> {
    pub block: &'a str,
    pub label: &'a str,
    format: Option<&'a DisplayFormat>,
}

#[cfg(feature = "usb")]
impl PodWireLabel<'_> {
    pub fn choices(&self) -> impl Iterator<Item = (u32, &str)> {
        self.format
            .into_iter()
            .flat_map(|format| &format.choices)
            .filter_map(|choice| match choice {
                Choice::Integer((value, label)) => Some((*value, label.as_str())),
                Choice::Association(_) => None,
            })
    }
}

#[cfg(feature = "usb")]
impl PodParameterTable {
    pub fn wire_label(
        &self,
        cc: u8,
        current_model: impl FnOnce(&str) -> Option<u32>,
    ) -> Option<PodWireLabel<'_>> {
        let offset = 32 + usize::from(cc);
        let row = self.parameters.iter().find(|row| {
            row.availability.as_deref() == Some("Live") && row.tone_offsets.first() == Some(&offset)
        })?;
        let definition_key = match row.definition.as_deref()? {
            "asset selector" => {
                return Some(PodWireLabel {
                    block: &row.block,
                    label: "Model",
                    format: None,
                });
            }
            "model-specific" => {
                let layout = self.layout(&row.block, current_model(&row.block)?)?;
                layout.knobs.get(&row.key)?
            }
            key if !row.bass_cab_ids.is_empty() => {
                let cab = current_model("cab");
                if cab.is_some_and(|id| row.bass_cab_ids.contains(&id)) {
                    row.bass_cab_definition.as_deref().unwrap_or(key)
                } else {
                    key
                }
            }
            key => key,
        };
        let definition = self.definitions.get(definition_key)?;
        let format = self.formats.get(&definition.format);
        let format = format.and_then(|format| {
            format
                .alias
                .as_ref()
                .map_or(Some(format), |alias| self.formats.get(alias))
        });
        Some(PodWireLabel {
            block: &row.block,
            label: &definition.label,
            format,
        })
    }
}

pub struct PodControl<'a> {
    pub parameter: &'a PodParameter,
    pub definition: Option<&'a Definition>,
    pub format: Option<&'a DisplayFormat>,
    pub bits: Option<u32>,
    /// The original editor would create an integer-zero parameter on this read.
    pub source_initialized: bool,
    pub choices: Vec<(u32, Cow<'a, str>)>,
    packs: u8,
}

impl PodControl<'_> {
    pub fn label(&self) -> &str {
        if self.parameter.catalog.is_some() {
            return "Model";
        }
        match self.definition {
            Some(definition) if definition.format == "HARMONY_1457" => "Harmony 1457",
            Some(definition) if definition.format == "HARMONY_1M335" => "Harmony 1m335",
            Some(definition) => &definition.label,
            None => &self.parameter.key,
        }
    }

    pub fn live_control(&self) -> Option<line6_devices::family::podxt::LiveControl> {
        self.parameter.live_control()
    }

    #[cfg(feature = "usb")]
    pub fn live_target(&self, bits: u32) -> Option<line6_devices::family::podxt::LiveTarget> {
        use line6_devices::family::podxt::{LiveControl, LiveTarget, Target, Value};
        let control = self.live_control()?;
        if let LiveControl::Additional(setting) = control
            && setting.model_list().is_some()
        {
            return Some(LiveTarget::Additional(setting, setting.model_index(bits)?));
        }
        let live_encoding = self.parameter.key != "GATE_THRESH";
        let bytes = encode_tone_field(pod_parameter_table(), self.parameter, bits, live_encoding)?;
        let &(_, first) = bytes.first()?;
        match control {
            LiveControl::Basic(control) => Some(LiveTarget::Basic(
                control,
                Target::Value(Value::new(first)?),
            )),
            LiveControl::Additional(setting) => {
                let value = if control.low_cc().is_some() {
                    (u16::from(first) << 7) | u16::from(bytes.get(1)?.1)
                } else {
                    u16::from(first)
                };
                Some(LiveTarget::Additional(setting, value))
            }
        }
    }

    fn editor_model_selection(&self, id: u32) -> Result<u32, ToneError> {
        let known = pod_parameter_table().catalog.iter().any(|model| {
            Some(model.block.as_str()) == self.parameter.catalog.as_deref() && model.id == id
        });
        let selected = if known && podxt_model_is_installed(id, self.packs) {
            id
        } else if known {
            // The editor substitutes a default before dispatch.
            match self.parameter.key.as_str() {
                "AMP_MODEL" => 0x0002_0000,
                "CAB_MODEL" => 0x0102_0000,
                "STOMP_MODEL" => 0x0205_0000,
                "MOD_MODEL" => 0x0203_0004,
                "DELAY_MODEL" => 0x0202_0002,
                _ => return Err(ToneError::format("Model requires an installed pack")),
            }
        } else {
            return Err(ToneError::format("Model is outside the PODxt Live catalog"));
        };
        Ok(selected)
    }

    pub fn direct_parameter(
        &self,
    ) -> Option<line6_devices::family::podxt::controls::direct_edit::Parameter> {
        use line6_devices::family::podxt::controls::direct_edit::Parameter;

        self.parameter
            .live_encoding
            .as_deref()
            .filter(|encoding| *encoding != "variax-wrapped")?;
        Parameter::from_cc(*self.parameter.live_cc.first()?)
    }

    /// Encode a parameter change using the selected model's editor domain.
    pub fn direct_change(
        &self,
        bits: u32,
    ) -> Option<line6_devices::family::podxt::controls::direct_edit::Change> {
        use line6_devices::family::podxt::controls::direct_edit::Change;

        let bits = if self.parameter.catalog.is_some() {
            self.editor_model_selection(bits).ok()?
        } else {
            self.diagnostic_value(bits)?;
            bits
        };
        let parameter = self.direct_parameter()?;
        let bytes = encode_tone_field(pod_parameter_table(), self.parameter, bits, true)?;
        let value = match bytes.as_slice() {
            [(_, byte)] => u16::from(*byte),
            [(_, high), (_, low)] => (u16::from(*high) << 7) | u16::from(*low),
            _ => return None,
        };
        Some(Change { parameter, value })
    }

    /// Return the value of a recognized editor field, suppressing opaque or
    /// invalid words in imported tones. A model may be known while its pack
    /// is hidden in the current preview.
    pub fn diagnostic_value(&self, bits: u32) -> Option<crate::session_log::PodxtEditValue> {
        use crate::session_log::PodxtEditValue;
        if let Some(block) = &self.parameter.catalog {
            return pod_parameter_table()
                .catalog
                .iter()
                .any(|model| model.block == *block && model.id == bits)
                .then_some(PodxtEditValue::ModelId(bits));
        }
        let definition = self.definition?;
        if !definition.accepts(bits, &self.choices) {
            return None;
        }
        match self.parameter.tone_encoding.as_deref() {
            Some("switch" | "inverted-switch") if bits <= 1 => {
                Some(PodxtEditValue::Switch(bits != 0))
            }
            _ if definition.host_type == HostType::Float32 => {
                Some(PodxtEditValue::Float32(f32::from_bits(bits)))
            }
            _ => Some(PodxtEditValue::Integer(bits)),
        }
    }

    pub fn displayed(&self, bits: u32) -> Option<f64> {
        let definition = self.definition?;
        let format = self.format?;
        if !definition.accepts(bits, &self.choices) {
            return None;
        }
        let [low, high] = definition.host_range;
        let raw = if definition.host_type == HostType::Float32 {
            f32::from_bits(bits)
        } else {
            bits as f32
        };
        if definition.format == "PERCENT" {
            let step = ((raw - low) / (high - low) * 127.0 + 0.5) as i32;
            return Some(f64::from(if step == 40 {
                32
            } else {
                (step as f32 * 100.0 / 127.0 + 0.5) as i32
            }));
        }
        if let Some(points) = format.nine_points_hz {
            let step = (f64::from(raw) * 127.0 + 0.5) as usize;
            if step >= 127 {
                return Some(points[8]);
            }
            let i = step >> 4;
            return Some(points[i] + (points[i + 1] - points[i]) * (step & 15) as f64 / 16.0);
        }
        if let Some([a, b]) = format.normalized_mapping_endpoints {
            let unit = ((f64::from(raw) - f64::from(a)) / f64::from(b - a)).clamp(0.0, 1.0);
            return Some(-24.0 + unit * 48.0);
        }
        match format.display_range {
            Some([min, max]) if [low, high] == [0.0, 1.0] => Some(
                (f64::from(min) + f64::from(raw) * f64::from(max - min))
                    .clamp(f64::from(min), f64::from(max)),
            ),
            _ => Some(f64::from(raw)),
        }
    }

    pub fn display_range(&self) -> Option<[f64; 2]> {
        let def = self.definition?;
        let fmt = self.format?;
        if def.format == "PERCENT" {
            return Some([0.0, 100.0]);
        }
        if let Some(points) = fmt.nine_points_hz {
            return Some([points[0], points[8]]);
        }
        Some(fmt.display_range.unwrap_or(def.host_range).map(f64::from))
    }

    pub fn bits_from_display(&self, shown: f64) -> Option<u32> {
        let def = self.definition?;
        let fmt = self.format?;
        if shown.is_nan() {
            if fmt.nine_points_hz.is_some() {
                return None;
            }
            if def.host_type == HostType::Int {
                // Java's rounded NaN-to-int conversion yields raw zero in
                // the original integer range and simple format translators.
                return Some(0);
            }
            return Some(f32::NAN.to_bits());
        }
        let [min, max] = self.display_range()?;
        // Percent fields use L6ValueRange.DeNormalize. Range and table
        // formats clip in their TranslateFromDisplayedValue methods.
        let shown = if matches!(
            self.parameter.key.as_str(),
            "VOL_PEDAL_MIN"
                | "COMP_GAIN"
                | "COMP_THRESH"
                | "DRIVE"
                | "BASS"
                | "MID"
                | "TREBLE"
                | "PRESENCE"
                | "CHANVOL"
                | "ROOM_LEVEL"
        ) || matches!(
            def.format.as_str(),
            "MODSPEED" | "DELAYTIME" | "POST_EQ_GAIN"
        ) || fmt.nine_points_hz.is_some()
            || (def.format == "PERCENT"
                && matches!(
                    self.parameter.block.as_str(),
                    "stomp" | "mod" | "delay" | "reverb" | "wah" | "volume pedal"
                )) {
            shown.clamp(min, max)
        } else if (min..=max).contains(&shown) {
            shown
        } else {
            return None;
        };
        let unit = ((shown - min) / (max - min)) as f32;
        let result = if def.format == "PERCENT" {
            if def.host_type == HostType::Int {
                return Some((unit * def.host_range[1]).round() as u32);
            }
            unit
        } else if let Some(points) = fmt.nine_points_hz {
            if shown == points[8] {
                1.0
            } else {
                let i = points.windows(2).position(|range| shown <= range[1])?;
                ((i as f64 + (shown - points[i]) / (points[i + 1] - points[i])) / 8.0) as f32
            }
        } else if let Some([a, b]) = fmt.normalized_mapping_endpoints {
            let raw = (f64::from(a) + ((shown - min) / (max - min)) * f64::from(b - a)) as f32;
            (raw * 63.75).trunc() * f32::from_bits(0x3c80_8081)
        } else if let Some([a, b]) = fmt.display_range
            && def.host_range == [0.0, 1.0]
        {
            if shown <= f64::from(a) {
                0.0
            } else if shown >= f64::from(b) {
                1.0
            } else {
                ((shown - f64::from(a)) / f64::from(b - a)) as f32
            }
        } else {
            shown as f32
        };
        Some(result.to_bits())
    }

    pub fn neutral_bits(&self) -> Option<u32> {
        if let Some((bits, _)) = self.choices.first() {
            return Some(*bits);
        }
        let def = self.definition?;
        let [low, high] = self.display_range()?;
        let neutral = match def.format.as_str() {
            "TEMPO" => 120.0,
            "GATE_THRESH" => low,
            _ => 0.0_f64.clamp(low, high),
        };
        self.bits_from_display(neutral)
    }
}

impl Definition {
    fn accepts(&self, bits: u32, choices: &[(u32, Cow<'_, str>)]) -> bool {
        if !choices.is_empty() {
            return choices.iter().any(|(raw, _)| *raw == bits);
        }
        let [min, max] = self.host_range;
        let value = if self.host_type == HostType::Float32 {
            f32::from_bits(bits)
        } else {
            bits as f32
        };
        (min..=max).contains(&value)
    }
}

/// Verified future providers can supply selected-model and companion host words.
pub trait PodModelDefaults {
    fn parameter_bits(&self, model_selector: u32, model_id: u32, parameter: u32) -> Option<u32>;
}

pub struct UnknownPodDefaults;

impl PodModelDefaults for UnknownPodDefaults {
    fn parameter_bits(&self, _: u32, _: u32, _: u32) -> Option<u32> {
        None
    }
}

#[derive(Default)]
pub struct PodModelChange {
    pub default_unknown: Vec<u32>,
    pub affected: Vec<u32>,
    pub preserved: Vec<(u32, u32)>,
}

/// The value and objects created by one original-style parameter read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PodSourceRead {
    pub bits: u32,
    pub created_model: bool,
    pub created_parameter: bool,
}

fn fixed_model_id(slot: u32) -> Option<u32> {
    match slot {
        0x0002_0000 => Some(0x020b_0000), // GetGateModel
        0x0003_0003 => Some(0x020b_0002), // GetAIRModel
        0x0003_0004 => Some(0x020c_0002), // GetEQModel
        0x0005_0000 => Some(0x020b_0001), // GetCompModel
        _ => None,
    }
}

fn source_new_model(slot: u32) -> Option<(u32, bool)> {
    if let Some(id) = fixed_model_id(slot) {
        return Some((id, false));
    }
    match slot {
        0x0003_0000 | 0x0003_0001 => Some((u32::MAX, true)),
        0x0001_0000 => Some((0x3e70_0000, true)),
        0x0002_0001 => Some((0x0207_0000, true)),
        0x0002_0002 => Some((0x0206_0000, false)),
        0x0002_0003..=0x0002_0006 => Some((u32::MAX, false)),
        _ => None,
    }
}

// Projection of the PODxt Live selectors used by
// L6SharcToneParamMap.GetAllParamIDs, in original order.
pub(super) struct NormalizationSpec {
    pub slots: Vec<u32>,
    pub parameter: Option<u32>,
    pub is_float: bool,
    pub enabled: bool,
}

pub(super) fn normalization_spec(index: usize, model_id: Option<u32>) -> Option<NormalizationSpec> {
    let table = pod_parameter_table();
    let row = table
        .parameters
        .iter()
        .filter(|r| r.selector.is_some())
        .nth(index)?;
    if index >= 97 || row.slots.is_empty() {
        return None;
    }
    let definition = match row.definition.as_deref() {
        Some("model-specific") => model_id
            .and_then(|id| table.layout(&row.block, id))
            .and_then(|layout| layout.knobs.get(&row.key))
            .map(String::as_str),
        Some("asset selector") | None => None,
        Some(_)
            if matches!(
                row.key.as_str(),
                "EQ_FREQ5" | "EQ_GAIN5" | "EQ_FREQ6" | "EQ_GAIN6"
            ) =>
        {
            None
        }
        Some(key) if row.bass_cab_ids.contains(&model_id.unwrap_or(0)) => {
            row.bass_cab_definition.as_deref().or(Some(key))
        }
        value => value,
    };
    Some(NormalizationSpec {
        slots: row.slots.clone(),
        parameter: row.parm,
        is_float: definition
            .and_then(|key| table.definitions.get(key))
            .is_some_and(|d| d.host_type == HostType::Float32),
        enabled: row.file_field == Some(FileField::Enable),
    })
}

pub(super) fn normalization_model_default(slot: u32) -> Option<(u32, bool, bool)> {
    let (id, enabled) = source_new_model(slot)?;
    Some((id, enabled, fixed_model_id(slot).is_some()))
}

/// Original Live editor registered controls in first-registration order.
/// The Java HashMap iteration and complete writer order are not assumed.
pub const SOURCE_INITIALIZED_CONTROLS: [&str; 83] = [
    "GATE_ENABLE",
    "WAH_ENABLE",
    "STOMP_ENABLE",
    "AMP_ENABLE",
    "COMP_ENABLE",
    "EQ_ENABLE",
    "MOD_ENABLE",
    "DELAY_ENABLE",
    "REVERB_ENABLE",
    "DELAY_PREPOST",
    "MOD_PREPOST",
    "REVERB_PREPOST",
    "VOL_PEDAL_PREPOST",
    "DI_TO_MODEL",
    "DI_DELAY",
    "DELAY_XOVER",
    "BYPASS_VOL",
    "DRIVE",
    "BASS",
    "MID",
    "TREBLE",
    "PRESENCE",
    "CHANVOL",
    "AMP_MODEL",
    "CAB_MODEL",
    "ROOM_LEVEL",
    "MIC_MODEL",
    "COMP_THRESH",
    "COMP_GAIN",
    "GATE_THRESH",
    "GATE_DECAY",
    "STOMP_PARAM2",
    "STOMP_PARAM3",
    "STOMP_PARAM4",
    "STOMP_PARAM5",
    "STOMP_PARAM6",
    "STOMP_MODEL",
    "MOD_SPEED",
    "MOD_NOTE",
    "MOD_PARAM2",
    "MOD_PARAM3",
    "MOD_PARAM4",
    "MOD_MIX",
    "MOD_MODEL",
    "DELAY_TIME",
    "DELAY_NOTE",
    "DELAY_PARAM2",
    "DELAY_PARAM3",
    "DELAY_PARAM4",
    "DELAY_MIX",
    "DELAY_MODEL",
    "REVERB_PREDELAY",
    "REVERB_DECAY",
    "REVERB_TONE",
    "REVERB_MIX",
    "REVERB_MODEL",
    "EQ_FREQ1",
    "EQ_GAIN1",
    "EQ_FREQ2",
    "EQ_GAIN2",
    "EQ_FREQ3",
    "EQ_GAIN3",
    "EQ_FREQ4",
    "EQ_GAIN4",
    "VARIAX_FAMILY_0_MODEL",
    "VARIAX_FAMILY_1_MODEL",
    "VARIAX_FAMILY_2_MODEL",
    "VARIAX_FAMILY_3_MODEL",
    "VARIAX_FAMILY_4_MODEL",
    "VARIAX_FAMILY_0_PARAM1",
    "VARIAX_FAMILY_1_PARAM1",
    "VARIAX_FAMILY_1_PARAM2",
    "VARIAX_FAMILY_2_PARAM1",
    "VARIAX_FAMILY_2_PARAM2",
    "VARIAX_FAMILY_2_PARAM3",
    "VARIAX_FAMILY_3_PARAM1",
    "VARIAX_FAMILY_4_PARAM1",
    "VOL_PEDAL_MIN",
    "WAH_POSITION",
    "WAH_MODEL",
    "PEDAL_ASSIGN",
    "TWEAK_PARAM",
    "TEMPO",
];

impl PodTone {
    /// Apply one `L6SharcToneParamMap.GetParam`-style read to an in-memory tone.
    /// Missing parameters are stored as integer-zero, as in `L6Model.FindParam`.
    pub fn initialize_source_read(&mut self, key: &str) -> Result<PodSourceRead, ToneError> {
        self.require_live_target()?;
        self.editable_table_tone()?;
        let row = pod_parameter_table()
            .parameter(key)
            .filter(|row| row.selector.is_some() && row.file_field.is_some())
            .ok_or_else(|| ToneError::format("Unknown source parameter"))?;
        let slot = *row
            .slots
            .first()
            .ok_or_else(|| ToneError::format("Source model is unavailable"))?;
        source_new_model(slot).ok_or_else(|| ToneError::format("Source model is unavailable"))?;
        let mut candidate = self.clone();
        let previous = candidate.table_model(&row.slots)?;
        let created_model = previous.is_none();
        let index = match previous {
            Some(index) => index,
            None => candidate.create_table_model(row)?,
        };
        let model = &candidate.models[index];
        if fixed_model_id(model.slot).is_some_and(|expected| expected != model.model_id) {
            return Err(ToneError::format("Unexpected model in a fixed PODxt slot"));
        }
        let mut created_parameter = false;
        let bits = match row.file_field.expect("checked field") {
            FileField::Model => model.model_id,
            FileField::Enable => {
                let range = &candidate.model_minfo_ranges[index];
                u32::from(
                    *candidate
                        .bytes
                        .get(range.start + 11)
                        .filter(|&&flag| range.len() >= 12 && flag <= 1)
                        .ok_or_else(|| ToneError::format("Model flag is missing or opaque"))?,
                )
            }
            FileField::Slot => u32::from(row.slots.get(1) == Some(&model.slot)),
            FileField::Parameter => {
                let position = candidate.find_table_parm(index, row)?;
                if let Some(position) = position {
                    match model.parameters[position] {
                        ModelParameter::Recorded {
                            value: ParameterValue::Int { bits } | ParameterValue::Float { bits },
                            ..
                        } => bits,
                        _ => {
                            return Err(ToneError::format(
                                "Parameter record is ambiguous or opaque",
                            ));
                        }
                    }
                } else {
                    candidate.write_table_bits_inner(row, None, 0, false)?;
                    created_parameter = true;
                    0
                }
            }
        };
        *self = candidate;
        Ok(PodSourceRead {
            bits,
            created_model,
            created_parameter,
        })
    }

    fn table_model(&self, slots: &[u32]) -> Result<Option<usize>, ToneError> {
        let mut found = self
            .models
            .iter()
            .enumerate()
            .filter(|(_, m)| slots.contains(&m.slot));
        let result = found.next().map(|(index, _)| index);
        if found.next().is_some() {
            return Err(ToneError::format("Both routing positions contain a model"));
        }
        Ok(result)
    }

    fn asset_for(&self, block: &str) -> Option<u32> {
        let table = pod_parameter_table();
        let row = table
            .parameters
            .iter()
            .find(|r| r.catalog.as_deref() == Some(block))?;
        let index = self.table_model(&row.slots).ok()??;
        Some(self.models[index].model_id)
    }

    pub fn table_controls(&self, packs: u8) -> Vec<PodControl<'static>> {
        pod_parameter_table()
            .parameters
            .iter()
            .filter_map(|row| self.table_control(row, packs))
            .collect()
    }

    /// Present source-created models and missing parameter values without
    /// changing the source file until an explicit edit.
    pub fn editor_read_controls(&self, packs: u8) -> Vec<PodControl<'static>> {
        pod_parameter_table()
            .parameters
            .iter()
            .filter_map(|row| self.table_control_mode(row, packs, true))
            .collect()
    }

    pub fn editor_control(&self, key: &str, packs: u8) -> Option<PodControl<'static>> {
        self.table_control(pod_parameter_table().parameter(key)?, packs)
    }

    fn table_control(&self, row: &'static PodParameter, packs: u8) -> Option<PodControl<'static>> {
        self.table_control_mode(row, packs, false)
    }

    fn table_control_mode(
        &self,
        row: &'static PodParameter,
        packs: u8,
        initialize: bool,
    ) -> Option<PodControl<'static>> {
        let table = pod_parameter_table();
        // Line 6 Edit 3.06 SetupBottomPanel puts the linked controls and
        // the physical Amp/Comp footswitch assignment in the Live panel.
        let available = if row.key == "FXLOOP_ENABLE" {
            self.sharc_layout() == SharcLayout::Pro
        } else {
            matches!(
                row.availability.as_deref(),
                Some("Live" | "bass-model only")
            )
        };
        if row.file_field.is_none()
            || (row.block == "Variax link" || row.key == "AMP_SW_MODE")
                && self.sharc_layout() != SharcLayout::Live
            || !available
            || !row.applicable_amp_ids.is_empty()
                && !self
                    .asset_for("amp")
                    .is_some_and(|id| row.applicable_amp_ids.contains(&id))
        {
            return None;
        }
        let model_index = self.table_model(&row.slots).ok()?;
        let source_model = (initialize
            && self.device_id == PODXT_LIVE_TONE_ID
            && self.device_version >= PODXT_LIVE_HOST_MIN_VERSION)
            .then(|| source_new_model(*row.slots.first()?))
            .flatten();
        let model = model_index
            .map(|i| self.models[i].model_id)
            .or_else(|| source_model.map(|(id, _)| id));
        let selected = match row.definition.as_deref()? {
            "asset selector" => None,
            "model-specific" => {
                let layout = table.layout(&row.block, model?)?;
                Some(layout.knobs.get(&row.key)?.as_str())
            }
            key if row.bass_cab_ids.contains(&model.unwrap_or(0)) => {
                row.bass_cab_definition.as_deref().or(Some(key))
            }
            key => Some(key),
        };
        let definition = selected.and_then(|key| table.definitions.get(key));
        let format = definition
            .and_then(|definition| table.formats.get(&definition.format))
            .map(|format| {
                format
                    .alias
                    .as_deref()
                    .map_or(format, |alias| &table.formats[alias])
            });
        let mut bits = self.read_table_bits(row, definition).ok()?;
        let mut source_initialized = false;
        if initialize && bits.is_none() && source_model.is_some() {
            bits = match row.file_field {
                Some(FileField::Parameter) => Some(0),
                Some(FileField::Model) if model_index.is_none() => model,
                Some(FileField::Enable) if model_index.is_none() => {
                    source_model.map(|(_, enabled)| u32::from(enabled))
                }
                Some(FileField::Slot) if model_index.is_none() => Some(0),
                _ => None,
            };
            source_initialized = bits.is_some();
        }
        let choices = if let Some(block) = &row.catalog {
            let mut choices: Vec<_> = table
                .catalog
                .iter()
                .filter(|choice| choice.block == *block)
                .map(|choice| {
                    (
                        choice.id,
                        Cow::Borrowed(table.model_name(choice.id).expect("catalog label")),
                    )
                })
                .collect();
            choices.sort_by_key(|(id, _)| !podxt_model_is_installed(*id, packs));
            choices
        } else if row.key == "TWEAK_PARAM" {
            self.tweak_choices()
        } else {
            format
                .into_iter()
                .flat_map(|format| &format.choices)
                .map(|choice| match choice {
                    Choice::Integer((raw, label)) | Choice::Association((_, label, raw)) => {
                        (*raw, Cow::Borrowed(label.as_str()))
                    }
                })
                .collect()
        };
        Some(PodControl {
            parameter: row,
            definition,
            format,
            bits,
            source_initialized,
            choices,
            packs,
        })
    }

    fn tweak_choices(&self) -> Vec<(u32, Cow<'static, str>)> {
        let table = pod_parameter_table();
        table
            .tweak_targets
            .ordinals
            .iter()
            .enumerate()
            .filter_map(|(ordinal, target)| {
                let selector = match target {
                    TweakTarget::Fixed([selector]) | TweakTarget::Selector(selector) => *selector,
                    TweakTarget::Layout { block, knob } => {
                        let id = self.asset_for(block)?;
                        let layout = table.layout(block, id)?;
                        u32::try_from(*layout.editor_tweak_order.get(*knob)?).ok()?
                    }
                };
                let row = table
                    .parameters
                    .iter()
                    .find(|row| row.selector == Some(selector))?;
                let control = self.table_control(row, 0)?;
                let name = control.label();
                let label = match row.block.as_str() {
                    "stomp" => format!("Stomp {name}"),
                    "mod" => format!("Mod {name}"),
                    "delay" => format!("Delay {name}"),
                    "reverb" => format!("Reverb {name}"),
                    _ => name.to_owned(),
                };
                Some((ordinal as u32, Cow::Owned(label)))
            })
            .collect()
    }

    fn read_table_bits(
        &self,
        row: &PodParameter,
        definition: Option<&Definition>,
    ) -> Result<Option<u32>, ToneError> {
        let Some(index) = self.table_model(&row.slots)? else {
            return Ok(None);
        };
        let model = &self.models[index];
        if fixed_model_id(model.slot).is_some_and(|expected| model.model_id != expected) {
            return Err(ToneError::format("Unexpected model in a fixed PODxt slot"));
        }
        Ok(match row.file_field {
            Some(FileField::Model) => Some(model.model_id),
            Some(FileField::Slot) => Some(u32::from(model.slot == row.slots[1])),
            Some(FileField::Enable) => {
                let range = &self.model_minfo_ranges[index];
                let flag = *self
                    .bytes
                    .get(range.start + 11)
                    .filter(|&&value| range.len() >= 12 && value <= 1)
                    .ok_or_else(|| ToneError::format("Model flag is missing or opaque"))?;
                Some(u32::from(flag))
            }
            Some(FileField::Parameter) => {
                let Some(position) = self.find_table_parm(index, row)? else {
                    return Ok(None);
                };
                let ModelParameter::Recorded { value, .. } = model.parameters[position] else {
                    unreachable!("PARM type checked");
                };
                let host_type = definition.expect("PARM definition").host_type;
                match (host_type, value) {
                    (HostType::Float32, ParameterValue::Float { bits })
                    | (HostType::Int, ParameterValue::Int { bits }) => Some(bits),
                    // FindParam creates an integer zero even for a float
                    // definition; GetParam reads its raw bits unchanged.
                    (HostType::Float32, ParameterValue::Int { bits: 0 }) => Some(0),
                    _ => {
                        return Err(ToneError::format(
                            "Parameter record has an unexpected value type",
                        ));
                    }
                }
            }
            None => None,
        })
    }

    fn find_table_parm(
        &self,
        index: usize,
        row: &PodParameter,
    ) -> Result<Option<usize>, ToneError> {
        let id = row.parm.expect("PARM id");
        let mut found = None;
        for (position, (param, hint)) in self.models[index]
            .parameters
            .iter()
            .zip(&self.opaque_parameter_id_hints[index])
            .enumerate()
        {
            if hint.is_some_and(|candidate| candidate != id) {
                continue;
            }
            if row.key == "MIC_MODEL" {
                match param {
                    ModelParameter::Recorded {
                        id: observed,
                        value: ParameterValue::Int { .. } | ParameterValue::Float { .. },
                        ..
                    } if *observed == id => {
                        // L6Model.FindParam scans backward and returns the last
                        // matching record. Keep earlier duplicates byte intact.
                        found = Some(position);
                        continue;
                    }
                    _ => return Err(ToneError::format("Parameter record is ambiguous or opaque")),
                }
            }
            match param {
                ModelParameter::Recorded {
                    prefix: 0x3f,
                    value: ParameterValue::Int { .. } | ParameterValue::Float { .. },
                    ..
                } if found.is_none() => found = Some(position),
                _ => return Err(ToneError::format("Parameter record is ambiguous or opaque")),
            }
        }
        Ok(found)
    }

    fn editable_table_tone(&self) -> Result<(), ToneError> {
        if self.device_version < PODXT_LIVE_HOST_MIN_VERSION {
            return Err(ToneError::format(
                "This tone predates the Line 6 Edit 3.00 host profile",
            ));
        }
        Ok(())
    }

    fn patch_chunk(&self) -> Result<preset::Chunk, ToneError> {
        preset::chunks(&self.bytes, 12..self.bytes.len())
            .map_err(ToneError::format)?
            .into_iter()
            .find(|chunk| preset::container(&self.bytes, chunk, b"PATC"))
            .ok_or_else(|| ToneError::format("Missing PATC container"))
    }

    fn create_table_model(&mut self, row: &PodParameter) -> Result<usize, ToneError> {
        let slot = row.slots[0];
        let (id, enabled) = source_new_model(slot)
            .ok_or_else(|| ToneError::format("No model is selected for this block"))?;
        let mut minf = Vec::from(id.to_be_bytes());
        minf.extend_from_slice(&slot.to_be_bytes());
        minf.extend_from_slice(&[0, 0, 0, u8::from(enabled)]);
        let mut data = b"MODL".to_vec();
        data.extend(iff_chunk(b"MINF", &minf));
        let patch = self.patch_chunk()?;
        let mut next = self.bytes.clone();
        splice_iff(
            &mut next,
            patch.data.end..patch.data.end,
            iff_chunk(b"LIST", &data),
            &[4, patch.data.start - 4],
        )?;
        *self = Self::parse(next)?;
        self.table_model(&row.slots)?
            .ok_or_else(|| ToneError::format("Model creation failed"))
    }

    fn write_table_bits(
        &mut self,
        row: &PodParameter,
        definition: Option<&Definition>,
        bits: u32,
    ) -> Result<(), ToneError> {
        self.write_table_bits_inner(row, definition, bits, false)
    }

    fn write_table_bits_inner(
        &mut self,
        row: &PodParameter,
        definition: Option<&Definition>,
        bits: u32,
        retype: bool,
    ) -> Result<(), ToneError> {
        let index = match self.table_model(&row.slots)? {
            Some(index) => index,
            None => self.create_table_model(row)?,
        };
        let minf = self.model_minfo_ranges[index].clone();
        let model_span = self.model_chunk_ranges[index].clone();
        let mut next = self.bytes.clone();
        match row.file_field {
            Some(FileField::Model) => {
                next[minf.start..minf.start + 4].copy_from_slice(&bits.to_be_bytes())
            }
            Some(FileField::Slot) => {
                next[minf.start + 4..minf.start + 8]
                    .copy_from_slice(&row.slots[bits as usize].to_be_bytes());
            }
            Some(FileField::Enable) if minf.len() >= 12 && next[minf.start + 11] <= 1 => {
                next[minf.start + 11] = bits as u8;
            }
            Some(FileField::Parameter) => {
                let id = row.parm.expect("PARM id");
                let is_float =
                    definition.is_some_and(|definition| definition.host_type == HostType::Float32);
                if let Some(position) = self.find_table_parm(index, row)? {
                    let ModelParameter::Recorded { value, .. } =
                        self.models[index].parameters[position]
                    else {
                        unreachable!()
                    };
                    let source_zero = is_float && matches!(value, ParameterValue::Int { bits: 0 });
                    if !retype
                        && !source_zero
                        && is_float != matches!(value, ParameterValue::Float { .. })
                    {
                        return Err(ToneError::format(
                            "Parameter record has an unexpected value type",
                        ));
                    }
                    let offset =
                        self.parameter_value_offsets[index][position].expect("recorded PARM");
                    if retype || source_zero {
                        next[offset - 4..offset]
                            .copy_from_slice(&u32::from(is_float).to_be_bytes());
                    }
                    next[offset..offset + 4].copy_from_slice(&bits.to_be_bytes());
                } else {
                    let mut data = Vec::from((0x3f00_0000 | id).to_be_bytes());
                    data.extend_from_slice(&u32::from(is_float).to_be_bytes());
                    data.extend_from_slice(&bits.to_be_bytes());
                    let patch = self.patch_chunk()?;
                    let end =
                        model_span.start + 8 + preset::word(&next, model_span.start + 4) as usize;
                    splice_iff(
                        &mut next,
                        end..end,
                        iff_chunk(b"PARM", &data),
                        &[4, patch.data.start - 4, model_span.start + 4],
                    )?;
                }
            }
            _ => return Err(ToneError::format("Field is unavailable for editing")),
        }
        *self = Self::parse(next)?;
        Ok(())
    }

    /// Edit a single control and its NOTE/tempo companions as one transaction.
    pub fn set_table_parameter(&mut self, key: &str, bits: u32) -> Result<(), ToneError> {
        self.editable_table_tone()?;
        let row = pod_parameter_table()
            .parameter(key)
            .ok_or_else(|| ToneError::format("Unrecognized PODxt parameter"))?;
        let control = self
            .table_control(row, 0)
            .ok_or_else(|| ToneError::format("Parameter is unavailable in this model or file"))?;
        let definition = control
            .definition
            .ok_or_else(|| ToneError::format("Use model selection to edit an asset ID"))?;
        let source_float_nan = definition.host_type == HostType::Float32
            && f32::from_bits(bits).is_nan()
            && control
                .format
                .is_some_and(|format| format.nine_points_hz.is_none());
        if !source_float_nan && !definition.accepts(bits, &control.choices)
            || key == "TWEAK_PARAM" && control.choices.is_empty()
        {
            return Err(ToneError::format("Value is outside the editor domain"));
        }
        let mut candidate = self.clone();
        candidate.write_table_bits(row, Some(definition), bits)?;
        match row.key.as_str() {
            "MOD_NOTE" | "DELAY_NOTE" | "TEMPO" => candidate.update_table_sync()?,
            "MOD_SPEED" | "DELAY_TIME" => {
                let note = if row.key == "MOD_SPEED" {
                    "MOD_NOTE"
                } else {
                    "DELAY_NOTE"
                };
                let table = pod_parameter_table();
                let note_row = table.parameter(note).unwrap();
                let stored = candidate.read_sync_bits(note)?.unwrap_or(0);
                if stored as usize > table.note_sync.ordinal_1_to_13.len() {
                    return Err(ToneError::format(
                        "Stored NOTE is outside the supported choices",
                    ));
                }
                if stored != 0 {
                    let note_control = candidate
                        .table_control(note_row, 0)
                        .ok_or_else(|| ToneError::format("Cannot clear the stored NOTE"))?;
                    candidate.write_table_bits(note_row, note_control.definition, 0)?;
                }
            }
            _ => {}
        }
        *self = candidate;
        Ok(())
    }

    fn read_sync_bits(&self, key: &str) -> Result<Option<u32>, ToneError> {
        let table = pod_parameter_table();
        let row = table.parameter(key).expect("sync field");
        let definition = row
            .definition
            .as_ref()
            .and_then(|key| table.definitions.get(key));
        self.read_table_bits(row, definition)
    }

    fn update_table_sync(&mut self) -> Result<(), ToneError> {
        let table = pod_parameter_table();
        let tempo = self.read_sync_bits("TEMPO")?.map_or(120.0, f32::from_bits);
        for (note, scalar) in [("MOD_NOTE", "MOD_SPEED"), ("DELAY_NOTE", "DELAY_TIME")] {
            let raw = self.read_sync_bits(note)?.unwrap_or(0);
            if raw == 0 {
                continue;
            }
            if !tempo.is_finite() || !(30.0..=240.0).contains(&tempo) {
                return Err(ToneError::format("Stored tempo is outside 30–240 BPM"));
            }
            let multiplier = table
                .note_sync
                .ordinal_1_to_13
                .get(raw as usize - 1)
                .ok_or_else(|| ToneError::format("Stored NOTE is outside the supported choices"))?;
            let q = multiplier * 4.0;
            let rate = if scalar == "MOD_SPEED" {
                (tempo / (q * 60.0)).clamp(0.1, 15.0)
            } else {
                (q / tempo * 1000.0 * 60.0).clamp(20.0, 2000.0)
            };
            let row = table.parameter(scalar).unwrap();
            let control = self
                .table_control(row, 0)
                .ok_or_else(|| ToneError::format("Synchronized rate is unavailable"))?;
            let bits = control
                .bits_from_display(f64::from(rate))
                .ok_or_else(|| ToneError::format("Synchronized rate is out of range"))?;
            self.write_table_bits(row, control.definition, bits)?;
        }
        Ok(())
    }

    /// Change the model ID in a disconnected editor, preserving its stored PARMs.
    /// The connected editor can obtain model defaults from its edit-buffer merge.
    pub fn select_editor_model(
        &mut self,
        key: &str,
        id: u32,
        packs: u8,
    ) -> Result<PodModelChange, ToneError> {
        self.editable_table_tone()?;
        let row = pod_parameter_table()
            .parameter(key)
            .filter(|row| row.catalog.is_some())
            .ok_or_else(|| ToneError::format("Unknown model selector"))?;
        let control = self
            .table_control(row, packs)
            .ok_or_else(|| ToneError::format("Model selector is unavailable"))?;
        let selected = control.editor_model_selection(id)?;
        if control.bits == Some(selected) {
            return Ok(PodModelChange::default());
        }
        self.write_table_bits(row, None, selected)?;
        Ok(PodModelChange {
            affected: row.selector.into_iter().collect(),
            ..Default::default()
        })
    }

    pub(in crate::families::podxt) fn replace_uninstalled_model(
        &mut self,
        selector: &str,
        fallback: u32,
        enable: Option<&str>,
    ) -> Result<(), ToneError> {
        let table = pod_parameter_table();
        let row = table.parameter(selector).expect("known model selector");
        self.write_table_bits(row, None, fallback)?;
        if let Some(enable) = enable {
            let row = table.parameter(enable).expect("known model enable");
            self.write_table_bits(row, None, 0)?;
        }
        Ok(())
    }

    /// Change a named model. Values shared by meaning follow the new layout,
    /// even when the old and new models place them at different knob positions.
    pub fn set_table_model(
        &mut self,
        key: &str,
        id: u32,
        packs: u8,
        amp_defaults: bool,
        source: &impl PodModelDefaults,
    ) -> Result<PodModelChange, ToneError> {
        self.editable_table_tone()?;
        let table = pod_parameter_table();
        let row = table
            .parameter(key)
            .filter(|r| r.catalog.is_some())
            .ok_or_else(|| ToneError::format("Unknown model selector"))?;
        let control = self
            .table_control(row, packs)
            .ok_or_else(|| ToneError::format("Model selector is unavailable"))?;
        if !control.choices.iter().any(|(choice, _)| id == *choice)
            || !podxt_model_is_installed(id, packs)
        {
            return Err(ToneError::format(
                "Model is outside the catalog or requires an installed pack",
            ));
        }
        let mut result = PodModelChange::default();
        if control.bits == Some(id) {
            return Ok(result);
        }
        let selector = row.selector.unwrap();
        let old_layout = control.bits.and_then(|old| table.layout(&row.block, old));
        let new_layout = table.layout(&row.block, id);
        let mut candidate = self.clone();
        candidate.write_table_bits(row, None, id)?;
        let use_defaults = key != "AMP_MODEL" || amp_defaults;
        if use_defaults {
            // Companion model IDs are installed before interpreting any companion
            // parameter, for example the microphone definition of a new cab.
            let mut companion_slots = Vec::new();
            for param in table.parameters.iter().filter(|param| {
                param.file_field == Some(FileField::Model) && param.selector != Some(selector)
            }) {
                let Some(companion) = source.parameter_bits(selector, id, param.selector.unwrap())
                else {
                    continue;
                };
                let choices = candidate
                    .table_control(param, packs)
                    .ok_or_else(|| ToneError::format("Companion model selector is unavailable"))?;
                if !choices.choices.iter().any(|(model, _)| *model == companion)
                    || !podxt_model_is_installed(companion, packs)
                {
                    return Err(ToneError::format(
                        "Companion model is unknown or requires an installed pack",
                    ));
                }
                if choices.bits != Some(companion) {
                    candidate.write_table_bits(param, None, companion)?;
                    companion_slots.push(param.slots[0]);
                }
            }
            // Preflight fields through the original tone before changing offsets.
            let mut edits = Vec::new();
            for param in &table.parameters {
                let Some(parm_selector) = param.selector else {
                    continue;
                };
                if !matches!(
                    param.file_field,
                    Some(FileField::Parameter | FileField::Enable | FileField::Slot)
                ) {
                    continue;
                }
                let supplied = source.parameter_bits(selector, id, parm_selector);
                let new_knob = new_layout.and_then(|layout| layout.knobs.get(&param.key));
                let old_knob = old_layout.and_then(|layout| layout.knobs.get(&param.key));
                let same_slot = param.slots == row.slots;
                let newly_applicable = key == "AMP_MODEL"
                    && param.applicable_amp_ids.contains(&id)
                    && !control
                        .bits
                        .is_some_and(|old| param.applicable_amp_ids.contains(&old));
                let companion_model_changed = companion_slots.contains(&param.slots[0]);
                if supplied.is_none() && !same_slot && !newly_applicable && !companion_model_changed
                {
                    continue;
                }
                if new_knob.is_none() && old_knob.is_some() {
                    // Known inactive knob positions can be cleared. Keep every
                    // opaque or unrecognized record elsewhere byte for byte.
                    let before = self.table_control(param, packs).ok_or_else(|| {
                        ToneError::format("Cannot reset the previous model layout")
                    })?;
                    if before.bits.is_some() {
                        edits.push((param, before.definition, before.neutral_bits().unwrap()));
                    }
                    result.affected.push(parm_selector);
                    continue;
                }
                let Some(after) = candidate.table_control(param, packs) else {
                    if supplied.is_some() || new_knob.is_some() {
                        return Err(ToneError::format("Target model parameter is unavailable"));
                    }
                    continue;
                };
                let definition = after.definition.expect("non-model control definition");
                if let Some(value) = supplied {
                    if !definition.accepts(value, &after.choices) {
                        return Err(ToneError::format(
                            "Default provider supplied a value outside the model domain",
                        ));
                    }
                    edits.push((param, Some(definition), value));
                    result.affected.push(parm_selector);
                    continue;
                }
                if new_knob.is_none() {
                    let definition_changed = self
                        .table_control(param, packs)
                        .and_then(|old| old.definition)
                        .is_some_and(|old| !std::ptr::eq(old, definition));
                    if param.file_field == Some(FileField::Parameter)
                        && (after.bits.is_none() || definition_changed || newly_applicable)
                    {
                        edits.push((param, Some(definition), after.neutral_bits().unwrap()));
                        result.affected.push(parm_selector);
                        result.default_unknown.push(parm_selector);
                    }
                    continue;
                }
                let shared = old_layout.and_then(|layout| {
                    let mut entries = layout
                        .knobs
                        .iter()
                        .filter(|(_, def)| Some(*def) == new_knob);
                    let (key, _) = entries.next()?;
                    entries.next().is_none().then_some(key)
                });
                let old_control = shared
                    .and_then(|name| table.parameter(name))
                    .and_then(|other| self.table_control(other, packs));
                if shared.is_some() && old_control.is_none() {
                    return Err(ToneError::format("Shared parameter is opaque or ambiguous"));
                }
                result.affected.push(parm_selector);
                let value = old_control.and_then(|control| {
                    let bits = control.bits?;
                    result
                        .preserved
                        .push((control.parameter.selector.unwrap(), parm_selector));
                    Some(bits)
                });
                if value.is_none() {
                    result.default_unknown.push(parm_selector);
                }
                edits.push((
                    param,
                    Some(definition),
                    value.unwrap_or_else(|| after.neutral_bits().unwrap()),
                ));
            }
            for (param, definition, value) in edits {
                candidate.write_table_bits(param, definition, value)?;
            }
        }
        *self = candidate;
        Ok(result)
    }

    /// Project one editor control onto its reference 160-byte tone fields.
    /// This describes encoding only and never opens a MIDI transport.
    pub fn table_tone_field(&self, key: &str) -> Option<Vec<(usize, u8)>> {
        let table = pod_parameter_table();
        let row = table.parameter(key)?;
        let bits = self.table_control(row, 15)?.bits?;
        encode_tone_field(table, row, bits, false)
    }
}

fn encode_tone_field(
    table: &PodParameterTable,
    row: &PodParameter,
    bits: u32,
    live: bool,
) -> Option<Vec<(usize, u8)>> {
    let value = f32::from_bits(bits);
    let split = |raw: u16| vec![(raw >> 7) as u8, (raw & 127) as u8];
    let encoding = if live {
        row.live_encoding.as_deref()?
    } else {
        row.tone_encoding.as_deref()?
    };
    let bytes = match encoding {
        "model-index" => vec![
            table
                .catalog
                .iter()
                .find(|m| Some(m.block.as_str()) == row.catalog.as_deref() && m.id == bits)?
                .index,
        ],
        "switch" => vec![if bits != 0 { 127 } else { 0 }],
        "inverted-switch" => vec![if bits != 0 { 0 } else { 127 }],
        "integer" => vec![bits.min(127) as u8],
        "float7-nearest" => vec![((value * 127.0 + 0.5) as i32).clamp(0, 127) as u8],
        "float14-nearest" => split(((value * 16383.0).round() as u16).min(16383)),
        "float14-truncate" => split(((value * 16383.0) as u16).min(16383)),
        "gate-db" => vec![(-value).clamp(0.0, 96.0) as u8],
        "gate-db-ranged" => {
            vec![((((value + 96.0) / 96.0) * -96.0 + 96.0) as i32).clamp(0, 127) as u8]
        }
        "tempo-tenths" => split(((value * 10.0) as u16).min(16383)),
        "pedal-assignment" => vec![*[0u8, 64, 127].get(bits as usize)?],
        "constant-127" => vec![127],
        _ => return None,
    };
    Some(row.tone_offsets.iter().copied().zip(bytes).collect())
}
