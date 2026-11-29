use std::{ffi::OsString, path::Path};
use variax_workbench::{
    cli_device::VariaxLiveEdit,
    document::{EditorDocument, SlotBuffer, save_new},
    session_log::{
        Command, Decision, Dialog, Disposition, EditorAction, Operation, Transfer, WidgetInput,
    },
};

use super::{Document, Family, outcome, output_path};
use crate::cli::variax::{Edit, create_new, describe, index, parse_edit};

pub(super) const HELP: &str = "Variax commands for the active tab (BANK and SLOT are zero-based):

  variax inspect [--slot BANK SLOT]     Inspect the document or a model
  variax select BANK SLOT               Select a model without editing
  variax edit [--slot BANK SLOT] [--keep-controls] [--body-definitions DIR] EDIT
                                        Apply one edit option from variax edit --help
  variax live-edit [--unit ID] --yes --confirm
  variax live-edit --cancel
  variax extract BANK SLOT FILE         Save a model to a new file
  variax replace BANK SLOT FILE --confirm
  variax copy BUFFER
  variax paste BUFFER --confirm
  variax swap BUFFER --confirm

Use new variax model|bank|collection FILE [--author NAME] to create a document.
Each tab owns its model, bank, model-swap and bank-swap buffers.
Paste accepts any of these buffers. Swap requires a swap buffer.
Live edit sends the selected draft to the guitar working buffer only.
Live editing awaits its first owner test. Ctrl+C requests a stop and checked release.
";

pub(super) fn open(path: &Path) -> Result<Box<dyn Document>, String> {
    Ok(Box::new(VariaxDocument {
        document: EditorDocument::open(path)?,
        live_edit: VariaxLiveEdit::default(),
    }))
}

pub(super) fn create(kind: &str, path: &Path, options: &[String]) -> Result<(), String> {
    let author = match options {
        [] => "",
        [flag, author] if flag == "--author" => author,
        _ => return Err("Use new variax KIND FILE [--author NAME].".into()),
    };
    create_new(kind, path, author)
}

const INPUT: WidgetInput = WidgetInput::Other;

struct VariaxDocument {
    document: EditorDocument,
    live_edit: VariaxLiveEdit,
}

impl Document for VariaxDocument {
    fn family(&self) -> Family {
        Family::Variax
    }

    fn source(&self) -> &Path {
        &self.document.source
    }

    fn pending_changes(&self) -> Vec<String> {
        self.document.pending_changes()
    }

    fn save(&mut self, destination: Option<&Path>) -> Result<(), String> {
        if let Some(path) = destination {
            self.document.save_as(path)
        } else {
            let source = self.document.source.clone();
            self.document.save_open_file(&source)
        }
    }

    fn history(&mut self, redo: bool, _: &Operation) -> Result<Disposition, String> {
        match redo {
            true if self.document.can_redo() => self.document.redo(),
            false if self.document.can_undo() => self.document.undo(),
            _ => return Ok(Disposition::NoOp),
        }
        Ok(Disposition::Applied)
    }

    fn recovery(&self) -> (&str, &[u8]) {
        (self.document.extension(), self.document.as_bytes())
    }

