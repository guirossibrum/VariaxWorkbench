use variax_workbench::{output, outputln};
mod librarian;
mod presentation;

use line6_devices::family::podxt::{BankKind, Location};
use std::{borrow::Cow, ffi::OsString, fmt::Write as _, path::Path, str::FromStr};
use variax_workbench::cli_output::CommandError;
use variax_workbench::{
    cli_actions::WorkbenchCommand,
    pod_preset::{
        DelayBitsSelection, DelayHeadsSelection, PodBundleLibrary, PodMetadata, PodModelChange,
        PodTone, STOMP_SYNTH_WAVE_MODEL_IDS, StompHarmony1M335Selection, StompHarmony1457Selection,
        StompWaveSelection, StompWhammyKnob, ToneError, list_podxt_files,
        load_complete_podxt_backup, new_podxt_bundle_with_author, podxt_tone_from_dump,
        read_podxt_file,
    },
    session_log::{
        Disposition, Operation, PodxtEditValue, PodxtFileControl, PodxtGesture, PodxtInput,
    },
};

fn remembered_packs() -> Result<u8, String> {
    use variax_workbench::variax_preferences::{EditorFamily, default_data_root, load};
    let path = default_data_root().join("editor-preferences.txt");
    Ok(load(&EditorFamily::Podxt.settings_path(&path))?.podxt_installed_packs)
}

pub(super) fn general_author() -> Result<String, String> {
    use variax_workbench::variax_preferences::{EditorFamily, default_data_root, load};
    let path = default_data_root().join("editor-preferences.txt");
    Ok(load(&EditorFamily::Podxt.settings_path(&path))?.default_author)
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub(super) bank: usize,
    pub(super) tone: usize,
}

impl Entry {
    pub(super) fn parse(value: &str) -> Result<Self, String> {
        let (bank, tone) = value
            .split_once(':')
            .ok_or("expected a one-based BANK:TONE selector")?;
        Ok(Self {
            bank: position(bank)?,
            tone: position(tone)?,
        })
    }

    pub(super) fn backup_location(self) -> Result<Location, String> {
        BankKind::ALL
            .get(self.bank)
            .and_then(|&bank| {
                u16::try_from(self.tone)
                    .ok()
                    .and_then(|tone| Location::new(bank, tone))
            })
            .ok_or_else(|| "BANK:TONE is outside the supported PODxt backup slots.".into())
    }
}

pub(super) fn position(value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .ok()
        .and_then(|position| position.checked_sub(1))
        .ok_or_else(|| "bank and tone positions are positive integers".into())
}

enum Document {
    Tone(PodTone),
    Bundle(PodBundleLibrary),
}

impl Document {
    fn read(input: &OsString) -> Result<Self, String> {
        let path = Path::new(input);
        let parse = |bytes: Vec<u8>| {
            if matches!(bytes.get(8..12), Some(b"L6BA" | b"L6CO")) {
                PodBundleLibrary::parse(bytes).map(Self::Bundle)
            } else {
                PodTone::parse(bytes).map(Self::Tone)
            }
        };
        read_podxt_file(path)
            .and_then(parse)
            .map_err(|error| format!("{}: {}", path.display(), error.detail()))
    }

    fn bundle(self) -> Result<PodBundleLibrary, String> {
        match self {
            Self::Bundle(bundle) => Ok(bundle),
            Self::Tone(_) => Err("This command requires a PODxt Live bank or collection.".into()),
        }
    }

    fn tone(&self, entry: Option<Entry>) -> Result<Cow<'_, PodTone>, ToneError> {
        match (self, entry) {
            (Self::Tone(tone), None) => Ok(Cow::Borrowed(tone)),
            (Self::Bundle(bundle), Some(entry)) => {
                bundle.tone(entry.bank, entry.tone).map(Cow::Owned)
            }
            (Self::Tone(_), Some(_)) => Err(ToneError::format(
                "BANK:TONE selects an entry in a bank or collection only.",
            )),
            (Self::Bundle(_), None) => Err(ToneError::format(
                "Select a bank or collection entry with BANK:TONE.",
            )),
        }
    }

    fn edit(
        &mut self,
        entry: Option<Entry>,
        apply: impl FnOnce(&mut PodTone) -> Result<(), ToneError>,
    ) -> Result<(), ToneError> {
        match (self, entry) {
            (Self::Tone(tone), None) => apply(tone),
            (Self::Bundle(bundle), Some(entry)) => bundle.edit_tone(entry.bank, entry.tone, apply),
            (document, entry) => document.tone(entry).map(|_| ()),
        }
    }

    fn save_copy(self, output: &Path) -> Result<(), ToneError> {
        match self {
            Self::Tone(tone) => tone.save_copy(output),
            Self::Bundle(bundle) => bundle.save_copy(output),
        }
    }

    fn save_html(self, output: &Path) -> Result<(), ToneError> {
        match self {
            Self::Tone(tone) => tone.save_html(output),
            Self::Bundle(bundle) => bundle.save_html(output),
        }
    }
}

