use line6_devices::family::variax::BANKS;
use serde::Serialize;
use std::path::Path;

use crate::{
    bundle::BundleFile,
    edit::{BODY, Domain, PICKUP1, PICKUP2, WIRING, domain, is_acoustic},
    factory_reference::FactoryReference,
    firmware::MAX_CONTAINER_BYTES,
    preset::PresetFile,
    session_log::Inspector,
    variax_models::ModelArt,
};

pub const FIRST_MODEL_BANK: usize = 1;
pub const LAST_MODEL_BANK: usize = BANKS.len() - 2;

impl Inspector {
    pub fn slots(self) -> &'static [u32] {
        match self {
            Self::Body => &[BODY],
            Self::Pickups => &[PICKUP1, PICKUP2],
            Self::Controls => &[WIRING],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Pickups => "pickups",
            Self::Controls => "controls",
        }
    }

    pub fn acoustic_notice(self) -> Option<&'static str> {
        match self {
            Self::Body => None,
            Self::Pickups => {
                Some("Pickup models are not available when using an acoustic body model.")
            }
            Self::Controls => Some(
                "Electrical controls are unavailable for this body. Tone changes the modeled microphone position.",
            ),
        }
    }
}

pub fn model_name(catalog: &[ModelArt], id: u32) -> Option<&str> {
    catalog
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.name.as_str())
}

pub const PICKUP_FIELDS: [(u32, &str); 3] = [
    (0x200000, "Position"),
    (0x200001, "Angle"),
    (0x200003, "Level"),
];
pub const PICKUP_PHASE: &str = "Reverse pickup 2 phase";
pub const PICKUP_SERIES: &str = "Wire pickups in series";
pub const SAVE_TONE_POSITION: &str = "Save tone-knob position";

fn parameter_label(slot: u32, parameter: u32, body: Option<u32>) -> Option<&'static str> {
    match (slot, parameter) {
        (PICKUP2, 0x200002) => Some(PICKUP_PHASE),
        (PICKUP2, 0x200004) => Some(PICKUP_SERIES),
        (PICKUP1 | PICKUP2, _) => PICKUP_FIELDS
            .iter()
            .find_map(|&(id, label)| (id == parameter).then_some(label)),
        (WIRING, 0x200000) => Some("Volume resistance"),
        (WIRING, 0x200001) => Some("Volume taper"),
        (WIRING, 0x200002) => Some("Tone resistance"),
        (WIRING, 0x200003) => Some("Tone capacitance"),
        (WIRING, 0x200004) if body == Some(0x03100018) => Some("Drone control position"),
        (WIRING, 0x200004) => Some("Tone position"),
        (WIRING, 0x200005) => Some(SAVE_TONE_POSITION),
        _ => None,
    }
}

fn parameter_unit(slot: u32, parameter: u32) -> Option<&'static str> {
    match (slot, parameter, domain(slot, parameter)) {
        (_, _, Some(Domain::Float { unit, .. })) => Some(unit),
        (WIRING, 0x200000 | 0x200002, _) => Some("kΩ"),
        (WIRING, 0x200003, _) => Some("µF"),
        _ => None,
    }
}

#[derive(Serialize)]
pub struct InspectorView<'a> {
    pub panel: &'static str,
    pub preset: &'a str,
    pub unavailable: Option<String>,
    pub models: Vec<InspectorModel<'a>>,
}

#[derive(Serialize)]
pub struct InspectorModel<'a> {
    pub slot: u32,
    pub id: u32,
    pub name: &'a str,
    pub enabled: bool,
    pub parameters: Vec<InspectorParameter>,
}

#[derive(Serialize)]
pub struct InspectorParameter {
    pub id: u32,
    pub label: Option<&'static str>,
    pub unit: Option<&'static str>,
    pub bits: u32,
    pub value_type: u32,
    pub value: String,
}

impl<'a> InspectorView<'a> {
    pub fn new(panel: Inspector, preset: &'a PresetFile, catalog: &'a [ModelArt]) -> Self {
        let slots = panel.slots();
        let body = preset.model(BODY).map(|body| body.id);
        let unavailable = body
            .filter(|&body| is_acoustic(body))
            .and_then(|_| panel.acoustic_notice())
            .map(str::to_owned)
            .or_else(|| preset.edit_availability(slots[0], None).err());
        let models = slots
            .iter()
            .filter_map(|&slot| preset.model(slot))
            .map(|model| InspectorModel {
                slot: model.slot,
                id: model.id,
                name: if model.slot == WIRING {
                    "Wiring"
                } else {
                    model_name(catalog, model.id).unwrap_or("Unknown model")
                },
                enabled: model.enabled,
                parameters: model
                    .parameters
                    .iter()
                    .map(|parameter| InspectorParameter {
                        id: parameter.id,
                        label: parameter_label(model.slot, parameter.id, body),
                        unit: parameter_unit(model.slot, parameter.id),
                        bits: parameter.bits,
                        value_type: parameter.value_type,
                        value: match parameter.value_type {
                            0 => (parameter.bits as i32).to_string(),
                            1 => f32::from_bits(parameter.bits).to_string(),
                            _ => format!("0x{:08x}", parameter.bits),
                        },
                    })
                    .collect(),
            })
            .collect();
        Self {
            panel: panel.label(),
            preset: preset.name(),
            unavailable,
            models,
        }
    }
}

