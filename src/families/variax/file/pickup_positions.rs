//! Standard Variax pickup positions from built-in or supplied body definitions.
use crate::{
    body::{BODY_DEFINITION_BYTES, BodyDefinition},
    edit::{BODY, PICKUP1, PICKUP2, model_allowed},
    host::ModelLibrary,
    preset::PresetFile,
};
use std::path::Path;

fn resource(body: u32) -> Option<&'static str> {
    // Workbench 1.75 coefeng/data/definitions.xml, in asset-ID order.
    const FILES: [&str; 28] = [
        "tele_custom.bin",
        "tele.bin",
        "tele_thinline.bin",
        "strat.bin",
        "lespaul.bin",
        "lespaul_goldtop.bin",
        "lespaul_custom.bin",
        "lespaul_junior.bin",
        "lespaul_special.bin",
        "firebird.bin",
        "gretsch_6120.bin",
        "gretsch_duojet.bin",
        "rick_6.bin",
        "rick_12.bin",
        "es335.bin",
        "casino.bin",
        "es175.bin",
        "super400.bin",
        "martin_d28.bin",
        "martin_d12_28.bin",
        "martin_018.bin",
        "guild_f212.bin",
        "gibson_j200.bin",
        "dobro.bin",
        "sitar.bin",
        "danelectro.bin",
        "banjo.bin",
        "tricone.bin",
    ];
    FILES.get(body.checked_sub(0x0310_0000)? as usize).copied()
}

#[derive(Clone, Copy)]
pub struct Position {
    pub label: &'static str,
    inches: f32,
    degrees: f32,
}

fn override_definition(folder: &Path, body: u32) -> Result<BodyDefinition, String> {
    let resource = resource(body).ok_or("This body has no standard pickup positions.")?;
    let path = folder.join(resource);
    let bytes = crate::open_candidate(&path, BODY_DEFINITION_BYTES as u64)?;
    BodyDefinition::parse(&bytes)
}

fn positions(body: &BodyDefinition) -> Result<Vec<Position>, String> {
    // The original JNI adapter sets Bridge/Neck true for a loaded body and
    // uses the resource's presence flag for Middle. The UI multiplies by 45.
    let mut positions = Vec::new();
    for (index, (label, defaults)) in ["Bridge", "Middle", "Neck"]
        .into_iter()
        .zip(&body.pickup_defaults)
        .enumerate()
    {
        if index == 1 && !body.has_middle {
            continue;
        }
        let degrees = defaults.angle * 45.0;
        if !defaults.position.is_finite() || !degrees.is_finite() {
            return Err("Standard pickup positions contain a nonfinite value.".into());
        }
        positions.push(Position {
            label,
            // L6VariaxEditor.ShowPickupPresetDialog bounds both parameters.
            inches: defaults.position.clamp(0.1, 9.5),
            degrees: degrees.clamp(-45.0, 45.0),
        });
    }
    Ok(positions)
}

pub fn standard_positions_available(preset: &PresetFile, slot: u32) -> bool {
    matches!(slot, PICKUP1 | PICKUP2)
        && preset
            .model(BODY)
            .is_some_and(|body| model_allowed(BODY, body.id))
        && [0x200000, 0x200001].into_iter().all(|id| {
            preset.edit_availability(slot, Some(id)).is_ok()
                && preset
                    .parameter(slot, id)
                    .is_some_and(|param| param.value_type == 1)
        })
}

pub fn standard_positions(body: u32, definitions: Option<&Path>) -> Result<Vec<Position>, String> {
    if !model_allowed(BODY, body) {
        return Err("This body has no standard pickup positions.".into());
    }
    if let Some(folder) = definitions {
        override_definition(folder, body)
            .and_then(|definition| positions(&definition))
            .map_err(|error| format!("Could not load Workbench body definitions: {error}"))
    } else {
        ModelLibrary::built_in()
            .and_then(|models| {
                models
                    .bodies
                    .get(&body)
                    .ok_or_else(|| "This body has no standard pickup positions.".into())
            })
            .and_then(positions)
    }
}

impl Position {
    pub fn apply(self, preset: &mut PresetFile, slot: u32) -> Result<(), String> {
        if !matches!(slot, PICKUP1 | PICKUP2) {
            return Err("Choose pickup 1 or 2.".into());
        }
        preset.set_parameter(slot, 0x200001, 1, self.degrees.to_bits())?;
        preset.set_parameter(slot, 0x200000, 1, self.inches.to_bits())
    }
}