pub(super) fn print_help() -> Result<(), CommandError> {
    outputln!(
        "\nBANK:TONE and the final move position TO use one-based positions.\n\
         For writes, use --cancel in place of OUTPUT to cancel before reading any files.\n\
         Edit options may be repeated and run in order. --set accepts the displayed numeric value.\n\
         --choice accepts a choice ID from controls (decimal or 0x hexadecimal).\n\
         --whammy-heel and --whammy-toe accept normalized positions from 0 to 1.\n\
         Offline amp model changes preserve stored controls. --load-amp-defaults and\n\
         --keep-amp-settings are accepted for compatibility and have no effect on file edits.\n\
         --packs overrides the remembered mask: 1 Metal Shop, 2 Collector Classics, 4 FX Junkie, 8 Bass Expansion.\n\
         Metadata fields: song, guitarist, band, author, pickup-type, pickup-position, style, notes.\n\
         Writes create new files. Removal and EQ reset require --confirm."
    )?;
    Ok(())
}

pub(super) fn run(command: WorkbenchCommand, args: &[OsString]) -> Result<(), CommandError> {
    use WorkbenchCommand as W;
    if command == W::PodxtLibrary {
        return librarian::run(args);
    }
    let spec = command.spec();
    let usage = || CommandError::usage(format!("Usage: variax-workbench {}", spec.usage()));
    if matches!(args, [help] if help == "--help" || help == "-h") {
        outputln!("{}\n{}", usage(), spec.description)?;
        print_help()?;
        return Ok(());
    }

    match (command, args) {
        (W::PodxtInspect, [input, entry @ ..]) if entry.len() <= 1 => {
            let entry = entry
                .first()
                .map(|arg| Entry::parse(utf8(arg)?))
                .transpose()?;
            match Document::read(input) {
                Ok(document) => inspect(&document, entry),
                Err(original_error) => {
                    let mixed = read_podxt_file(Path::new(input))
                        .ok()
                        .and_then(|bytes| {
                            variax_workbench::pod_preset::MixedPodCollection::parse(&bytes).ok()
                        })
                        .ok_or(original_error)?;
                    output!(
                        "{}",
                        describe_mixed_collection(&mixed, entry).map_err(|error| error.detail())?
                    )?;
                    Ok(())
                }
            }
        }
        (W::PodxtControls, [input, options @ ..]) => {
            let (entry, options) = match options {
                [entry, rest @ ..] if entry != "--packs" && entry != "--block" => {
                    (Some(Entry::parse(utf8(entry)?)?), rest)
                }
                rest => (None, rest),
            };
            let mut packs = None;
            let mut block = None;
            for option in options.chunks(2) {
                match option {
                    [flag, value] if flag == "--packs" && packs.is_none() => {
                        packs = Some(pack_mask(value)?);
                    }
                    [flag, value] if flag == "--block" && block.is_none() => {
                        block = Some(utf8(value)?);
                    }
                    _ => return Err(usage()),
                }
            }
            controls(
                &Document::read(input)?,
                entry,
                packs.map_or_else(remembered_packs, Ok)?,
                block,
            )
        }
        (
            W::PodxtChannelActions
            | W::PodxtLiveDiagnostics
            | W::PodxtGlobalSettings
            | W::PodxtRecallComparison
            | W::PodxtStoreDestinations
            | W::PodxtStorePreview,
            _,
        ) => presentation::run(command, args),
        (W::PodxtNewTone, [output, name @ ..]) if name.len() <= 1 => {
            let name = name.first().map(utf8).transpose()?.unwrap_or("New Tone");
            let author = general_author()?;
            write(output, |path| {
                PodTone::new_podxt_tone_with_author(name, &author)?.save_copy(path)
            })
        }
        (W::PodxtNewBank | W::PodxtNewCollection, [output]) => {
            let author = general_author()?;
            write(output, |path| {
                new_podxt_bundle_with_author(command == W::PodxtNewBank, &author)?.save_copy(path)
            })
        }
        (W::PodxtConvertToLive, [input, output]) => convert_to_live(input, output),
        (W::PodxtCopy, [input, output]) => write_document(input, output, Document::save_copy),
        (W::PodxtEdit, [input, output, options @ ..]) => {
            let mut options = EditOptions::parse(options).map_err(CommandError::usage)?;
            if output != "--cancel" && !options.packs_seen {
                options.packs = remembered_packs().map_err(CommandError::refused)?;
            }
            if output != "--cancel" {
                options
                    .require_confirmation()
                    .map_err(CommandError::refused)?;
            }
            let mut fx_loop_edits = Vec::new();
            let result = write_document(input, output, |mut document, path| {
                if let Document::Tone(tone) = &mut document
                    && tone.container() == variax_workbench::pod_preset::ContainerKind::L6pa
                {
                    for key in variax_workbench::pod_preset::SOURCE_INITIALIZED_CONTROLS {
                        let _ = tone.initialize_source_read(key);
                    }
                }
                document.edit(options.entry, |tone| {
                    options.apply(tone, &mut fx_loop_edits)
                })?;
                document.save_copy(path)
            });
            if !fx_loop_edits.is_empty() {
                use variax_workbench::session_log::{self, Endpoint};
                let _log = session_log::start(variax_workbench::output_paths::log());
                let operation = Operation::begin(Endpoint::Podxt);
                for edit in fx_loop_edits {
                    edit.record(&operation, result.is_ok());
                }
                operation.finished(result.is_ok());
            }
            result
        }
        (W::PodxtExtract | W::PodxtDuplicate, [input, output, entry]) => {
            let entry = Entry::parse(utf8(entry)?)?;
            write_bundle(input, output, |mut bundle, path| match command {
                W::PodxtExtract => bundle.tone(entry.bank, entry.tone)?.save_copy(path),
                _ => {
                    bundle.duplicate_entry(entry.bank, entry.tone)?;
                    bundle.save_copy(path)
                }
            })
        }
        (W::PodxtRemove, [input, output, entry, flags @ ..]) => {
            let entry = Entry::parse(utf8(entry)?)?;
            if !matches!(flags, [flag] if flag == "--confirm") && output != "--cancel" {
                return Err(CommandError::refused(
                    "Removing a collection entry requires --confirm.",
                ));
            }
            write_bundle(input, output, |mut bundle, path| {
                bundle.remove_entry(entry.bank, entry.tone)?;
                bundle.save_copy(path)
            })
        }
        (W::PodxtMove, [input, output, from, to]) => {
            let from = Entry::parse(utf8(from)?)?;
            let to = position(utf8(to)?)?;
            write_bundle(input, output, |mut bundle, path| {
                bundle.move_entry(from.bank, from.tone, to)?;
                bundle.save_copy(path)
            })
        }
        (W::PodxtSaveSelected, [input, directory, selection @ ..]) if !selection.is_empty() => {
            librarian::save_selected(input, directory, selection)
        }
        (W::PodxtExport, [input, output]) => write_document(input, output, Document::save_html),
        (W::PodxtFiles, args) => {
            use variax_workbench::document::LibraryDirectory;
            match args {
                [action, dir, name] if action == "mkdir" => {
                    return LibraryDirectory::podxt(Path::new(dir).to_path_buf())
                        .create_folder(utf8(name)?)
                        .map_err(Into::into);
                }
                [action, dir, item, name] if action == "rename" => {
                    let view = LibraryDirectory::podxt(Path::new(dir).to_path_buf());
                    return view
                        .rename(&Path::new(dir).join(item), utf8(name)?)
                        .map(|_| ())
                        .map_err(Into::into);
                }
                [action, dir, items @ ..] if action == "delete" => {
                    return delete_files(Path::new(dir), items);
                }
                [action, ..] if action == "mkdir" || action == "rename" || action == "delete" => {
                    return Err(usage());
                }
                _ => {}
            }
            let (directory, by_type) = match args {
                [directory] => (Path::new(directory).to_path_buf(), false),
                [directory, flag] if flag == "--sort-type" => {
                    (Path::new(directory).to_path_buf(), true)
                }
                [directory, flag] if flag == "--parent" => (
                    Path::new(directory)
                        .parent()
                        .filter(|parent| !parent.as_os_str().is_empty())
                        .unwrap_or(Path::new("."))
                        .to_path_buf(),
                    false,
                ),
                _ => return Err(usage()),
            };
            let directory = directory.as_path();
            let mut files = list_podxt_files(directory).map_err(|error| error.to_string())?;
            variax_workbench::pod_preset::sort_podxt_paths(&mut files, by_type);
            for path in files {
                outputln!("{path:?}")?;
            }
            Ok(())
        }
        (W::PodxtBackupList, [directory, selection @ ..]) => {
            let (bank, selected) = match selection {
                [] => (None, None),
                [entry] => (None, Some(presentation::location(entry)?)),
                [flag, bank] if flag == "--bank" => (Some(presentation::bank(bank)?), None),
                _ => return Err(usage()),
            };
            let backup = load_complete_podxt_backup(Path::new(directory))?;
            for entry in backup.entries.into_iter().filter(|entry| {
                bank.is_none_or(|kind| entry.location.kind() == kind)
                    && selected.is_none_or(|location| entry.location == location)
            }) {
                let slot = entry.location;
                let bank = BankKind::ALL
                    .iter()
                    .position(|kind| *kind == slot.kind())
                    .expect("known bank");
                outputln!(
                    "{}:{}\t{}\t{:?}",
                    bank + 1,
                    usize::from(slot.index()) + 1,
                    slot.slot_name(),
                    entry.tone.name()
                )?;
            }
            Ok(())
        }
        (W::PodxtBackupExtract, [directory, output, entry]) => {
            let entry = Entry::parse(utf8(entry)?)?;
            write_file(output, |path| {
                let location = entry.backup_location()?;
                let backup = load_complete_podxt_backup(Path::new(directory))?;
                let entry = backup
                    .entries
                    .iter()
                    .find(|entry| entry.location == location)
                    .ok_or("Requested slot is absent from the verified backup.")?;
                podxt_tone_from_dump(&entry.tone, location.kind())
                    .and_then(|tone| tone.save_copy(path))
                    .map_err(|error| error.detail())
            })
        }
        _ => Err(usage()),
    }
}

