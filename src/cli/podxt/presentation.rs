use super::{Entry, position, utf8};
use line6_devices::family::podxt::{
    BankKind, Global, Location, RecallComparison, StoreSource, prepare_tone_store,
};
use std::{collections::BTreeMap, ffi::OsString, path::Path};
use variax_workbench::outputln;
use variax_workbench::{
    cli_actions::WorkbenchCommand as W,
    cli_output::CommandError,
    pod_preset::{PracticeTone, captured_playing_tone, load_complete_podxt_backup},
    podxt_current_store,
    podxt_inspection::{
        CHANNEL_COPY_ACTION, comparison_text, diagnostic_reads, global_line,
        store_confirmation_lines, tone_control_lines, tone_summary,
    },
};

pub(super) fn bank(arg: &OsString) -> Result<BankKind, CommandError> {
    let name = utf8(arg).map_err(CommandError::usage)?;
    BankKind::ALL
        .into_iter()
        .find(|kind| kind.slug() == name)
        .or_else(|| {
            position(name)
                .ok()
                .and_then(|index| BankKind::ALL.get(index).copied())
        })
        .ok_or_else(|| {
            CommandError::usage("Choose tones, amp-setups or fx-setups (banks 1, 2 and 3).")
        })
}

pub(super) fn location(arg: &OsString) -> Result<Location, CommandError> {
    Entry::parse(utf8(arg).map_err(CommandError::usage)?)
        .and_then(Entry::backup_location)
        .map_err(CommandError::usage)
}

fn directory_argument(arg: &OsString) -> bool {
    !arg.as_encoded_bytes().starts_with(b"--")
}

pub(super) fn run(command: W, args: &[OsString]) -> Result<(), CommandError> {
    match (command, args) {
        (W::PodxtPractice, []) => {
            for sample in PracticeTone::ALL {
                outputln!("{}\t{}", sample.id(), sample.label())?;
            }
        }
        (W::PodxtChannelActions, [directory, entry]) if directory_argument(directory) => {
            let slot = location(entry)?;
            let backup = load_complete_podxt_backup(Path::new(directory))?;
            let entry = backup
                .entries
                .iter()
                .find(|entry| entry.location == slot)
                .ok_or("Requested slot is absent from the verified backup.")?;
            outputln!("{} · {}", slot.slot_name(), entry.tone.name())?;
            outputln!("{CHANNEL_COPY_ACTION}\tpodxt channel-open (in session)")?;
        }
        (W::PodxtLiveDiagnostics, []) => {
            for (_, title) in diagnostic_reads() {
                outputln!("{title}")?;
            }
            outputln!(
                "Inspect captured data with podxt live-diagnostics BACKUP_DIR or podxt global-settings."
            )?;
        }
        (W::PodxtLiveDiagnostics, [directory]) if directory_argument(directory) => {
            show_tone(Path::new(directory), false)?
        }
        (W::PodxtLiveDiagnostics, [directory, flag])
            if flag == "--controls" && directory_argument(directory) =>
        {
            show_tone(Path::new(directory), true)?;
        }
        (W::PodxtGlobalSettings, _) => show_globals(args)?,
        (W::PodxtRecallComparison, [directory, entry]) if directory_argument(directory) => {
            let slot = location(entry)?;
            if slot.kind() != BankKind::Tones {
                return Err(CommandError::usage(
                    "A recall comparison requires a tone channel (bank 1).",
                ));
            }
            let directory = Path::new(directory);
            let backup = load_complete_podxt_backup(directory)?;
            let playing = captured_playing_tone(directory, &backup)?;
            let saved = backup
                .entries
                .iter()
                .find(|entry| entry.location == slot)
                .ok_or("Requested slot is absent from the verified backup.")?;
            outputln!(
                "{}",
                comparison_text(
                    &format!("Captured saved slot {}", slot.slot_name()),
                    &RecallComparison::between(playing, &saved.tone),
                )
            )?;
        }
        (W::PodxtStoreDestinations, []) => {
            for (index, kind) in BankKind::ALL.into_iter().enumerate() {
                outputln!("{}\t{}\t{}", index + 1, kind.slug(), kind.name())?;
            }
        }
        (W::PodxtStoreDestinations, [selected]) => {
            let kind = bank(selected)?;
            let index = BankKind::ALL
                .iter()
                .position(|&entry| entry == kind)
                .unwrap()
                + 1;
            for slot in Location::all(&[kind]) {
                outputln!("{index}:{}\t{}", slot.index() + 1, slot.slot_name())?;
            }
        }
        (W::PodxtStorePreview, [directory, entry, flags @ ..]) if directory_argument(directory) => {
            let slot = location(entry)?;
            let directory = Path::new(directory);
            let prepared = match flags {
                [] => prepare_tone_store(directory, slot, StoreSource::OriginalSlot)?,
                [flag] if flag == "--playing" && slot.kind() == BankKind::Tones => {
                    let backup = load_complete_podxt_backup(directory)?;
                    let playing = captured_playing_tone(directory, &backup)?;
                    podxt_current_store::prepare(directory, slot, Some(playing))?
                }
                _ => {
                    return Err(CommandError::usage(
                        "Use --playing only with a tone channel (bank 1).",
                    ));
                }
            };
            for line in store_confirmation_lines(&prepared) {
                outputln!("{line}")?;
            }
        }
        _ => {
            return Err(CommandError::usage(format!(
                "Usage: variax-workbench {}",
                command.spec().usage()
            )));
        }
    }
    Ok(())
}

fn show_tone(directory: &Path, controls: bool) -> Result<(), CommandError> {
    let backup = load_complete_podxt_backup(directory)?;
    let tone = captured_playing_tone(directory, &backup)?;
    outputln!("Captured current tone · {}", tone.name())?;
    outputln!("{}", tone_summary(tone))?;
    if controls {
        for line in tone_control_lines(tone) {
            outputln!("{line}")?;
        }
    }
    Ok(())
}

fn show_globals(args: &[OsString]) -> Result<(), CommandError> {
    if args.is_empty() {
        for field in Global::STATUS {
            outputln!("{}\t{}", field.id(), field.name())?;
        }
        return Ok(());
    }

    let mut values = BTreeMap::new();
    for arg in args {
        let (id, raw) = utf8(arg)
            .map_err(CommandError::usage)?
            .split_once('=')
            .ok_or_else(|| CommandError::usage("Use ID=RAW or ID=- for no reply."))?;
        let id: u8 = id
            .parse()
            .map_err(|_| CommandError::usage("Global IDs are decimal bytes."))?;
        if !Global::STATUS.iter().any(|field| field.id() == id) {
            return Err(CommandError::usage(format!("Unknown global ID {id}.")));
        }
        let raw = if raw == "-" {
            None
        } else {
            Some(raw.parse::<u16>().map_err(|_| {
                CommandError::usage("Raw global replies are unsigned 16-bit decimal values.")
            })?)
        };
        if values.insert(id, raw).is_some() {
            return Err(CommandError::usage(format!("Duplicate global ID {id}.")));
        }
    }
    for field in Global::STATUS {
        if let Some(&value) = values.get(&field.id()) {
            outputln!("{}", global_line(field, value))?;
        }
    }
    Ok(())
}