pub fn factory_bundle(path: &Path) -> Result<BundleFile, String> {
    let bytes = factory_archive_bytes(path)?;
    factory_bundle_from_bytes(&bytes)
}

pub fn factory_archive_bytes(path: &Path) -> Result<Vec<u8>, String> {
    crate::open_candidate(path, MAX_CONTAINER_BYTES as u64)
}

pub fn factory_bundle_from_bytes(bytes: &[u8]) -> Result<BundleFile, String> {
    let reference = FactoryReference::parse(bytes)
        .map_err(|error| format!("Could not open Variax factory presets: {error}"))?;
    BundleFile::from_variax_factory(&reference)
}

/// Factory reference fields in a Workbench CLI JSON report.
#[derive(Serialize)]
pub struct FactoryBankView<'a> {
    pub bank: usize,
    pub name: &'a str,
    pub positions: &'a [String],
}

pub type PositionLabels = Vec<Vec<String>>;

pub fn position_labels(
    bundle: &BundleFile,
    catalog: &[ModelArt],
) -> Result<PositionLabels, String> {
    // The #240 factory bundle has already reversed the five flash slots
    // in each bank into physical selector order (bridge to neck).
    let banks = bundle
        .banks()
        .get(FIRST_MODEL_BANK..=LAST_MODEL_BANK)
        .ok_or("The factory reference does not have all model banks.")?;
    Ok(banks
        .iter()
        .map(|bank| {
            bank.presets()
                .iter()
                .map(|preset| model_label(preset, catalog))
                .collect()
        })
        .collect())
}

fn model_label(preset: &PresetFile, catalog: &[ModelArt]) -> String {
    let name = |id, kind, unknown| {
        catalog
            .iter()
            .find(|entry| entry.id == id && entry.kind == kind)
            .map_or(unknown, |entry| entry.name.as_str())
    };
    let body = preset.model(BODY);
    let body_name = body.map_or("Unknown body", |model| {
        name(model.id, "body", "Unknown body")
    });
    let mut label = body_name.to_owned();
    if !body.is_some_and(|model| is_acoustic(model.id)) {
        for pickup in [PICKUP1, PICKUP2]
            .into_iter()
            .filter_map(|slot| preset.model(slot).filter(|model| model.enabled))
        {
            label.push_str(" · ");
            label.push_str(name(pickup.id, "pickup", "Unknown pickup"));
        }
    }
    label
}

pub const VOLUME_TAPERS: [(i32, &str); 2] = [(0, "Linear"), (1, "Audio")];
pub const RESISTANCE_CHOICES: [(f32, &str); 7] = [
    (25.0, "25k Ω"),
    (50.0, "50k Ω"),
    (100.0, "100k Ω"),
    (250.0, "250k Ω"),
    (470.0, "470k Ω"),
    (500.0, "500k Ω"),
    (1000.0, "1M Ω"),
];
pub const CAPACITANCE_CHOICES: [(f32, &str); 8] = [
    (-0.047, "Bypass tone (47 nF)"),
    (0.0011, "1.1 nF"),
    (0.0022, "2.2 nF"),
    (0.0047, "4.7 nF"),
    (0.011, "11 nF"),
    (0.022, "22 nF"),
    (0.047, "47 nF"),
    (0.1, "0.1 µF"),
];

pub fn bank_titles(banks: &[crate::bundle::Bank]) -> impl Iterator<Item = String> + '_ {
    use std::collections::HashSet;

    let mut names = HashSet::new();
    let repeated_names: HashSet<_> = banks
        .iter()
        .map(|bank| bank.name.as_str())
        .filter(|name| !names.insert(*name))
        .collect();
    banks.iter().enumerate().map(move |(index, bank)| {
        if bank.name.is_empty() {
            format!("Bank {}", index + 1)
        } else if repeated_names.contains(bank.name.as_str()) {
            format!("{} ({})", bank.name, index + 1)
        } else {
            bank.name.clone()
        }
    })
}

pub fn placement_label(
    bank: &crate::bundle::Bank,
    slot: usize,
    preset: &crate::preset::PresetFile,
) -> String {
    format!("{} · {} {}", bank.name, slot + 1, preset.name())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variax_models::load_catalog;

    #[test]
    fn factory_selector_omits_disabled_and_acoustic_pickups() {
        let catalog = load_catalog();
        let mut preset = PresetFile::default_legacy_model().unwrap();
        assert_eq!(
            model_label(&preset, &catalog),
            "Spank · Spank Single Coil Bridge"
        );
        let acoustic = catalog
            .iter()
            .find(|entry| entry.kind == "body" && is_acoustic(entry.id))
            .unwrap();
        preset.select_model(BODY, acoustic.id).unwrap();
        assert_eq!(model_label(&preset, &catalog), acoustic.name);
    }
}
