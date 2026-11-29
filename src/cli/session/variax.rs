use std::{ffi::OsString, path::Path};
use variax_workbench::{
    cli_device::VariaxLiveEdit,
    document::{
        CollectionEdit, EditorDocument, LibraryTransfer, SlotBuffer, save_new,
        save_selected_variax_models,
    },
    host::ModelLibrary,
    rig::{RoleKind, Session},
    session_log::{
        Command, Decision, Dialog, Disposition, EditorAction, Operation, PickerStage, TextField,
        Transfer, WidgetInput,
    },
};

mod files;

use super::{Document, Family, Resolution, outcome, output_path};
use crate::cli::variax::{Edit, create_new, describe, index, parse_edit};

pub(super) const HELP: &str = "Variax commands for the active tab (BANK and SLOT are zero-based):

  variax inspect [--slot BANK SLOT]     Inspect the document or a model
  variax open FILE [--cancel | --discard --confirm | --save-as FILE]
                                        Open in this tab, parking a library when opening a model
  variax new-model FILE [--retry] [OPEN OPTIONS]
                                        Create a standalone model at a new path
  variax open-backup BACKUP NEW_LIBRARY --keep | --replace --confirm | --cancel
                                        Import a verified library, optionally opening it here
  variax return-library [same choices]  Restore the parked library
  variax render FILE | --cancel         Save the selected model's offline program image
  variax select BANK SLOT               Select a model without editing
  variax edit [--slot BANK SLOT] [--keep-controls] [--body-definitions DIR] EDIT
                                        Apply one edit option from variax edit --help
  variax live-edit [--unit ID] --yes --confirm
  variax live-edit --cancel
  variax send-edit-buffer [--unit ID] --yes --confirm | --cancel
  variax extract BANK SLOT FILE         Save a model to a new file
  variax save-selected DIRECTORY BANK:SLOT... | --cancel
  variax replace BANK SLOT FILE --confirm
  variax copy BUFFER
  variax paste BUFFER --confirm
  variax swap BUFFER --confirm
  variax get-from BANK [SLOT] --confirm | --cancel
  variax send-to BANK [SLOT] --confirm | --cancel
  variax library list | select-folder BANK | add-folder NAME
  variax library move model|folder TO
  variax library delete model|folder --confirm | --cancel
  variax library convert FILE --confirm | --cancel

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
        parked_library: None,
        model_collision: false,
    }))
}

