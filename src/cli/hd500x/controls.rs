use std::{
    ffi::{OsStr, OsString},
    fmt::Write as _,
};

use variax_workbench::{
    pod_preset::{self as hd, HdFxSlot, OpaqueH5epPreset},
    rig::{HdEditorLibrary, ProductProfile, Session},
    session_log::{
        Disposition, Hd500xDefaultGroup, Hd500xEdit, Hd500xField, Hd500xIntent, Hd500xParameter,
        Hd500xSurface, Hd500xValue,
    },
};

use super::{SESSION, hex_word, number, preset, rejection};

fn hd_session() -> Session {
    Session::extension(ProductProfile::PodHd500x).expect("HD500X extension profile")
}

pub(in crate::cli) struct AppliedEdit {
    pub intent: Hd500xIntent,
    pub disposition: Disposition,
    pub original_model: Option<u32>,
}

pub(in crate::cli) fn edit(
    library: &mut HdEditorLibrary,
    entry: usize,
    slot: HdFxSlot,
    args: &[OsString],
) -> Result<AppliedEdit, String> {
    let before = preset(library, entry)?.clone();
    let slot_index = slot.index();
    let slot_id = slot_index as u8;
    let (edit, field, old, new) =
        match args {
            [op, value] if op == "enabled" => {
                let enabled = match value.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("Enabled requires on or off.".into()),
                };
                hd_session()
                    .set_hd_effect_enabled(library, entry, slot, enabled)
                    .map_err(rejection)?;
                (
                    Hd500xEdit::Apply,
                    Hd500xField::EffectEnabled { slot: slot_id },
                    before.effect_enabled(slot).map(Hd500xValue::Toggle),
                    Hd500xValue::Toggle(enabled),
                )
            }
            [op, control, value] if op == "type1" => {
                let (index, control) = selector(&hd::HdType1Control::ALL, control)?;
                let value = number(value, "percent")?;
                SESSION
                    .set_hd_type1_control_percent(library, entry, slot_index, control, value)
                    .map_err(rejection)?;
                (
                    Hd500xEdit::Adjust,
                    Hd500xField::Parameter {
                        slot: slot_id,
                        parameter: Hd500xParameter::Type1(index as u8),
                    },
                    before
                        .hd_type1_control_percent(slot_index, control)
                        .map(Hd500xValue::Percent),
                    Hd500xValue::Percent(value),
                )
            }
            [op, control, value] if op == "mapped" => {
                let (index, control) = selector(&hd::HD_TYPE1_MAPPED_CONTROLS, control)?;
                let value = number(value, "percent")?;
                SESSION
                    .set_hd_type1_mapped_control_percent(library, entry, slot_index, control, value)
                    .map_err(rejection)?;
                (
                    Hd500xEdit::Adjust,
                    Hd500xField::Parameter {
                        slot: slot_id,
                        parameter: Hd500xParameter::Mapped(index as u16),
                    },
                    before
                        .hd_type1_mapped_control_percent(slot_index, control)
                        .map(Hd500xValue::Percent),
                    Hd500xValue::Percent(value),
                )
            }
            [op, control, value] if op == "numeric" => {
                let (index, control) = selector(&hd::HD_NUMERIC_CONTROLS, control)?;
                let value = number(value, "numeric value")?;
                SESSION
                    .set_hd_numeric_control_value(library, entry, slot_index, control, value)
                    .map_err(rejection)?;
                (
                    Hd500xEdit::Adjust,
                    Hd500xField::Parameter {
                        slot: slot_id,
                        parameter: Hd500xParameter::Numeric(index as u8),
                    },
                    before
                        .hd_numeric_control_value(slot_index, control)
                        .map(Hd500xValue::Integer),
                    Hd500xValue::Integer(value),
                )
            }
            [op, group, model, flag] if op == "defaults" && flag == "--confirm-reset" => {
                let model = hex_word(model, "model ID")?;
                let group = match group.to_str() {
                    Some("fixed") => Hd500xDefaultGroup::Fixed,
                    Some("distortion") => Hd500xDefaultGroup::Distortion,
                    Some("dynamics") => Hd500xDefaultGroup::Dynamics,
                    Some("reverb") => Hd500xDefaultGroup::Reverb,
                    _ => {
                        return Err(
                            "Defaults group must be fixed, distortion, dynamics or reverb.".into(),
                        );
                    }
                };
                reset_defaults(library, entry, slot, group, model)?;
                (
                    Hd500xEdit::Apply,
                    Hd500xField::DefaultModel {
                        group,
                        slot: slot_id,
                    },
                    before.effect_model_id(slot_index).map(Hd500xValue::Model),
                    Hd500xValue::Model(model),
                )
            }
            [op, ..] if op == "defaults" => {
                return Err("Defaults require a group, model ID and --confirm-reset.".into());
            }
            _ => return Err(
                "Unknown edit or incorrect arguments. Run 'variax-workbench hd500x edit --help'."
                    .into(),
            ),
        };
    Ok(AppliedEdit {
        intent: Hd500xIntent::Edit {
            edit,
            surface: Hd500xSurface::Editor,
            field,
            old,
            new: Some(new),
        },
        disposition: if preset(library, entry)? == &before {
            Disposition::NoOp
        } else {
            Disposition::Applied
        },
        original_model: before.effect_model_id(slot_index),
    })
}

