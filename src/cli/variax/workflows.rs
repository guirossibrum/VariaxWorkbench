use super::{cancelled, index, next, take_selection, unicode};
use std::{ffi::OsString, path::Path, slice};
use variax_workbench::{
    bundle::BackupBundle,
    cli_actions::WorkbenchCommand as W,
    cli_output::CommandError,
    document::{EditorDocument, save_new},
    edit::{BODY, PICKUP1, PICKUP2, TUNING},
    preset::PresetFile,
    variax_html::render_model_list,
    variax_library::open_verified_backup,
    variax_models::load_catalog,
    variax_pickups::standard_positions,
    variax_tuning::{
        DETUNE, MIX, PITCH, TUNINGS, Tuning, TuningLibrary, set_shifts, set_tuning_values,
        stored_shifts, transpose_shifts, validate_name,
    },
};
use variax_workbench::{output, outputln};

pub(super) fn run(command: W, args: &[OsString]) -> Result<(), CommandError> {
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            command.spec().usage()
        ))
    };
    match (command, args) {
        (W::VariaxModels, []) => {
            for model in load_catalog() {
                outputln!("{}\t{:08x}\t{}", model.kind, model.id, model.name)?;
            }
            Ok(())
        }
        (W::VariaxTunings, []) => Ok(list_tunings(None)?),
        (W::VariaxTunings | W::VariaxInspectBackup, [cancel]) if cancel == "--cancel" => {
            cancelled()
        }
        (W::VariaxTunings, [directory]) => Ok(list_tunings(Some(Path::new(directory)))?),
        (W::VariaxSaveTuning, [input, arguments @ ..]) => save_tuning(Path::new(input), arguments),
        (W::VariaxDeleteTuning, [_, _, cancel]) if cancel == "--cancel" => cancelled(),
        (W::VariaxDeleteTuning, [directory, name, confirm]) if confirm == "--confirm" => {
            let directory = Path::new(directory);
            let name = validate_name(unicode(name, "tuning name")?)?;
            let mut library = TuningLibrary::open(directory)?;
            Ok(library.change_saved(directory, name, None)?)
        }
        (W::VariaxDeleteTuning, [_, _]) => Err(CommandError::refused(
            "Deleting a saved tuning requires --confirm.",
        )),
        (W::VariaxImportBackup | W::VariaxConvertBackup | W::VariaxExportHtml, [_, cancel])
            if cancel == "--cancel" =>
        {
            cancelled()
        }
        (W::VariaxInspectBackup, [source]) => {
            let (_, backup) = open_verified_backup(Path::new(source))?;
            output!("{}", backup.bundle().summary())?;
            print_backup_scope(&backup)?;
            Ok(())
        }
        (W::VariaxImportBackup | W::VariaxConvertBackup, [source, output]) => {
            let backup = if command == W::VariaxImportBackup {
                open_verified_backup(Path::new(source))?.1
            } else {
                BackupBundle::load(Path::new(source))?
            };
            let output = backup.destination(Path::new(output))?;
            save_new(&output, backup.bundle().as_bytes())?;
            print_backup_scope(&backup)?;
            Ok(())
        }
        (W::VariaxExportHtml, [input, output]) => {
            let document = EditorDocument::open(Path::new(input))?;
            let html = render_model_list(&document);
            Ok(save_new(Path::new(output), html.as_bytes())?)
        }
        _ => Err(usage()),
    }
}

fn print_backup_scope(backup: &BackupBundle) -> Result<(), CommandError> {
    outputln!(
        "Editor settings for 60 stored models. {}/12 captured bank names. Tone positions may reflect the live knob.",
        backup.captured_bank_names()
    )?;
    Ok(())
}

fn list_tunings(directory: Option<&Path>) -> Result<(), CommandError> {
    let library = directory.map(TuningLibrary::open).transpose()?;
    for (name, shifts) in TUNINGS {
        outputln!("built-in\t{name:?}\t{shifts:?}")?;
    }
    if let Some(library) = library {
        for (name, tuning) in library.presets {
            let kind = if tuning.twelve_string.is_some() {
                "saved (12 string)"
            } else {
                "saved"
            };
            outputln!("{kind}\t{name:?}\t{:?}", tuning.shifts)?;
        }
    }
    Ok(())
}

fn save_tuning(input: &Path, arguments: &[OsString]) -> Result<(), CommandError> {
    let mut args = arguments.iter();
    let selection = take_selection(&mut args)?;
    let (directory, name, confirm) = match args.as_slice() {
        [cancel] if cancel == "--cancel" => return cancelled(),
        [directory, name] => (directory, name, false),
        [directory, name, flag] if flag == "--confirm" => (directory, name, true),
        _ => {
            return Err(CommandError::usage(format!(
                "Usage: variax-workbench {}",
                W::VariaxSaveTuning.spec().usage()
            )));
        }
    };
    let directory = Path::new(directory);
    let name = validate_name(unicode(name, "tuning name")?)?;
    let mut library = TuningLibrary::open(directory)?;
    if library.presets.contains_key(name) && !confirm {
        return Err(CommandError::refused(
            "Replacing a saved tuning requires --confirm.",
        ));
    }

    let mut document = EditorDocument::open(input)?;
    if let Some((bank, slot)) = selection {
        document.select(bank, slot)?;
    } else if document.bundle().is_some() {
        return Err("Select a model in the bank or collection with --slot BANK SLOT.".into());
    }
    let tuning = Tuning::capture(document.selected_preset().ok_or("No model is selected.")?)?;
    Ok(library.change_saved(directory, name, Some(tuning))?)
}

