use std::ffi::{OsStr, OsString};

use variax_workbench::{
    pod_preset::{self as hd, HdFxSlot, OpaqueH5epPreset},
    rig::{HdEditorLibrary, ProductProfile, Session},
};

use super::{SESSION, hex_word, number, preset, rejection};

fn hd_session() -> Session {
    Session::extension(ProductProfile::PodHd500x).expect("HD500X extension profile")
}

pub(super) fn edit(
    library: &mut HdEditorLibrary,
    entry: usize,
    slot: HdFxSlot,
    args: &[OsString],
) -> Result<(), String> {
    preset(library, entry)?;
    let slot_index = slot.index();
    let result =
        match args {
            [op, value] if op == "enabled" => {
                let enabled = match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("Enabled requires on or off.".into()),
                };
                hd_session().set_hd_effect_enabled(library, entry, slot, enabled)
            }
            [op, control, value] if op == "type1" => SESSION.set_hd_type1_control_percent(
                library,
                entry,
                slot_index,
                selector(&hd::HdType1Control::ALL, control)?,
                number(value, "percent")?,
            ),
            [op, control, value] if op == "mapped" => SESSION.set_hd_type1_mapped_control_percent(
                library,
                entry,
                slot_index,
                selector(&hd::HD_TYPE1_MAPPED_CONTROLS, control)?,
                number(value, "percent")?,
            ),
            [op, control, value] if op == "numeric" => SESSION.set_hd_numeric_control_value(
                library,
                entry,
                slot_index,
                selector(&hd::HD_NUMERIC_CONTROLS, control)?,
                number(value, "numeric value")?,
            ),
            [op, group, model, flag] if op == "defaults" && flag == "--confirm-reset" => {
                return reset_defaults(library, entry, slot, group, hex_word(model, "model ID")?);
            }
            [op, ..] if op == "defaults" => {
                return Err("Defaults require a group, model ID and --confirm-reset.".into());
            }
            _ => return Err(
                "Unknown edit or incorrect arguments. Run 'variax-workbench hd500x edit --help'."
                    .into(),
            ),
        };
    result.map_err(rejection)
}

fn selector<T: Copy>(catalogue: &[T], arg: &OsStr) -> Result<T, String> {
    let index: usize = number(arg, "control index")?;
    catalogue
        .get(index)
        .copied()
        .ok_or_else(|| format!("Control index {index} is outside the catalogue."))
}

const SCREAMER_MODEL_ID: u32 = hd::HdType1Control::Screamer(hd::ScreamerControl::Drive).model_id();

const FIXED_DEFAULTS: [(u32, &str); 4] = [
    (hd::HD_VINTAGE_PRE_MODEL_ID, "Vintage Pre"),
    (SCREAMER_MODEL_ID, "Screamer"),
    (hd::HD_SUB_OCTAVE_FUZZ_MODEL_ID, "Sub Octave Fuzz"),
    (hd::HD_NOISE_GATE_MODEL_ID, "Noise Gate"),
];