fn selector<T: Copy>(catalogue: &[T], arg: &OsStr) -> Result<(usize, T), String> {
    let index: usize = number(arg, "control index")?;
    catalogue
        .get(index)
        .copied()
        .map(|control| (index, control))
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
    group: Hd500xDefaultGroup,
    model: u32,
) -> Result<(), String> {
    let unknown_model = || format!("Model 0x{model:08x} is outside the selected defaults group.");
    match group {
        Hd500xDefaultGroup::Fixed => match model {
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
        Hd500xDefaultGroup::Distortion => {
            let target = hd::HdDistortionDefault::ALL
                .into_iter()
                .find(|target| target.model_id() == model)
                .ok_or_else(unknown_model)?;
            SESSION.replace_hd_octave_fuzz_with_admitted_defaults(library, entry, slot, target)
        }
        Hd500xDefaultGroup::Dynamics => {
            let target = hd::HdDynamicsDefault::ALL
                .into_iter()
                .find(|target| target.model_id() == model)
                .ok_or_else(unknown_model)?;
            SESSION.replace_hd_octave_fuzz_with_admitted_dynamics_defaults(
                library, entry, slot, target,
            )
        }
        Hd500xDefaultGroup::Reverb => {
            let target = hd::HdReverbDefault::ALL
                .into_iter()
                .find(|target| target.model_id() == model)
                .ok_or_else(unknown_model)?;
            SESSION
                .replace_hd_octave_fuzz_with_admitted_reverb_defaults(library, entry, slot, target)
        }
    }
    .map_err(rejection)
}

pub(in crate::cli) fn describe(preset: &OpaqueH5epPreset, slot: HdFxSlot) -> String {
    let mut output = String::new();
    let Some(model) = preset.effect_model_id(slot.index()) else {
        return format!("No effect model is available in slot {}.\n", slot.index());
    };
    writeln!(output, "slot\t{}\nmodel\t0x{model:08x}", slot.index()).unwrap();
    if let Some(enabled) = preset.effect_enabled(slot) {
        writeln!(output, "enabled\t{}", if enabled { "on" } else { "off" }).unwrap();
    }
    let index = slot.index();
    for (i, control) in hd::HdType1Control::ALL.into_iter().enumerate() {
        if let Some(value) = preset.hd_type1_control_percent(index, control) {
            writeln!(output, "type1\t{i}\t{}\t{value}%", control.label()).unwrap();
        }
    }
    for (i, control) in hd::HD_TYPE1_MAPPED_CONTROLS.into_iter().enumerate() {
        if let Some(value) = preset.hd_type1_mapped_control_percent(index, control) {
            writeln!(output, "mapped\t{i}\t{}\t{value}%", control.label()).unwrap();
        }
    }
    for (i, control) in hd::HD_NUMERIC_CONTROLS.into_iter().enumerate() {
        if let Some(value) = preset.hd_numeric_control_value(index, control) {
            writeln!(
                output,
                "numeric\t{i}\t{}\t{value}\t{}..={}",
                control.label(),
                control.min(),
                control.max()
            )
            .unwrap();
        }
    }
    list_choices(&mut output, preset, slot, model);
    if model == hd::HdType1Control::OctaveFuzz(hd::OctaveFuzzControl::Drive).model_id() {
        list_defaults(&mut output);
    }
    output
}

fn list_choices(output: &mut String, preset: &OpaqueH5epPreset, slot: HdFxSlot, model: u32) {
    let mut print = |kind, key, count, value: &dyn std::fmt::Debug| {
        writeln!(
            output,
            "choice\t{kind}\t0x{model:08x}\t0x{key:08x}\t0–{}\t{value:?}",
            count - 1
        )
        .unwrap();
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

fn list_defaults(output: &mut String) {
    for (id, label) in FIXED_DEFAULTS {
        writeln!(output, "defaults\tfixed\t0x{id:08x}\t{label}").unwrap();
    }
    for target in hd::HdDistortionDefault::ALL {
        writeln!(
            output,
            "defaults\tdistortion\t0x{:08x}\t{}",
            target.model_id(),
            target.label()
        )
        .unwrap();
    }
    for target in hd::HdDynamicsDefault::ALL {
        writeln!(
            output,
            "defaults\tdynamics\t0x{:08x}\t{}",
            target.model_id(),
            target.label()
        )
        .unwrap();
    }
    for target in hd::HdReverbDefault::ALL {
        writeln!(
            output,
            "defaults\treverb\t0x{:08x}\t{}",
            target.model_id(),
            target.label()
        )
        .unwrap();
    }
}
