use std::{ffi::OsString, fmt::Write as _, path::Path, slice};
use variax_workbench::{
    bundle::BundleFile,
    cli_actions::WorkbenchCommand as W,
    document::{EditorDocument, save_new},
    preset::{PresetFile, PresetText},
};

use super::{files::cancelled, legacy::parse_id};

pub(super) fn print_help() {
    println!(
        "\nBANK and SLOT are zero-based decimal indices from 'variax inspect'.\n\
         SLOT_HEX, MODEL_HEX and PARAM_HEX use the IDs from a model's inspection.\n\
         edit options (applied in order):\n\
         \x20 --name NAME | --author AUTHOR | --notes NOTES\n\
         \x20 --model SLOT_HEX MODEL_HEX | --enable SLOT_HEX on|off\n\
         \x20 --set SLOT_HEX PARAM_HEX int|float VALUE\n\
         \x20 --bank-name BANK NAME | --append-default BANK AUTHOR\n\
         \x20 --keep-controls preserves electrical values during pickup model changes.\n\
         Use --slot before the edits to select the model in a bank or collection.\n\
         --output creates a new file. --save --confirm replaces the opened file if eligible.\n\
         --cancel exits before opening or writing any files."
    );
}

pub(super) fn run(command: W, args: &[OsString]) -> Result<(), String> {
    let usage = || format!("Usage: variax-workbench {}", command.spec().usage());
    match (command, args) {
        (W::VariaxInspect, [input]) => inspect(Path::new(input), None),
        (W::VariaxInspect, [input, flag, bank, slot]) if flag == "--slot" => {
            inspect(Path::new(input), Some(position(bank, slot)?))
        }
        (W::VariaxExtract, [input, bank, slot, output]) => {
            let (bank, slot) = position(bank, slot)?;
            if output == "--cancel" {
                return cancelled();
            }
            let mut document = EditorDocument::open(Path::new(input))?;
            document.select(bank, slot)?;
            save_new(
                Path::new(output),
                document.selected_slot_model()?.as_bytes(),
            )
        }
        (W::VariaxReplace, [_, bank, slot, _, cancel]) if cancel == "--cancel" => {
            position(bank, slot)?;
            cancelled()
        }
        (W::VariaxReplace, [input, bank, slot, model, output, flag])
            if flag == "--confirm" && output != "--cancel" =>
        {
            let (bank, slot) = position(bank, slot)?;
            let mut document = EditorDocument::open(Path::new(input))?;
            document.select(bank, slot)?;
            let replacement = document.read_slot_replacement(Path::new(model))?;
            document.replace_slot_model(replacement)?;
            document.save_copy(Path::new(output))
        }
        (W::VariaxReplace, [_, _, _, _, _]) => {
            Err(format!("Replacing a slot requires --confirm.\n{}", usage()))
        }
        (W::VariaxEdit, [input, options @ ..]) => edit(Path::new(input), options),
        (W::VariaxNew, [kind, output]) => create(kind, output, ""),
        (W::VariaxNew, [kind, output, flag, author]) if flag == "--author" => {
            create(kind, output, unicode(author, "author")?)
        }
        _ => Err(usage()),
    }
}

fn inspect(path: &Path, selection: Option<(usize, usize)>) -> Result<(), String> {
    let mut document = EditorDocument::open(path)?;
    if let Some((bank, slot)) = selection {
        document.select(bank, slot)?;
    }
    print!("{}", describe(&document, selection.is_some()));
    Ok(())
}

pub(super) fn describe(document: &EditorDocument, show_slot: bool) -> String {
    if !show_slot && let Some(bundle) = document.bundle() {
        return bundle.summary();
    }
    let Some(preset) = document.selected_preset() else {
        return "No model is selected.\n".into();
    };
    let mut output = preset.summary();
    for (label, field) in [("author", PresetText::Author), ("notes", PresetText::Notes)] {
        if let Ok(value) = preset.metadata(field) {
            writeln!(output, "{label}\t{value:?}").unwrap();
        }
    }
    output
}