fn delete_files(directory: &Path, args: &[OsString]) -> Result<(), CommandError> {
    use variax_workbench::session_log::{
        self, Disposition, Endpoint, Operation, PodxtAction, PodxtCommandInput,
    };
    let _log = session_log::start(variax_workbench::output_paths::log());
    let operation = Operation::begin(Endpoint::Podxt);
    operation.podxt_command(
        PodxtAction::DeleteLockerPath,
        PodxtCommandInput::Cli,
        Disposition::Accepted,
    );
    let result = delete_files_inner(directory, args, &operation);
    operation.podxt_command(
        PodxtAction::DeleteLockerPath,
        PodxtCommandInput::Cli,
        if result.is_ok() {
            Disposition::Applied
        } else {
            Disposition::Failed
        },
    );
    operation.finished(result.is_ok());
    result
}

fn delete_files_inner(
    directory: &Path,
    args: &[OsString],
    operation: &Operation,
) -> Result<(), CommandError> {
    use variax_workbench::{
        document::LibraryDirectory,
        pod_preset::{DeleteStep, FileDeleteQueue, FolderDecision},
    };
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::PodxtFiles.spec().usage()
        ))
    };
    let confirm = args
        .iter()
        .position(|arg| arg == "--confirm")
        .ok_or_else(usage)?;
    if confirm == 0 {
        return Err(usage());
    }
    let paths: Vec<_> = args[..confirm]
        .iter()
        .map(|name| directory.join(name))
        .collect();
    if paths
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        != paths.len()
    {
        return Err(CommandError::refused("Select each item only once."));
    }
    let view = LibraryDirectory::podxt(directory.to_path_buf());
    let folders: std::collections::BTreeSet<_> = paths
        .iter()
        .filter_map(|path| match view.item_is_directory(path) {
            Ok(true) => Some(Ok(path.clone())),
            Ok(false) => None,
            Err(error) => Some(Err(error)),
        })
        .collect::<Result<_, _>>()?;
    let options = &args[confirm + 1..];
    let all = matches!(options, [flag] if flag == "--include-folders");
    let choices: Vec<FolderDecision> = match options {
        [] | [_] if options.is_empty() || all => Vec::new(),
        [flag, values] if flag == "--folder-decisions" => utf8(values)?
            .split(',')
            .map(|value| match value {
                "yes" => Ok(FolderDecision::Yes),
                "yes-all" => Ok(FolderDecision::YesToAll),
                "no" => Ok(FolderDecision::No),
                "no-all" => Ok(FolderDecision::NoToAll),
                "cancel" => Ok(FolderDecision::Cancel),
                _ => Err(format!("Unknown folder decision {value:?}.")),
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(usage()),
    };
    if !folders.is_empty() && !all && choices.is_empty() {
        return Err(CommandError::refused(
            "Moving folders and their contents to the Trash requires --include-folders or --folder-decisions.",
        ));
    }
    let run = |mut trash: &mut dyn FnMut(&Path) -> Result<(), String>,
               real: bool|
     -> Result<(), CommandError> {
        let mut queue = FileDeleteQueue::new(paths.clone());
        let mut decisions = choices.iter().copied();
        loop {
            match queue.advance(|path| folders.contains(path), &mut trash) {
                DeleteStep::Folder(_) => {
                    let decision = if all {
                        FolderDecision::YesToAll
                    } else {
                        decisions.next().ok_or_else(|| {
                            CommandError::refused("Supply a decision for each folder prompt.")
                        })?
                    };
                    if real {
                        use variax_workbench::session_log::{PodxtAction, PodxtCommandInput};
                        let action = match decision {
                            FolderDecision::Yes => PodxtAction::ConfirmLockerFolder,
                            FolderDecision::YesToAll => PodxtAction::ConfirmAllLockerFolders,
                            FolderDecision::No => PodxtAction::SkipLockerFolder,
                            FolderDecision::NoToAll => PodxtAction::SkipAllLockerFolders,
                            FolderDecision::Cancel => PodxtAction::CancelLockerDelete,
                        };
                        operation.podxt_command(
                            action,
                            PodxtCommandInput::Cli,
                            if decision == FolderDecision::Cancel {
                                Disposition::Cancelled
                            } else {
                                Disposition::Applied
                            },
                        );
                    }
                    if queue.decide(decision, &mut trash) == DeleteStep::Cancelled {
                        break;
                    }
                }
                DeleteStep::Finished => break,
                DeleteStep::Cancelled => unreachable!(),
            }
        }
        if decisions.next().is_some() {
            return Err(CommandError::refused("Unused folder decisions."));
        }
        if queue.errors().is_empty() {
            Ok(())
        } else {
            Err(queue.errors().join("\n").into())
        }
    };
    run(&mut |_| Ok(()), false)?;
    run(&mut |path| view.delete(&[path.to_path_buf()]), true)
}

fn convert_to_live(input: &OsString, output: &OsString) -> Result<(), CommandError> {
    use variax_workbench::session_log::{
        self, Disposition, Endpoint, Operation, PodxtAction, PodxtCommandInput,
    };

    let _log = session_log::start(variax_workbench::output_paths::log());
    let operation = Operation::begin(Endpoint::Podxt);
    let record = |disposition| {
        operation.podxt_command(
            PodxtAction::ConvertToneToLive,
            PodxtCommandInput::Cli,
            disposition,
        );
    };
    if output == "--cancel" {
        record(Disposition::Cancelled);
        return super::files::cancelled();
    }

    record(Disposition::Accepted);
    let result = write(output, |path| {
        PodTone::parse(read_podxt_file(Path::new(input))?)?
            .into_live_target()
            .save_copy(path)
    });
    record(if result.is_ok() {
        Disposition::Applied
    } else {
        Disposition::Failed
    });
    operation.finished(result.is_ok());
    result
}

fn write(
    output: &OsString,
    save: impl FnOnce(&Path) -> Result<(), ToneError>,
) -> Result<(), CommandError> {
    write_file(output, |path| save(path).map_err(|error| error.detail()))
}

fn write_file(
    output: &OsString,
    save: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), CommandError> {
    if output == "--cancel" {
        return super::files::cancelled();
    }
    Ok(save(Path::new(output))?)
}

fn write_document(
    input: &OsString,
    output: &OsString,
    save: impl FnOnce(Document, &Path) -> Result<(), ToneError>,
) -> Result<(), CommandError> {
    write_file(output, |path| {
        save(Document::read(input)?, path).map_err(|error| error.detail())
    })
}

fn write_bundle(
    input: &OsString,
    output: &OsString,
    save: impl FnOnce(PodBundleLibrary, &Path) -> Result<(), ToneError>,
) -> Result<(), CommandError> {
    write_file(output, |path| {
        save(Document::read(input)?.bundle()?, path).map_err(|error| error.detail())
    })
}

fn inspect(document: &Document, entry: Option<Entry>) -> Result<(), CommandError> {
    if let Document::Bundle(bundle) = document
        && entry.is_none()
    {
        output!(
            "{}",
            describe_bundle(bundle).map_err(|error| error.detail())?
        )?;
    } else {
        output!(
            "{}",
            describe_tone(
                document
                    .tone(entry)
                    .map_err(|error| error.detail())?
                    .as_ref()
            )
            .map_err(|error| error.detail())?
        )?;
    }
    Ok(())
}

pub(super) fn describe_mixed_collection(
    collection: &variax_workbench::pod_preset::MixedPodCollection,
    entry: Option<Entry>,
) -> Result<String, ToneError> {
    let mut output = String::from("family\tMixed PODxt (read-only)\nformat\tFORM/L6CO\n");
    if let Some(entry) = entry {
        let tone = collection
            .banks()
            .get(entry.bank)
            .and_then(|bank| bank.entries.get(entry.tone))
            .ok_or_else(|| ToneError::format("bank or tone is outside the collection"))?;
        writeln!(
            output,
            "{}:{}\t{:?}\t{}\t{:08x}\tFORM/{}",
            entry.bank + 1,
            entry.tone + 1,
            tone.name,
            tone.target_name,
            tone.target,
            tone.form
        )
        .unwrap();
    } else {
        for (bank, group) in collection.banks().iter().enumerate() {
            for (slot, tone) in group.entries.iter().enumerate() {
                writeln!(
                    output,
                    "{}:{}\t{:?}\t{}\t{:08x}\tFORM/{}",
                    bank + 1,
                    slot + 1,
                    tone.name,
                    tone.target_name,
                    tone.target,
                    tone.form
                )
                .unwrap();
            }
        }
    }
    Ok(output)
}

pub(super) fn describe_bundle(bundle: &PodBundleLibrary) -> Result<String, ToneError> {
    let tag = if &bundle.as_bytes()[8..12] == b"L6BA" {
        "L6BA"
    } else {
        "L6CO"
    };
    let mut output = format!(
        "family\tPODxt Live\nformat\tFORM/{tag}\nbanks\t{}\ntones\t{}\n",
        bundle.bank_count(),
        bundle.entry_count()
    );
    for index in 0..bundle.entry_count() {
        let (bank, tone) = bundle.entry_location(index).expect("parsed entry");
        let location = bundle.entry_label(bank, tone).expect("parsed bank");
        let entry = bundle.tone(bank, tone)?;
        let name = entry.name();
        writeln!(output, "{}:{}\t{location:?}\t{name:?}", bank + 1, tone + 1).unwrap();
    }
    Ok(output)
}

pub(super) fn describe_tone(tone: &PodTone) -> Result<String, ToneError> {
    let mut output = format!(
        "family\t{}\nformat\tFORM/{}\nname\t{:?}\ndevice\t{:08x}\nversion\t{:08x}\n",
        tone.target_label(),
        tone.container().tag(),
        tone.name(),
        tone.device_id(),
        tone.device_version(),
    );
    for field in PodMetadata::ALL {
        if let Some(value) = tone.metadata(field)? {
            writeln!(output, "{}\t{value:?}", field.label()).unwrap();
        }
    }
    Ok(output)
}

fn controls(
    document: &Document,
    entry: Option<Entry>,
    packs: u8,
    block: Option<&str>,
) -> Result<(), CommandError> {
    output!(
        "{}",
        describe_controls(
            document
                .tone(entry)
                .map_err(|error| error.detail())?
                .as_ref(),
            packs,
            block
        )
        .map_err(|error| error.detail())?
    )?;
    Ok(())
}

pub(super) fn describe_controls(
    tone: &PodTone,
    packs: u8,
    block: Option<&str>,
) -> Result<String, ToneError> {
    let controls: Vec<_> = tone
        .editor_read_controls(packs)
        .into_iter()
        .filter(|row| block.is_none_or(|block| row.parameter.block.eq_ignore_ascii_case(block)))
        .collect();
    if controls.is_empty()
        && let Some(block) = block
    {
        return Err(ToneError::format(format!(
            "No editable controls in block {block:?} for this tone"
        )));
    }
    let mut output = String::from("key\tblock\tlabel\tvalue\trange or choices\n");
    for control in controls {
        let value = control
            .bits
            .map(|bits| {
                let whammy = match control.parameter.key.as_str() {
                    "STOMP_PARAM3" => Some(StompWhammyKnob::Heel),
                    "STOMP_PARAM4" => Some(StompWhammyKnob::Toe),
                    _ => None,
                };
                if let Some(knob) = whammy
                    && let Ok(position) = tone.stomp_whammy_knob_position(knob)
                    && let Some(label) =
                        variax_workbench::pod_preset::whammy_interval_display(position)
                    && let Some(mapped) = control.displayed(bits)
                {
                    return format!("{mapped} (Line6Edit: {label})");
                }
                if control.parameter.key == "STOMP_PARAM2"
                    && tone.stomp_harmony_1m335_selection().is_ok()
                {
                    return match StompHarmony1M335Selection::display_for_bits(bits) {
                        variax_workbench::pod_preset::StompHarmonyDisplay::Unique(choice) => {
                            format!("{bits:#x} ({})", choice.label())
                        }
                        variax_workbench::pod_preset::StompHarmonyDisplay::Ambiguous => {
                            format!("{bits:#x} (ambiguous HARMONY_1M335)")
                        }
                        variax_workbench::pod_preset::StompHarmonyDisplay::NoMatch => {
                            format!("{bits:#x}")
                        }
                    };
                }
                if control.parameter.key == "STOMP_PARAM3"
                    && tone.stomp_harmony_1457_selection().is_ok()
                {
                    return match StompHarmony1457Selection::display_for_bits(bits) {
                        variax_workbench::pod_preset::StompHarmonyDisplay::Unique(choice) => {
                            format!("{bits:#x} ({})", choice.label())
                        }
                        variax_workbench::pod_preset::StompHarmonyDisplay::Ambiguous => {
                            format!("{bits:#x} (ambiguous HARMONY_1457)")
                        }
                        variax_workbench::pod_preset::StompHarmonyDisplay::NoMatch => {
                            format!("{bits:#x}")
                        }
                    };
                }
                if control.parameter.key == "STOMP_PARAM2" && tone.stomp_wave_selection().is_ok() {
                    return match StompWaveSelection::display_for_bits(bits) {
                        variax_workbench::pod_preset::StompWaveDisplay::Unique(choice) => {
                            format!("{bits:#x} ({})", choice.label())
                        }
                        variax_workbench::pod_preset::StompWaveDisplay::Ambiguous => {
                            format!("{bits:#x} (ambiguous SYNWAVE)")
                        }
                        variax_workbench::pod_preset::StompWaveDisplay::NoMatch => {
                            format!("{bits:#x}")
                        }
                    };
                }
                if control.parameter.key == "DELAY_PARAM3" && tone.delay_heads_selection().is_ok() {
                    return match DelayHeadsSelection::display_for_bits(bits) {
                        variax_workbench::pod_preset::DelayHeadsDisplay::Unique(choice) => {
                            format!("{bits:#x} ({})", choice.label())
                        }
                        variax_workbench::pod_preset::DelayHeadsDisplay::Ambiguous => {
                            format!("{bits:#x} (ambiguous HEADS)")
                        }
                        variax_workbench::pod_preset::DelayHeadsDisplay::NoMatch => {
                            format!("{bits:#x}")
                        }
                    };
                }
                if control.parameter.key == "DELAY_PARAM4" && tone.delay_bits_selection().is_ok() {
                    return match DelayBitsSelection::display_for_bits(bits) {
                        variax_workbench::pod_preset::DelayBitsDisplay::Unique(choice) => {
                            format!("{bits:#x} ({})", choice.label())
                        }
                        variax_workbench::pod_preset::DelayBitsDisplay::Ambiguous => {
                            format!("{bits:#x} (ambiguous BITS)")
                        }
                        variax_workbench::pod_preset::DelayBitsDisplay::NoMatch => {
                            format!("{bits:#x}")
                        }
                    };
                }
                if control.choices.is_empty()
                    && let Some(number) = control.displayed(bits)
                {
                    return number.to_string();
                }
                format!("{bits:#x}")
            })
            .unwrap_or_else(|| "-".into());
        let value = if control.source_initialized {
            format!("{value} (initialized; not stored)")
        } else {
            value
        };
        let domain = if control.choices.is_empty() {
            control
                .display_range()
                .map(|[min, max]| format!("{min}..{max}"))
                .unwrap_or_default()
        } else {
            control
                .choices
                .iter()
                .map(|(id, label)| format!("{id:#x}={label}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        writeln!(
            output,
            "{}\t{}\t{}\t{value}\t{domain}",
            control.parameter.key,
            control.parameter.block,
            control.label()
        )
        .unwrap();
    }
    Ok(output)
}

#[derive(Default)]
pub(super) struct EditOptions<'a> {
    pub(super) entry: Option<Entry>,
    pub(super) packs: u8,
    packs_seen: bool,
    confirmed: bool,
    pub(super) edits: Vec<Edit<'a>>,
}

pub(super) enum Edit<'a> {
    Name(&'a str),
    Metadata(PodMetadata, &'a str),
    Set(&'a str, f64),
    Choice(&'a str, u32),
    Whammy(StompWhammyKnob, f32),
    ResetEq,
}

pub(super) struct FxLoopEdit {
    available: bool,
    old: Option<bool>,
    on: bool,
}

impl Edit<'_> {
    pub(super) fn fx_loop_edit(&self, tone: &PodTone) -> Option<FxLoopEdit> {
        let Self::Choice("FXLOOP_ENABLE", bits @ 0..=1) = *self else {
            return None;
        };
        let row = tone.editor_control("FXLOOP_ENABLE", 0);
        Some(FxLoopEdit {
            available: row.is_some(),
            old: row.and_then(|row| match row.bits {
                Some(0) => Some(false),
                Some(1) => Some(true),
                _ => None,
            }),
            on: bits == 1,
        })
    }
}

impl FxLoopEdit {
    pub(super) fn record(self, operation: &Operation, succeeded: bool) {
        let disposition = if !self.available {
            Disposition::Blocked
        } else if !succeeded {
            Disposition::Failed
        } else if self.old == Some(self.on) {
            Disposition::NoOp
        } else {
            Disposition::Applied
        };
        operation.podxt_file_control(
            PodxtFileControl::FxLoopEnable,
            PodxtGesture::Switch(PodxtInput::Other),
            self.old.map(PodxtEditValue::Switch),
            PodxtEditValue::Switch(self.on),
            disposition,
        );
    }
}

impl<'a> EditOptions<'a> {
    pub(super) fn parse(mut args: &'a [OsString]) -> Result<Self, String> {
        let mut options = Self::default();
        while let Some((flag, remaining)) = args.split_first() {
            let take = |count| {
                remaining
                    .get(..count)
                    .map(|values| (values, &remaining[count..]))
                    .ok_or_else(|| format!("Missing argument for {}", flag.to_string_lossy()))
            };
            args = match utf8(flag)? {
                "--entry" if options.entry.is_none() => {
                    let (values, rest) = take(1)?;
                    options.entry = Some(Entry::parse(utf8(&values[0])?)?);
                    rest
                }
                "--packs" if !options.packs_seen => {
                    let (values, rest) = take(1)?;
                    options.packs = pack_mask(&values[0])?;
                    options.packs_seen = true;
                    rest
                }
                "--load-amp-defaults" | "--keep-amp-settings" => remaining,
                "--confirm" => {
                    options.confirmed = true;
                    remaining
                }
                "--reset-eq" => {
                    options.edits.push(Edit::ResetEq);
                    remaining
                }
                "--name" => {
                    let (values, rest) = take(1)?;
                    options.edits.push(Edit::Name(utf8(&values[0])?));
                    rest
                }
                "--whammy-heel" | "--whammy-toe" => {
                    let (values, rest) = take(1)?;
                    let knob = if utf8(flag)? == "--whammy-heel" {
                        StompWhammyKnob::Heel
                    } else {
                        StompWhammyKnob::Toe
                    };
                    options
                        .edits
                        .push(Edit::Whammy(knob, parse_number(utf8(&values[0])?)?));
                    rest
                }
                "--metadata" | "--set" | "--choice" => {
                    let (values, rest) = take(2)?;
                    let key = utf8(&values[0])?;
                    let value = utf8(&values[1])?;
                    let edit = match utf8(flag)? {
                        "--metadata" => Edit::Metadata(metadata_field(key)?, value),
                        "--set" => Edit::Set(key, parse_display_number(value)?),
                        _ => Edit::Choice(key, unsigned(value)?),
                    };
                    options.edits.push(edit);
                    rest
                }
                flag => return Err(format!("Unknown or repeated edit option {flag}")),
            };
        }
        if options.edits.is_empty() {
            return Err("Specify at least one edit. See 'podxt edit --help'.".into());
        }
        Ok(options)
    }

    fn apply(
        &self,
        tone: &mut PodTone,
        fx_loop_edits: &mut Vec<FxLoopEdit>,
    ) -> Result<(), ToneError> {
        for edit in &self.edits {
            fx_loop_edits.extend(edit.fx_loop_edit(tone));
            self.apply_edit(tone, edit)?;
        }
        Ok(())
    }

    pub(super) fn require_confirmation(&self) -> Result<(), String> {
        if !self.confirmed && self.edits.iter().any(|edit| matches!(edit, Edit::ResetEq)) {
            return Err("Resetting EQ requires --confirm.".into());
        }
        Ok(())
    }

    pub(super) fn apply_edit(
        &self,
        tone: &mut PodTone,
        edit: &Edit<'_>,
    ) -> Result<PodModelChange, ToneError> {
        match *edit {
            Edit::Name(name) => {
                if name != tone.name() {
                    tone.rename(name)?;
                }
            }
            Edit::Metadata(field, value) => tone.set_metadata(field, value)?,
            Edit::Set(key, value) => {
                let row = tone
                    .editor_control(key, self.packs)
                    .ok_or_else(|| ToneError::format(format!("Control {key} is unavailable")))?;
                if !row.choices.is_empty() || row.parameter.catalog.is_some() {
                    return Err(ToneError::format(format!("Use --choice for {key}")));
                }
                let bits = row.bits_from_display(value).ok_or_else(|| {
                    ToneError::format(format!("Value is outside the editor domain for {key}"))
                })?;
                tone.set_table_parameter(key, bits)?;
            }
            Edit::Choice(key, id) => {
                let row = tone
                    .editor_control(key, self.packs)
                    .ok_or_else(|| ToneError::format(format!("Control {key} is unavailable")))?;
                if row.parameter.catalog.is_some() {
                    if !row.choices.iter().any(|(choice, _)| *choice == id) {
                        return Err(ToneError::format(
                            "Model is outside the catalog or requires an installed pack",
                        ));
                    }
                    return tone.select_editor_model(key, id, self.packs);
                } else if row.choices.is_empty() {
                    return Err(ToneError::format(format!(
                        "Use --set for numeric control {key}"
                    )));
                } else if key == "DELAY_PARAM3"
                    && tone.models().iter().any(|model| {
                        model.slot == 0x0002_0005
                            && matches!(model.model_id, 0x0202_0005 | 0x0202_000c)
                    })
                {
                    let choice = DelayHeadsSelection::from_float_bits(id).ok_or_else(|| {
                        ToneError::format("Delay Heads choice is outside the editor domain")
                    })?;
                    tone.set_delay_heads_selection(choice)?;
                } else if key == "DELAY_PARAM4"
                    && tone
                        .models()
                        .iter()
                        .any(|model| model.slot == 0x0002_0005 && model.model_id == 0x0202_000d)
                {
                    let choice = DelayBitsSelection::from_float_bits(id).ok_or_else(|| {
                        ToneError::format("Delay Bits choice is outside the editor domain")
                    })?;
                    tone.set_delay_bits_selection(choice)?;
                } else if key == "STOMP_PARAM2"
                    && tone.models().iter().any(|model| {
                        model.slot == 0x0002_0003
                            && STOMP_SYNTH_WAVE_MODEL_IDS.contains(&model.model_id)
                    })
                {
                    let choice = StompWaveSelection::ALL
                        .into_iter()
                        .find(|choice| choice.float_bits() == id)
                        .ok_or_else(|| {
                            ToneError::format("Stomp Wave choice is outside the editor domain")
                        })?;
                    tone.set_stomp_wave_selection(choice)?;
                } else if matches!(key, "STOMP_PARAM2" | "STOMP_PARAM3")
                    && tone
                        .models()
                        .iter()
                        .any(|model| model.slot == 0x0002_0003 && model.model_id == 0x020a_0009)
                {
                    if key == "STOMP_PARAM2" {
                        let choice = StompHarmony1M335Selection::ALL
                            .into_iter()
                            .find(|choice| choice.float_bits() == id)
                            .ok_or_else(|| {
                                ToneError::format(
                                    "Stomp Harmony choice is outside the editor domain",
                                )
                            })?;
                        tone.set_stomp_harmony_1m335_selection(choice)?;
                    } else {
                        let choice = StompHarmony1457Selection::ALL
                            .into_iter()
                            .find(|choice| choice.float_bits() == id)
                            .ok_or_else(|| {
                                ToneError::format(
                                    "Stomp Harmony choice is outside the editor domain",
                                )
                            })?;
                        tone.set_stomp_harmony_1457_selection(choice)?;
                    }
                } else {
                    tone.set_table_parameter(key, id)?;
                }
            }
            Edit::Whammy(knob, position) => tone.set_stomp_whammy_knob_position(knob, position)?,
            Edit::ResetEq => tone.reset_podxt_eq()?,
        }
        Ok(PodModelChange::default())
    }
}

fn utf8(value: &OsString) -> Result<&str, String> {
    value
        .to_str()
        .ok_or_else(|| "this argument must be valid Unicode".into())
}

fn parse_number<T: FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("Invalid number {text:?}"))
}

fn parse_display_number(text: &str) -> Result<f64, String> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("nan") && trimmed != "NaN"
        || matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "inf" | "+inf" | "-inf"
        )
        || (trimmed.to_ascii_lowercase().contains("infinity")
            && !matches!(trimmed, "Infinity" | "+Infinity" | "-Infinity"))
    {
        return Err(format!("Invalid number {text:?}"));
    }
    let numeric = trimmed
        .strip_suffix(['d', 'D', 'f', 'F'])
        .unwrap_or(trimmed);
    parse_number(numeric)
}

fn unsigned(text: &str) -> Result<u32, String> {
    match text.strip_prefix("0x") {
        Some(hex) => {
            u32::from_str_radix(hex, 16).map_err(|_| format!("Invalid choice or mask {text:?}"))
        }
        None => parse_number(text),
    }
}

pub(super) fn pack_mask(value: &OsString) -> Result<u8, String> {
    let value = unsigned(utf8(value)?)?;
    if value > 15 {
        return Err("Pack mask must be in 0..15.".into());
    }
    Ok(value as u8)
}

fn metadata_field(key: &str) -> Result<PodMetadata, String> {
    PodMetadata::ALL
        .into_iter()
        .find(|field| field.label().to_ascii_lowercase().replace(' ', "-") == key)
        .ok_or_else(|| format!("Unknown metadata field {key:?}"))
}