fn reset_defaults(
    library: &mut HdEditorLibrary,
    entry: usize,
    slot: HdFxSlot,
    group: &OsStr,
    model: u32,
) -> Result<(), String> {
    let unknown_model = || format!("Model 0x{model:08x} is outside the selected defaults group.");
    match group.to_str() {
        Some("fixed") => match model {
            hd::HD_VINTAGE_PRE_MODEL_ID => {
                SESSION.replace_hd_octave_fuzz_with_vintage_pre_defaults(library, entry, slot)
            }
            SCREAMER_MODEL_ID => {
                SESSION.replace_hd_octave_fuzz_with_screamer_defaults(library, entry, slot)
            }
            hd::HD_SUB_OCTAVE_FUZZ_MODEL_ID => {
                SESSION.replace_hd_octave_fuzz_with_sub_octave_fuzz_defaults(library, entry, slot)
            }
            hd::HD_NOISE_GATE_MODEL_ID => {
                SESSION.replace_hd_octave_fuzz_with_noise_gate_defaults(library, entry, slot)
            }
            _ => return Err(unknown_model()),
        },
        Some("distortion") => {
            let target = hd::HdDistortionDefault::ALL
                .into_iter()
                .find(|target| target.model_id() == model)
                .ok_or_else(unknown_model)?;
            SESSION.replace_hd_octave_fuzz_with_admitted_defaults(library, entry, slot, target)
        }
        Some("dynamics") => {
            let target = hd::HdDynamicsDefault::ALL
                .into_iter()
                .find(|target| target.model_id() == model)
                .ok_or_else(unknown_model)?;
            SESSION.replace_hd_octave_fuzz_with_admitted_dynamics_defaults(
                library, entry, slot, target,
            )
        }
        Some("reverb") => {
            let target = hd::HdReverbDefault::ALL
                .into_iter()
                .find(|target| target.model_id() == model)
                .ok_or_else(unknown_model)?;
            SESSION
                .replace_hd_octave_fuzz_with_admitted_reverb_defaults(library, entry, slot, target)
        }
        _ => return Err("Defaults group must be fixed, distortion, dynamics or reverb.".into()),
    }
    .map_err(rejection)
}

pub(super) struct ChoiceContext {
    pub slot: HdFxSlot,
    pub model: u32,
    pub key: u32,
}