fn create(kind: &OsString, output: &OsString, author: &str) -> Result<(), String> {
    let kind = unicode(kind, "document kind")?;
    validate_new(kind, author)?;
    if output == "--cancel" {
        return cancelled();
    }
    create_new(kind, Path::new(output), author)
}

fn validate_new(kind: &str, author: &str) -> Result<(), String> {
    if !matches!(kind, "model" | "bank" | "collection") {
        return Err("Choose model, bank or collection.".into());
    }
    if kind == "collection" && !author.is_empty() {
        return Err("An empty collection has no model author.".into());
    }
    Ok(())
}

pub(super) fn create_new(kind: &str, output: &Path, author: &str) -> Result<(), String> {
    validate_new(kind, author)?;
    match kind {
        "model" => save_new(
            output,
            PresetFile::default_legacy_model_with_author(author)?.as_bytes(),
        ),
        "bank" => save_new(
            output,
            BundleFile::new_default_bundle_with_author(author)?.as_bytes(),
        ),
        "collection" => save_new(output, BundleFile::new_collection()?.as_bytes()),
        _ => unreachable!("validated kind"),
    }
}

enum Destination<'a> {
    Copy(&'a Path),
    Save,
    Cancel,
}

pub(super) enum ModelEdit<'a> {
    Name(&'a str),
    Text(PresetText, &'a str),
    Model(u32, u32),
    Enable(u32, bool),
    Parameter(u32, u32, u32, u32),
}

impl ModelEdit<'_> {
    fn apply(self, preset: &mut PresetFile, auto_controls: bool) -> Result<(), String> {
        match self {
            Self::Name(name) => preset.rename(name),
            Self::Text(field, value) => preset.set_metadata(field, value),
            Self::Model(slot, id) => preset.select_editor_model(slot, id, auto_controls),
            Self::Enable(slot, enabled) => preset.set_enabled(slot, enabled),
            Self::Parameter(slot, id, kind, bits) => preset.set_parameter(slot, id, kind, bits),
        }
    }
}