pub(super) fn downloaded(
    path: &Path,
    bytes: &[u8],
    selection: Option<(usize, usize)>,
) -> Result<Box<dyn Document>, String> {
    let mut document = EditorDocument::from_file_bytes(bytes.to_vec(), path)?;
    if let Some((bank, slot)) = selection {
        document.select(bank, slot)?;
    }
    Ok(Box::new(VariaxDocument {
        document,
        live_edit: VariaxLiveEdit::default(),
        parked_library: None,
        model_collision: false,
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
    parked_library: Option<EditorDocument>,
    model_collision: bool,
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

    fn close_trace(
        &mut self,
        operation: &Operation,
        resolution: Resolution<'_>,
        disposition: Disposition,
    ) {
        files::trace_resolution(operation, resolution, disposition);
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
        if let [command, options @ ..] = args
            && command == "send-edit-buffer"
        {
            if matches!(options, [flag] if flag == "--help" || flag == "-h") {
                return Ok(format!("{}\n", VariaxLiveEdit::manual_usage()));
            }
            return self
                .live_edit
                .send_edit_buffer(&self.document, options, operation);
        }
        match args {
            [command, path, options @ ..] if command == "open" => {
                return self.open_in_editor(path, options, operation);
            }
            [command, args @ ..] if command == "open-backup" => {
                return self.open_backup(args, operation);
            }
            [command, path, options @ ..] if command == "new-model" => {
                return self.new_model(path, options, operation);
            }
            [command, options @ ..] if command == "return-library" => {
                return self.return_library(options, operation);
            }
            _ => {}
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
                let result = document.select(bank, slot).map(|()| {
                    self.live_edit = VariaxLiveEdit::default();
                    format!("Selected slot {bank} {slot}.\n")
                });
                (
                    EditorAction::Selection {
                        old,
                        new: (bank, slot).into(),
                        input: INPUT,
                    },
                    result,
                )
            }
            [command, flag] if command == "render" && flag == "--cancel" => {
                return Ok("Render cancelled.\n".into());
            }
            [command, path] if command == "render" => {
                let path = output_path(path)?;
                let preset = document
                    .selected_preset()
                    .ok_or("Select a Variax model first.")?;
                Session::initial_rig()
                    .accept_family_math(RoleKind::Guitar, preset.device_id())
                    .map_err(|error| format!("Variax family math: {error:?}"))?;
                let program = variax_workbench::variax_live_buffer::render(
                    preset,
                    ModelLibrary::built_in()?,
                    false,
                )?;
                save_new(path, &program)?;
                return Ok(format!("Saved offline program image to {path:?}.\n"));
            }
            [command, options @ ..] if command == "edit" => (
                EditorAction::OfflineEdit,
                edit(document, options, operation),
            ),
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
            [command, flag] if command == "replace" && flag == "--cancel" => {
                files::decision(
                    operation,
                    Dialog::SlotReplacement,
                    Decision::Cancel,
                    Disposition::Cancelled,
                );
                return Ok("Replacement cancelled.\n".into());
            }
            [command, bank, slot, input, flag] if command == "replace" && flag == "--confirm" => {
                files::decision(
                    operation,
                    Dialog::SlotReplacement,
                    Decision::Confirm,
                    Disposition::Accepted,
                );
                let result = (|| {
                    let position = (index(bank)?, index(slot)?);
                    operation.variax_editor(
                        EditorAction::SlotCommand {
                            command: Command::ReplaceSlot,
                            previous: document.selection().map(Into::into),
                            position: position.into(),
                            input: INPUT,
                        },
                        Disposition::Accepted,
                    );
                    document.select(position.0, position.1)?;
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
            [command, options @ ..] if command == "library" => {
                return library(document, options, operation);
            }
            [command, flag] if command == "save-selected" && flag == "--cancel" => {
                operation.variax_editor(
                    EditorAction::CommandResult {
                        command: Command::SaveSelectedModels,
                    },
                    Disposition::Cancelled,
                );
                return Ok("Save cancelled.\n".into());
            }
            [command, directory, items @ ..] if command == "save-selected" && !items.is_empty() => {
                let mut positions = std::collections::BTreeSet::new();
                for item in items {
                    let (bank, slot) = item.split_once(':').ok_or("Use zero-based BANK:SLOT.")?;
                    let position = (index(bank)?, index(slot)?);
                    positions.insert(position);
                    operation.variax_editor(
                        EditorAction::SlotCommand {
                            command: Command::SelectModelForExport,
                            position: position.into(),
                            previous: None,
                            input: INPUT,
                        },
                        Disposition::Accepted,
                    );
                }
                let result = document
                    .models_for_export(&positions.into_iter().collect::<Vec<_>>())
                    .and_then(|models| save_selected_variax_models(Path::new(directory), &models))
                    .map(|paths| format!("Saved {} models.\n", paths.len()));
                (
                    EditorAction::CommandResult {
                        command: Command::SaveSelectedModels,
                    },
                    result,
                )
            }
            [command, options @ ..] if matches!(command.as_str(), "get-from" | "send-to") => {
                let direction = if command == "get-from" {
                    LibraryTransfer::Get
                } else {
                    LibraryTransfer::Send
                };
                let (bank, slot) = match options {
                    [flag] if flag == "--cancel" => {
                        operation.variax_editor(
                            EditorAction::Decision {
                                dialog: Dialog::LibraryTransfer,
                                decision: Decision::Cancel,
                                input: INPUT,
                            },
                            Disposition::Cancelled,
                        );
                        return Ok("Transfer cancelled.\n".into());
                    }
                    [bank, flag] if flag == "--confirm" => (index(bank)?, None),
                    [bank, slot, flag] if flag == "--confirm" => (index(bank)?, Some(index(slot)?)),
                    _ => return Err(format!("{command} requires BANK [SLOT] and --confirm.")),
                };
                let action = EditorAction::LibraryTransfer {
                    direction: direction.into(),
                    bank,
                    slot,
                    input: INPUT,
                };
                operation.variax_editor(action, Disposition::Accepted);
                let result = document
                    .transfer_library_models(direction, bank, slot)
                    .map(|()| "Copied models in the library.\n".into());
                operation.variax_editor(
                    EditorAction::Decision {
                        dialog: Dialog::LibraryTransfer,
                        decision: Decision::Confirm,
                        input: INPUT,
                    },
                    outcome(&result),
                );
                (action, result)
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

fn library(
    document: &mut EditorDocument,
    args: &[String],
    operation: &Operation,
) -> Result<String, String> {
    let model = |item: &str| match item {
        "model" => Ok(true),
        "folder" => Ok(false),
        _ => Err("Choose model or folder."),
    };
    let (command, result) = match args {
        [action] if action == "list" => {
            let bundle = document.bundle().ok_or("Open a library first.")?;
            (Command::OpenCollectionMenu, Ok(bundle.summary()))
        }
        [action, bank] if action == "select-folder" => (Command::SelectCollectionFolder,
            document.select_bank(index(bank)?).map(|()| "Folder selected.\n".into())),
        [action, name] if action == "add-folder" => (Command::AddCollectionFolder,
            document.edit_collection(CollectionEdit::AddFolder(name)).map(|()| "Folder added.\n".into())),
        [action, item, to] if action == "move" => (Command::MoveCollectionItem,
            document.edit_collection(CollectionEdit::Move { model: model(item)?, to: index(to)? }).map(|()| "Moved the selection.\n".into())),
        [action, item, flag] if action == "delete" && flag == "--confirm" => (Command::DeleteCollectionItem,
            document.edit_collection(CollectionEdit::Delete { model: model(item)? }).map(|()| "Deleted the selection.\n".into())),
        [action, path, flag] if action == "convert" && flag == "--confirm" => (Command::ConvertLibrary,
            document.save_unlocked_collection(Path::new(path)).map(|()| "Saved an unlocked collection copy.\n".into())),
        [action, flag] if matches!(action.as_str(), "delete" | "convert") && flag == "--cancel" => {
            operation.variax_editor(EditorAction::Decision { dialog: Dialog::CollectionEdit, decision: Decision::Cancel, input: INPUT }, Disposition::Cancelled);
            return Ok("Cancelled.\n".into());
        }
        _ => return Err("Use library list, select-folder, add-folder, move, delete --confirm or convert --confirm.".into()),
    };
    if matches!(
        command,
        Command::DeleteCollectionItem | Command::ConvertLibrary
    ) {
        operation.variax_editor(
            EditorAction::Decision {
                dialog: Dialog::CollectionEdit,
                decision: Decision::Confirm,
                input: INPUT,
            },
            outcome(&result),
        );
    }
    operation.variax_editor(EditorAction::CommandResult { command }, outcome(&result));
    result
}

fn edit(
    document: &mut EditorDocument,
    options: &[String],
    operation: &Operation,
) -> Result<String, String> {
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
    let result = edit.apply(document, auto_controls, definitions);
    let field = match option.as_str() {
        "--name" => Some(TextField::ModelName),
        "--author" => Some(TextField::Author),
        "--notes" => Some(TextField::Notes),
        "--bank-name" => Some(TextField::BankName),
        _ => None,
    };
    if let Some(field) = field {
        operation.variax_editor(
            EditorAction::TextEdited {
                field,
                input: INPUT,
            },
            outcome(&result),
        );
    }
    result?;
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