    fn command(&mut self, args: &[String], operation: &Operation) -> Result<String, String> {
        if let [command, options @ ..] = args
            && command == "live-edit"
        {
            if matches!(options, [flag] if flag == "--help" || flag == "-h") {
                return Ok(format!("{}\n", VariaxLiveEdit::usage()));
            }
            return self.live_edit.send(&self.document, options, operation);
        }
        let document = &mut self.document;
        let (action, result) = match args {
            [command] if command == "inspect" => {
                (EditorAction::OfflineInspect, Ok(describe(document, false)))
            }
            [command, flag, bank, slot] if command == "inspect" && flag == "--slot" => {
                let (bank, slot) = (index(bank)?, index(slot)?);
                let old = document.selection().map(Into::into);
                let result = document
                    .select(bank, slot)
                    .map(|()| describe(document, true));
                (
                    EditorAction::Selection {
                        old,
                        new: (bank, slot).into(),
                        input: INPUT,
                    },
                    result,
                )
            }
            [command, bank, slot] if command == "select" => {
                let (bank, slot) = (index(bank)?, index(slot)?);
                let old = document.selection().map(Into::into);
                let result = document
                    .select(bank, slot)
                    .map(|()| format!("Selected slot {bank} {slot}.\n"));
                (
                    EditorAction::Selection {
                        old,
                        new: (bank, slot).into(),
                        input: INPUT,
                    },
                    result,
                )
            }
            [command, options @ ..] if command == "edit" => {
                (EditorAction::OfflineEdit, edit(document, options))
            }
            [command, bank, slot, output] if command == "extract" => {
                let path = output_path(output)?;
                let result = (|| {
                    document.select(index(bank)?, index(slot)?)?;
                    save_new(path, document.selected_slot_model()?.as_bytes())?;
                    Ok(format!("Extracted model to {path:?}.\n"))
                })();
                (
                    EditorAction::CommandResult {
                        command: Command::SaveSlot,
                    },
                    result,
                )
            }
            [command, bank, slot, input, flag] if command == "replace" && flag == "--confirm" => {
                let result = (|| {
                    document.select(index(bank)?, index(slot)?)?;
                    let replacement = document.read_slot_replacement(Path::new(input))?;
                    document.replace_slot_model(replacement)?;
                    Ok("Replaced selected model.\n".into())
                })();
                (
                    EditorAction::CommandResult {
                        command: Command::ReplaceSlot,
                    },
                    result,
                )
            }
            [command, name] if command == "copy" => {
                let buffer = buffer(name)?;
                let result = document
                    .copy_to_slot_buffer(buffer)
                    .map(|()| format!("Copied to {name} buffer.\n"));
                (
                    EditorAction::Transfer {
                        action: Transfer::Copy,
                        buffer: buffer.into(),
                        input: INPUT,
                    },
                    result,
                )
            }
            [command, name, flag]
                if matches!(command.as_str(), "paste" | "swap") && flag == "--confirm" =>
            {
                let buffer = buffer(name)?;
                let exchange = command == "swap";
                let action = if exchange {
                    Transfer::Swap
                } else {
                    Transfer::Paste
                };
                let result = document.paste_from_slot_buffer(buffer, exchange).map(|()| {
                    if exchange {
                        "Swapped with buffer.\n"
                    } else {
                        "Pasted from buffer.\n"
                    }
                    .into()
                });
                operation.variax_editor(
                    EditorAction::Decision {
                        dialog: Dialog::SlotTransfer,
                        decision: Decision::Confirm,
                        input: INPUT,
                    },
                    outcome(&result),
                );
                (
                    EditorAction::Transfer {
                        action,
                        buffer: buffer.into(),
                        input: INPUT,
                    },
                    result,
                )
            }
            [command, ..] if matches!(command.as_str(), "replace" | "paste" | "swap") => {
                return Err(format!("{command} requires its arguments and --confirm."));
            }
            _ => {
                return Err(
                    "Invalid Variax session command. Enter help for the command list.".into(),
                );
            }
        };
        operation.variax_editor(action, outcome(&result));
        result
    }
}

fn edit(document: &mut EditorDocument, options: &[String]) -> Result<String, String> {
    let (slot, options) = match options {
        [flag, bank, slot, rest @ ..] if flag == "--slot" => {
            (Some((index(bank)?, index(slot)?)), rest)
        }
        _ => (None, options),
    };
    let (auto_controls, options) = match options {
        [flag, rest @ ..] if flag == "--keep-controls" => (false, rest),
        _ => (true, options),
    };
    let (definitions, options) = match options {
        [flag, directory, rest @ ..] if flag == "--body-definitions" => {
            (Some(Path::new(directory)), rest)
        }
        _ => (None, options),
    };
    let (option, args) = options.split_first().ok_or("Supply one edit option.")?;
    let args: Vec<_> = args.iter().map(OsString::from).collect();
    let mut args = args.iter();
    let edit = parse_edit(option, &mut args)?;
    if args.next().is_some() {
        return Err("Supply one edit option per line.".into());
    }
    if let Some((bank, slot)) = slot {
        if !matches!(edit, Edit::Model(_)) {
            return Err("Use --slot with model edits only.".into());
        }
        document.select(bank, slot)?;
    }
    edit.apply(document, auto_controls, definitions)?;
    Ok("Edited document.\n".into())
}

fn buffer(name: &str) -> Result<SlotBuffer, String> {
    match name {
        "model" => Ok(SlotBuffer::ModelClipboard),
        "bank" => Ok(SlotBuffer::BankClipboard),
        "model-swap" => Ok(SlotBuffer::ModelSwap),
        "bank-swap" => Ok(SlotBuffer::BankSwap),
        _ => Err("Choose model, bank, model-swap or bank-swap.".into()),
    }
}
