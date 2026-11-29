use super::take_selection;
use std::{ffi::OsString, path::Path};
use variax_workbench::outputln;
use variax_workbench::{
    cli_actions::WorkbenchCommand,
    cli_output::CommandError,
    document::EditorDocument,
    edit::{BODY, PICKUP1, PICKUP2},
    variax_inspection::{
        CAPACITANCE_CHOICES, RESISTANCE_CHOICES, VOLUME_TAPERS, bank_titles, placement_label,
    },
    variax_pickups::{standard_positions, standard_positions_available},
};

pub(super) fn run(args: &[OsString]) -> Result<(), CommandError> {
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::VariaxChoices.spec().usage()
        ))
    };
    match args {
        [selector] if selector == "electrical" => {
            for (value, label) in VOLUME_TAPERS {
                outputln!("Taper\t{value}\t{label}")?;
            }
            for (group, choices) in [
                ("Volume resistance", RESISTANCE_CHOICES.as_slice()),
                ("Tone resistance", RESISTANCE_CHOICES.as_slice()),
                ("Tone capacitance", CAPACITANCE_CHOICES.as_slice()),
            ] {
                for &(value, label) in choices {
                    outputln!("{group}\t{value}\t{label}")?;
                }
            }
        }
        [selector, file]
            if (selector == "banks" || selector == "placement")
                && !file.as_encoded_bytes().starts_with(b"--") =>
        {
            let document = EditorDocument::open(Path::new(file))?;
            let banks = document
                .banks()
                .ok_or("Choose a Variax bank or collection.")?;
            if selector == "banks" {
                for (index, (title, bank)) in bank_titles(banks).zip(banks).enumerate() {
                    let state = if bank.presets().is_empty() {
                        "empty"
                    } else {
                        "available"
                    };
                    outputln!("{index}\t{title}\t{state}")?;
                }
            } else {
                for (bank, entry) in banks.iter().enumerate() {
                    for (slot, preset) in entry.presets().iter().enumerate() {
                        outputln!("{bank}\t{slot}\t{}", placement_label(entry, slot, preset))?;
                    }
                }
            }
        }
        [selector, input, options @ ..]
            if selector == "pickup-positions" && !input.as_encoded_bytes().starts_with(b"--") =>
        {
            let mut options = options.iter();
            let selection = take_selection(&mut options).map_err(CommandError::usage)?;
            let definitions = match options.as_slice() {
                [] => None,
                [flag, directory] if flag == "--body-definitions" => Some(Path::new(directory)),
                _ => return Err(usage()),
            };
            let mut document = EditorDocument::open(Path::new(input))?;
            if let Some((bank, slot)) = selection {
                document.select(bank, slot)?;
            }
            let preset = document
                .selected_preset()
                .ok_or("The selection has no model.")?;
            let body = preset
                .model(BODY)
                .ok_or("The selection has no body model.")?;
            if ![PICKUP1, PICKUP2]
                .into_iter()
                .any(|slot| standard_positions_available(preset, slot))
            {
                return Err(
                    "Standard pickup positions are unavailable for the selected model.".into(),
                );
            }
            for position in standard_positions(body.id, definitions)? {
                outputln!(
                    "{}\t{}",
                    position.label.to_ascii_lowercase(),
                    position.label
                )?;
            }
        }
        _ => return Err(usage()),
    }
    Ok(())
}
