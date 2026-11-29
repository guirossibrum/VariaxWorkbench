use super::*;
use variax_workbench::pod_preset::{new_empty_podxt_collection, save_selected_podxt_tones};

const HELP: &str = "podxt library new OUTPUT
podxt library browse INPUT [BANK:TONE]
podxt library preview INPUT BANK:TONE
podxt library close INPUT | --cancel
podxt library add-folder INPUT OUTPUT NAME
podxt library rename INPUT OUTPUT BANK[:TONE] NAME
podxt library delete INPUT OUTPUT BANK[:TONE]... --confirm
podxt library unlock INPUT OUTPUT --confirm
podxt library insert INPUT OUTPUT BANK:POSITION TONE_FILE
podxt library paste INPUT OUTPUT BANK:TONE TONE_FILE --confirm
podxt library move INPUT OUTPUT BANK[:TONE] BANK[:POSITION]
podxt library move-tones INPUT OUTPUT FOLDER BANK:TONE...
podxt library swap INPUT OUTPUT TARGET_TONE SOURCE_TONE...
podxt library export INPUT OUTPUT
podxt save-selected INPUT DIRECTORY BANK:TONE...
All positions are one-based. Use --cancel as OUTPUT to cancel an edit.";

pub(super) fn run(args: &[OsString]) -> Result<(), CommandError> {
    match args {
        [help] if help == "--help" || help == "-h" => {
            outputln!("{HELP}")?;
            Ok(())
        }
        [action, output] if action == "new" => {
            write(output, |path| new_empty_podxt_collection()?.save_copy(path))
        }
        [action, input, entries @ ..]
            if (action == "browse" || action == "preview") && entries.len() <= 1 =>
        {
            let document = Document::read(input)?;
            let entry = entries
                .first()
                .map(|entry| Entry::parse(utf8(entry)?))
                .transpose()?;
            if action == "preview" && entry.is_none() {
                return Err(CommandError::usage(HELP));
            }
            let bundle = document.bundle()?;
            if let Some(entry) = entry {
                output!(
                    "{}",
                    describe_tone(
                        &bundle
                            .tone(entry.bank, entry.tone)
                            .map_err(|error| error.detail())?
                    )
                    .map_err(|error| error.detail())?
                )?;
            } else {
                for bank in 0..bundle.bank_count() {
                    outputln!(
                        "bank {}\t{:?}",
                        bank + 1,
                        bundle.bank_name(bank).unwrap_or_default()
                    )?;
                }
                output!(
                    "{}",
                    describe_bundle(&bundle).map_err(|error| error.detail())?
                )?;
            }
            Ok(())
        }
        [action, input] if action == "close" => {
            if input != "--cancel" {
                Document::read(input)?.bundle()?;
            }
            Ok(())
        }
        [action, input, output, params @ ..] => {
            let action = utf8(action)?;
            let args = params.iter().map(utf8).collect::<Result<Vec<_>, _>>()?;
            write_bundle(input, output, |mut bundle, path| {
                if action == "export" && args.is_empty() {
                    return bundle.save_html(path);
                }
                apply(&mut bundle, action, &args)?;
                bundle.save_copy(path)
            })
        }
        _ => Err(CommandError::usage(HELP)),
    }
}

pub(super) fn save_selected(
    input: &OsString,
    directory: &OsString,
    selection: &[OsString],
) -> Result<(), CommandError> {
    if directory == "--cancel" {
        return Ok(());
    }
    let bundle = Document::read(input)?.bundle()?;
    let tones = selection
        .iter()
        .map(|entry| {
            let entry = Entry::parse(utf8(entry)?)?;
            bundle
                .tone(entry.bank, entry.tone)
                .map_err(|error| error.detail())
        })
        .collect::<Result<Vec<_>, _>>()?;
    for path in
        save_selected_podxt_tones(Path::new(directory), &tones).map_err(|error| error.detail())?
    {
        outputln!("{}", path.display())?;
    }
    Ok(())
}

fn apply(bundle: &mut PodBundleLibrary, action: &str, args: &[&str]) -> Result<(), ToneError> {
    let entry = |value| Entry::parse(value).map_err(ToneError::format);
    let position = |value| position(value).map_err(ToneError::format);
    let tone = |file| read_podxt_file(Path::new(file)).and_then(PodTone::parse);
    match (action, args) {
        ("add-folder", [name]) => bundle.add_folder(name),
        ("rename", [target, name]) => {
            if target.contains(':') {
                let target = entry(target)?;
                bundle.rename_library_tone(target.bank, target.tone, name)
            } else {
                bundle.rename_folder(position(target)?, name)
            }
        }
        ("delete", [targets @ .., "--confirm"]) if !targets.is_empty() => {
            let targets = targets
                .iter()
                .map(|target| {
                    if target.contains(':') {
                        let target = entry(target)?;
                        Ok((target.bank, Some(target.tone)))
                    } else {
                        Ok((position(target)?, None))
                    }
                })
                .collect::<Result<Vec<_>, ToneError>>()?;
            bundle.delete_library_items(targets).map(|_| ())
        }
        ("unlock", ["--confirm"]) => bundle.unlock(),
        ("insert", [target, file]) => {
            let target = entry(target)?;
            bundle.insert_tone(target.bank, target.tone, &tone(file)?)
        }
        ("paste", [target, file, "--confirm"]) => {
            let target = entry(target)?;
            bundle.copy_tone_to(target.bank, target.tone, &tone(file)?)
        }
        ("move", [from, to]) if from.contains(':') => {
            let from = entry(from)?;
            let to = entry(to)?;
            bundle.move_tone_to_folder(from.bank, from.tone, to.bank, to.tone)
        }
        ("move", [from, to]) => bundle.move_folder(position(from)?, position(to)?),
        ("move-tones", [target, sources @ ..]) if !sources.is_empty() => {
            let sources = sources
                .iter()
                .map(|source| entry(source).map(|entry| (entry.bank, entry.tone)))
                .collect::<Result<Vec<_>, _>>()?;
            bundle.move_selected_tones(&sources, position(target)?)
        }
        ("swap", [target, sources @ ..]) if !sources.is_empty() => {
            let target = entry(target)?;
            let sources = sources
                .iter()
                .map(|source| entry(source).map(|entry| (entry.bank, entry.tone)))
                .collect::<Result<Vec<_>, _>>()?;
            bundle.swap_selected_tones(&sources, (target.bank, target.tone))
        }
        ("paste" | "unlock" | "delete", _) => {
            Err(ToneError::format("Supply --confirm and a valid selection."))
        }
        _ => Err(ToneError::format(HELP)),
    }
}