pub(super) fn apply_choice(
    library: &mut HdEditorLibrary,
    entry: usize,
    context: ChoiceContext,
    kind: u8,
    index: u8,
) -> Result<(), String> {
    let ChoiceContext { slot, model, key } = context;
    if preset(library, entry)?.effect_model_id(slot.index()) != Some(model) {
        return Err("Choice model does not match the selected FX slot.".into());
    }
    let wrong_key =
        || "Choice type and key do not match an admitted control for this model.".to_owned();
    let session = hd_session();
    match kind {
        8 if hd::hd_type8_choice_key(model) == Some(key) => session.set_hd_type8_choice(
            library,
            entry,
            slot,
            hd::HdType8Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        9 if hd::hd_type9_choice_key(model) == Some(key) => session.set_hd_type9_choice(
            library,
            entry,
            slot,
            hd::HdType9Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        10 if hd::hd_type10_choice_key(model) == Some(key) => session.set_hd_type10_choice(
            library,
            entry,
            slot,
            hd::HdType10Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        11 => session.set_hd_type11_choice(
            library,
            entry,
            slot,
            choice_control(
                hd::HdType11Control::for_model(model),
                key,
                hd::HdType11Control::key,
            )
            .ok_or_else(wrong_key)?,
            hd::HdType11Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        12 => session.set_hd_type12_choice(
            library,
            entry,
            slot,
            choice_control(
                hd::HdType12Control::for_model(model),
                key,
                hd::HdType12Control::key,
            )
            .ok_or_else(wrong_key)?,
            hd::HdType12Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        13 => session.set_hd_type13_choice(
            library,
            entry,
            slot,
            choice_control(
                hd::HdType13Control::for_model(model),
                key,
                hd::HdType13Control::key,
            )
            .ok_or_else(wrong_key)?,
            hd::HdType13Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        19 => session.set_hd_type19_choice(
            library,
            entry,
            slot,
            choice_control(
                hd::HdType19Control::for_model(model),
                key,
                hd::HdType19Control::key,
            )
            .ok_or_else(wrong_key)?,
            hd::HdType19Choice::from_index(index).map_err(|e| e.detail())?,
        ),
        8..=10 => return Err(wrong_key()),
        _ => return Err("Choice type must be 8, 9, 10, 11, 12, 13 or 19.".into()),
    }
    .map_err(rejection)
}

fn choice_control<T: Copy>(controls: &[T], key: u32, key_of: impl Fn(T) -> u32) -> Option<T> {
    controls
        .iter()
        .copied()
        .find(|&control| key_of(control) == key)
}

pub(super) fn list(preset: &OpaqueH5epPreset, slot: HdFxSlot) {
    let Some(model) = preset.effect_model_id(slot.index()) else {
        println!("No effect model is available in slot {}.", slot.index());
        return;
    };
    println!("slot\t{}\nmodel\t0x{model:08x}", slot.index());
    if let Some(enabled) = preset.effect_enabled(slot) {
        println!("enabled\t{}", if enabled { "on" } else { "off" });
    }
    let index = slot.index();
    for (i, control) in hd::HdType1Control::ALL.into_iter().enumerate() {
        if let Some(value) = preset.hd_type1_control_percent(index, control) {
            println!("type1\t{i}\t{}\t{value}%", control.label());
        }
    }
    for (i, control) in hd::HD_TYPE1_MAPPED_CONTROLS.into_iter().enumerate() {
        if let Some(value) = preset.hd_type1_mapped_control_percent(index, control) {
            println!("mapped\t{i}\t{}\t{value}%", control.label());
        }
    }
    for (i, control) in hd::HD_NUMERIC_CONTROLS.into_iter().enumerate() {
        if let Some(value) = preset.hd_numeric_control_value(index, control) {
            println!(
                "numeric\t{i}\t{}\t{value}\t{}..={}",
                control.label(),
                control.min(),
                control.max()
            );
        }
    }
    list_choices(preset, slot, model);
    if model == hd::HdType1Control::OctaveFuzz(hd::OctaveFuzzControl::Drive).model_id() {
        list_defaults();
    }
}

fn list_choices(preset: &OpaqueH5epPreset, slot: HdFxSlot, model: u32) {
    let print = |kind, key, count, value: &dyn std::fmt::Debug| {
        println!(
            "choice\t{kind}\t0x{model:08x}\t0x{key:08x}\t0–{}\t{value:?}",
            count - 1
        );
    };
    if let Some(key) = hd::hd_type8_choice_key(model) {
        print(
            8,
            key,
            hd::HdType8Choice::ALL.len(),
            &preset.hd_type8_choice_value(slot),
        );
    }
    if let Some(key) = hd::hd_type9_choice_key(model) {
        print(
            9,
            key,
            hd::HdType9Choice::ALL.len(),
            &preset.hd_type9_choice_value(slot),
        );
    }
    if let Some(key) = hd::hd_type10_choice_key(model) {
        print(
            10,
            key,
            hd::HdType10Choice::ALL.len(),
            &preset.hd_type10_choice_value(slot),
        );
    }
    for &control in hd::HdType11Control::for_model(model) {
        print(
            11,
            control.key(),
            hd::HdType11Choice::ALL.len(),
            &preset.hd_type11_choice_value(slot, control),
        );
    }
    for &control in hd::HdType12Control::for_model(model) {
        print(
            12,
            control.key(),
            hd::HdType12Choice::ALL.len(),
            &preset.hd_type12_choice_value(slot, control),
        );
    }
    for &control in hd::HdType13Control::for_model(model) {
        print(
            13,
            control.key(),
            hd::HdType13Choice::ALL.len(),
            &preset.hd_type13_choice_value(slot, control),
        );
    }
    for &control in hd::HdType19Control::for_model(model) {
        print(
            19,
            control.key(),
            hd::HdType19Choice::ALL.len(),
            &preset.hd_type19_choice_value(slot, control),
        );
    }
}

fn list_defaults() {
    for (id, label) in FIXED_DEFAULTS {
        println!("defaults\tfixed\t0x{id:08x}\t{label}");
    }
    for target in hd::HdDistortionDefault::ALL {
        println!(
            "defaults\tdistortion\t0x{:08x}\t{}",
            target.model_id(),
            target.label()
        );
    }
    for target in hd::HdDynamicsDefault::ALL {
        println!(
            "defaults\tdynamics\t0x{:08x}\t{}",
            target.model_id(),
            target.label()
        );
    }
    for target in hd::HdReverbDefault::ALL {
        println!(
            "defaults\treverb\t0x{:08x}\t{}",
            target.model_id(),
            target.label()
        );
    }
}