pub(super) enum Edit<'a> {
    Model(ModelEdit<'a>),
    BankName(usize, &'a str),
    AppendDefault(usize, &'a str),
}

fn edit(input: &Path, options: &[OsString]) -> Result<(), String> {
    let mut options = options.iter();
    let selection = if options
        .as_slice()
        .first()
        .is_some_and(|arg| arg == "--slot")
    {
        options.next();
        Some(position(
            next(&mut options, "bank index")?,
            next(&mut options, "slot index")?,
        )?)
    } else {
        None
    };
    let mut edits = Vec::new();
    let mut auto_controls = true;
    let mut confirm = false;
    let mut destination = None;
    while let Some(option) = options.next() {
        let target = match unicode(option, "edit option")? {
            "--output" => {
                let output = next(&mut options, "output file")?;
                if output.as_encoded_bytes().starts_with(b"--") {
                    return Err(
                        "expected a path after --output (use ./ for a name starting with --)"
                            .into(),
                    );
                }
                Destination::Copy(Path::new(output))
            }

            "--save" => Destination::Save,
            "--cancel" => Destination::Cancel,
            "--confirm" if !confirm => {
                confirm = true;
                continue;
            }
            "--keep-controls" => {
                auto_controls = false;
                continue;
            }
            option => {
                edits.push(parse_edit(option, &mut options)?);
                continue;
            }
        };
        if destination.replace(target).is_some() {
            return Err("Choose exactly one of --output, --save or --cancel.".into());
        }
    }
    let destination = destination.ok_or("Choose --output, --save or --cancel.")?;
    match destination {
        Destination::Save if !confirm => return Err("In-place Save requires --confirm.".into()),
        Destination::Save => (),
        _ if confirm => return Err("--confirm is only used with in-place --save.".into()),
        Destination::Cancel => return cancelled(),
        Destination::Copy(_) => (),
    }
    if selection.is_some() && edits.iter().any(|edit| !matches!(edit, Edit::Model(_))) {
        return Err("Run bank and folder edits separately from --slot model edits.".into());
    }
    let mut document = EditorDocument::open(input)?;
    if let Some((bank, slot)) = selection {
        document.select(bank, slot)?;
    } else if document.bundle().is_some() && edits.iter().any(|edit| matches!(edit, Edit::Model(_)))
    {
        return Err("Select a model in the bank or collection with --slot BANK SLOT.".into());
    }
    for edit in edits {
        edit.apply(&mut document, auto_controls)?;
    }
    match destination {
        Destination::Copy(output) => document.save_copy(output),
        Destination::Save => document.save_open_file(input),
        Destination::Cancel => unreachable!("cancellation handled before opening the document"),
    }
}

impl Edit<'_> {
    pub(super) fn apply(
        self,
        document: &mut EditorDocument,
        auto_controls: bool,
    ) -> Result<(), String> {
        match self {
            Self::Model(edit) => document.apply(|preset| edit.apply(preset, auto_controls)),
            Self::BankName(bank, name) => {
                document.select_bank(bank)?;
                document.rename_selected_bank(name)
            }
            Self::AppendDefault(bank, author) => {
                document.select_bank(bank)?;
                document
                    .append_collection_model(PresetFile::default_legacy_model_with_author(author)?)
            }
        }
    }
}

pub(super) fn parse_edit<'a>(
    option: &str,
    args: &mut slice::Iter<'a, OsString>,
) -> Result<Edit<'a>, String> {
    let mut text = |label| next(args, label).and_then(|arg| unicode(arg, label));
    let edit = match option {
        "--name" => ModelEdit::Name(text("model name")?),
        "--author" => ModelEdit::Text(PresetText::Author, text("author")?),
        "--notes" => ModelEdit::Text(PresetText::Notes, text("notes")?),
        "--bank-name" => {
            return Ok(Edit::BankName(
                index(text("bank index")?)?,
                text("bank name")?,
            ));
        }
        "--append-default" => {
            return Ok(Edit::AppendDefault(
                index(text("bank index")?)?,
                text("author")?,
            ));
        }
        "--model" => ModelEdit::Model(parse_id(text("slot ID")?)?, parse_id(text("model ID")?)?),
        "--enable" => {
            let slot = parse_id(text("slot ID")?)?;
            let enabled = match text("on|off")? {
                "on" => true,
                "off" => false,
                _ => return Err("expected on or off".into()),
            };
            ModelEdit::Enable(slot, enabled)
        }
        "--set" => {
            let slot = parse_id(text("slot ID")?)?;
            let parameter = parse_id(text("parameter ID")?)?;
            let kind = text("int|float")?;
            let value = text("parameter value")?;
            let (kind, bits) = match kind {
                "int" => (
                    0,
                    value.parse::<i32>().map_err(|_| "expected an integer")? as u32,
                ),
                "float" => (
                    1,
                    value
                        .parse::<f32>()
                        .map_err(|_| "expected a floating-point number")?
                        .to_bits(),
                ),
                _ => return Err("expected int or float".into()),
            };
            ModelEdit::Parameter(slot, parameter, kind, bits)
        }
        _ => {
            return Err(format!(
                "Unknown edit option {option:?}. See 'variax edit --help'."
            ));
        }
    };
    Ok(Edit::Model(edit))
}

fn next<'a>(args: &mut slice::Iter<'a, OsString>, label: &str) -> Result<&'a OsString, String> {
    args.next().ok_or_else(|| format!("expected {label}"))
}

fn unicode<'a>(arg: &'a OsString, label: &str) -> Result<&'a str, String> {
    arg.to_str()
        .ok_or_else(|| format!("{label} must be valid Unicode"))
}

fn position(bank: &OsString, slot: &OsString) -> Result<(usize, usize), String> {
    Ok((
        index(unicode(bank, "bank index")?)?,
        index(unicode(slot, "slot index")?)?,
    ))
}

pub(super) fn index(value: &str) -> Result<usize, String> {
    value
        .parse()
        .map_err(|_| format!("invalid zero-based index: {value:?}"))
}