pub(in crate::cli) enum WorkflowEdit<'a> {
    Shifts([i32; 6], bool),
    Shift(u32, i32),
    Transpose(i32),
    SetString(u32, u32, f32),
    SetAll(u32, f32),
    SavedTuning(&'a Path, &'a str),
    PickupPosition(u32, &'a str),
    PickupControlDefaults,
}

impl<'a> WorkflowEdit<'a> {
    pub(super) fn parse(
        option: &str,
        args: &mut slice::Iter<'a, OsString>,
    ) -> Result<Self, String> {
        let mut text = |label| next(args, label).and_then(|arg| unicode(arg, label));
        let edit = match option {
            "--shifts" => {
                let mut shifts = [0; 6];
                for shift in &mut shifts {
                    *shift = semitones(text("semitones")?)?;
                }
                Self::Shifts(shifts, false)
            }
            "--shift" => Self::Shift(string(text("string")?)?, semitones(text("semitones")?)?),
            "--reset-shifts" => Self::Shifts([0; 6], false),
            "--flatten" => Self::Transpose(-1),
            "--sharpen" => Self::Transpose(1),
            "--tuning-preset" => {
                let name = text("built-in tuning name")?;
                let (_, shifts) = TUNINGS
                    .iter()
                    .find(|(builtin, _)| *builtin == name)
                    .ok_or_else(|| {
                        format!("Unknown built-in tuning {name:?}. See 'variax tunings'.")
                    })?;
                Self::Shifts(*shifts, true)
            }
            "--load-tuning" => Self::SavedTuning(
                Path::new(next(args, "tuning library directory")?),
                unicode(next(args, "saved tuning name")?, "saved tuning name")?,
            ),
            "--detune" => {
                Self::SetString(DETUNE, string(text("string")?)?, number(text("cents")?)?)
            }
            "--reset-detune" => Self::SetAll(DETUNE, 0.0),
            "--mix" => Self::SetString(
                MIX,
                string(text("string")?)?,
                number(text("mix fraction")?)?,
            ),
            "--mix-all" => Self::SetAll(MIX, number(text("mix fraction")?)?),
            "--apply-pickup-control-defaults" => Self::PickupControlDefaults,
            "--pickup-position" => {
                let slot = match text("pickup")? {
                    "1" => PICKUP1,
                    "2" => PICKUP2,
                    _ => return Err("Choose pickup 1 or 2.".into()),
                };
                let position = text("pickup position")?;
                if !["bridge", "middle", "neck"]
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(position))
                {
                    return Err("Choose bridge, middle or neck.".into());
                }
                Self::PickupPosition(slot, position)
            }
            _ => {
                return Err(format!(
                    "Unknown edit option {option:?}. See 'variax edit --help'."
                ));
            }
        };
        Ok(edit)
    }

    pub(super) fn apply(
        self,
        preset: &mut PresetFile,
        definitions: Option<&Path>,
    ) -> Result<(), String> {
        match self {
            Self::Shifts(shifts, enable) => set_shifts(preset, shifts, enable),
            Self::Shift(string, shift) => {
                preset.set_parameter(TUNING, PITCH + string, 0, shift as u32)
            }
            Self::Transpose(step) => {
                let offsets = stored_shifts(preset);
                if offsets.iter().any(Option::is_none) {
                    return Err("The current model is missing a valid tuning parameter.".into());
                }
                set_shifts(
                    preset,
                    transpose_shifts(offsets.map(Option::unwrap), step),
                    false,
                )
            }
            Self::SetString(base, string, value) => {
                preset.set_parameter(TUNING, base + string, 1, value.to_bits())
            }
            Self::SetAll(base, value) => set_tuning_values(preset, base, 1, [value.to_bits(); 6]),
            Self::SavedTuning(directory, name) => {
                let name = validate_name(name)?;
                let library = TuningLibrary::open(directory)?;
                library
                    .presets
                    .get(name)
                    .ok_or("No saved tuning with that name.")?
                    .apply(preset)
            }
            Self::PickupControlDefaults => preset.apply_pickup_control_values(),
            Self::PickupPosition(slot, label) => {
                preset.edit_availability(slot, None)?;
                let body = preset.model(BODY).ok_or("The model has no body.")?;
                let position = standard_positions(body.id, definitions)?
                    .into_iter()
                    .find(|position| position.label.eq_ignore_ascii_case(label))
                    .ok_or_else(|| format!("This body has no {label} pickup position."))?;
                position.apply(preset, slot)
            }
        }
    }
}

fn string(text: &str) -> Result<u32, String> {
    match index(text)? {
        string @ 0..=5 => Ok(string as u32),
        _ => Err("Choose a string from 0 (low E) to 5 (high E).".into()),
    }
}

fn semitones(text: &str) -> Result<i32, String> {
    text.parse()
        .map_err(|_| "expected integer semitones".into())
}

fn number(text: &str) -> Result<f32, String> {
    text.parse().map_err(|_| "expected a numeric value".into())
}
