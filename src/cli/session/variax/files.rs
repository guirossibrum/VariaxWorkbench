use super::*;
use variax_workbench::document::{ask_save_write_error, continue_after_failed_named_ask_save};

pub(super) fn decision(
    operation: &Operation,
    dialog: Dialog,
    decision: Decision,
    disposition: Disposition,
) {
    operation.variax_editor(
        EditorAction::Decision {
            dialog,
            decision,
            input: INPUT,
        },
        disposition,
    );
}

pub(super) fn trace_resolution(
    operation: &Operation,
    resolution: Resolution<'_>,
    disposition: Disposition,
) {
    let choice = match resolution {
        Resolution::Cancel => Decision::Cancel,
        Resolution::Discard => Decision::Discard,
        Resolution::Save(None) => Decision::Save,
        Resolution::Save(Some(_)) => Decision::SaveAs,
        Resolution::Report => return,
    };
    decision(operation, Dialog::UnsavedChanges, choice, disposition);
}

impl VariaxDocument {
    pub(super) fn save_name(
        &mut self,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        let choice = match options {
            [flag] if flag == "--rename" => Decision::MatchFilename,
            [flag, confirm] if flag == "--keep-name" && confirm == "--confirm" => {
                Decision::KeepFilename
            }
            [flag] if flag == "--cancel" => {
                decision(
                    operation,
                    Dialog::MatchFilename,
                    Decision::Cancel,
                    Disposition::Cancelled,
                );
                return Ok("Save cancelled.\n".into());
            }
            _ => {
                return Err(
                    "Use variax save-name --rename, --keep-name --confirm or --cancel.".into(),
                );
            }
        };
        trace_command(operation, Command::Save);
        decision(
            operation,
            Dialog::MatchFilename,
            choice,
            Disposition::Accepted,
        );
        let result = if matches!(choice, Decision::MatchFilename) {
            self.document.save_matching_model_name()
        } else {
            self.save(None)
        };
        operation.variax_editor(
            EditorAction::CommandResult {
                command: Command::Save,
            },
            outcome(&result),
        );
        result.map(|()| "Saved model.\n".into())
    }

    pub(super) fn current_patch_settings(
        &mut self,
        command: &str,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        use CurrentPatchAction::{Copy, CopyToSwap, Paste, PasteSwap, Swap};
        let (command, action) = match command {
            "copy-settings" => (Command::CopyCurrentPatch, Copy),
            "paste-settings" => (Command::PasteCurrentPatch, Paste),
            "copy-settings-to-swap" => (Command::CopyCurrentPatchToSwap, CopyToSwap),
            "paste-settings-from-swap" => (Command::PasteCurrentPatchFromSwap, PasteSwap),
            "swap-settings" => (Command::SwapCurrentPatch, Swap),
            _ => unreachable!("current patch command"),
        };
        let confirmed = if matches!(action, Copy | CopyToSwap) {
            options.is_empty()
        } else {
            matches!(options, [flag] if flag == "--confirm")
        };
        if !confirmed {
            return Err("Use --confirm for paste and swap. Copy takes no options.".into());
        }
        trace_command(operation, command);
        let result = self.current_patch_buffers.apply(&mut self.document, action);
        let disposition = match result {
            Ok(true) => Disposition::Applied,
            Ok(false) => Disposition::NoOp,
            Err(_) => Disposition::Failed,
        };
        operation.variax_editor(EditorAction::CommandResult { command }, disposition);
        result.map(|applied| {
            if applied {
                "Model settings updated.\n"
            } else {
                "The buffer is empty.\n"
            }
            .into()
        })
    }

    fn resolve_dirty(
        &mut self,
        resolution: Resolution<'_>,
        operation: &Operation,
    ) -> Result<(), String> {
        if !self.document.is_dirty() {
            return Ok(());
        }
        let result = match resolution {
            Resolution::Report => Err(
                "Unsaved Variax edits. Use --cancel, --discard --confirm, --save --confirm or --save-as FILE.".into(),
            ),
            Resolution::Save(path) => self.save(path),
            Resolution::Discard => {
                self.document.discard_changes();
                Ok(())
            }
            Resolution::Cancel => unreachable!("caller handles cancellation"),
        };
        trace_resolution(operation, resolution, outcome(&result));
        if result.is_err()
            && matches!(resolution, Resolution::Save(None))
            && continue_after_failed_named_ask_save()
        {
            return Ok(());
        }
        if matches!(resolution, Resolution::Save(_)) {
            result.map_err(|error| ask_save_write_error(&error))
        } else {
            result
        }
    }

    pub(super) fn open_in_editor(
        &mut self,
        path: &str,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        let resolution = Resolution::parse(options)?;
        let command = Command::OpenFile;
        trace_command(operation, command);
        let (result, disposition) = if matches!(resolution, Resolution::Cancel) {
            trace_resolution(operation, resolution, Disposition::Cancelled);
            (Ok("Open cancelled.\n".into()), Disposition::Cancelled)
        } else {
            let result = self.adopt_file(path, resolution, operation);
            let disposition = outcome(&result);
            (result, disposition)
        };
        operation.variax_editor(EditorAction::CommandResult { command }, disposition);
        result
    }

    fn adopt_file(
        &mut self,
        path: &str,
        resolution: Resolution<'_>,
        operation: &Operation,
    ) -> Result<String, String> {
        let path = output_path(path)?;
        if self.document.source == path {
            return Ok("The selected model is already open.\n".into());
        }
        let command = Command::OpenFile;
        operation.variax_editor(
            EditorAction::PickerAdmission {
                command,
                stage: PickerStage::Selection,
            },
            Disposition::Accepted,
        );
        let candidate = EditorDocument::open(path);
        operation.variax_editor(
            EditorAction::PickerResult {
                command,
                stage: PickerStage::Selection,
            },
            outcome(&candidate),
        );
        let candidate = candidate?;
        if self.document.banks().is_none()
            || candidate.banks().is_some()
            || !matches!(resolution, Resolution::Report)
        {
            self.resolve_dirty(resolution, operation)?;
        }
        self.adopt(candidate, false);
        Ok(format!("Opened {path:?} in the active tab.\n"))
    }

    fn adopt(&mut self, candidate: EditorDocument, has_library_origin: bool) {
        let is_library = candidate.banks().is_some();
        let previous = std::mem::replace(&mut self.document, candidate);
        let previous_has_library_origin =
            std::mem::replace(&mut self.has_library_origin, has_library_origin);
        if is_library {
            self.parked_library = None;
        } else if previous.banks().is_some() {
            self.parked_library = Some(ParkedLibrary {
                document: previous,
                has_library_origin: previous_has_library_origin,
            });
        }
        self.live_edit = VariaxLiveEdit::default();
        self.model_collision = false;
    }

    pub(super) fn new_model(
        &mut self,
        path: &str,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        let (retry, options) = match options {
            [flag, rest @ ..] if flag == "--retry" => (true, rest),
            _ => (false, options),
        };
        let resolution = file_resolution(options)?;
        if retry && !self.model_collision {
            return Err("Retry is available after a model filename collision.".into());
        }
        let command = Command::NewModel;
        trace_command(operation, command);
        if path == "--cancel" || matches!(resolution, Resolution::Cancel) {
            if self.model_collision {
                decision(
                    operation,
                    Dialog::NewModelCollision,
                    Decision::Cancel,
                    Disposition::Cancelled,
                );
            }
            self.model_collision = false;
            operation.variax_editor(
                EditorAction::CommandResult { command },
                Disposition::Cancelled,
            );
            return Ok("Model creation cancelled.\n".into());
        }
        if retry {
            decision(
                operation,
                Dialog::NewModelCollision,
                Decision::Retry,
                Disposition::Accepted,
            );
        }
        let result = self.create_model(path, resolution, operation);
        operation.variax_editor(EditorAction::CommandResult { command }, outcome(&result));
        result
    }

    fn create_model(
        &mut self,
        path: &str,
        resolution: Resolution<'_>,
        operation: &Operation,
    ) -> Result<String, String> {
        let path = output_path(path)?;
        if std::fs::symlink_metadata(path).is_ok() {
            self.model_collision = true;
            return Err("Model filename already in use. Choose a new path with variax new-model FILE --retry.".into());
        }
        // Defer discard until the new model has been written and parsed successfully.
        if !matches!(resolution, Resolution::Discard) {
            self.resolve_dirty(resolution, operation)?;
        }
        if let Err(error) = create_new("model", path, "") {
            self.model_collision = std::fs::symlink_metadata(path).is_ok();
            return Err(error);
        }
        let candidate = EditorDocument::open(path)?;
        if matches!(resolution, Resolution::Discard) {
            self.resolve_dirty(resolution, operation)?;
        }
        self.adopt(candidate, false);
        Ok(format!("Created model {path:?} in the active tab.\n"))
    }

    pub(super) fn open_backup(
        &mut self,
        args: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        let [source, destination, options @ ..] = args else {
            return Err(
                "Use variax open-backup BACKUP NEW_LIBRARY --keep or --replace --confirm.".into(),
            );
        };
        let choice = match options {
            [flag] if flag == "--keep" => Decision::KeepDocument,
            [flag, confirm] if flag == "--replace" && confirm == "--confirm" => {
                Decision::ReplaceDocument
            }
            [flag] if flag == "--cancel" => {
                decision(
                    operation,
                    Dialog::Download,
                    Decision::Cancel,
                    Disposition::Cancelled,
                );
                return Ok("Backup import cancelled.\n".into());
            }
            _ => return Err("Choose --keep, --replace --confirm or --cancel.".into()),
        };
        decision(operation, Dialog::Download, choice, Disposition::Accepted);
        let result = (|| {
            let destination = output_path(destination)?;
            let (_, backup) =
                variax_workbench::variax_library::open_verified_backup(Path::new(source))?;
            let destination = backup.destination(destination)?;
            let candidate = EditorDocument::from_bundle(backup.into_bundle(), destination.clone())?;
            save_new(&destination, candidate.as_bytes())?;
            if matches!(choice, Decision::ReplaceDocument) {
                self.adopt(candidate, true);
            }
            Ok(format!(
                "Imported the captured library to {destination:?}.\n"
            ))
        })();
        operation.variax_editor(
            EditorAction::CommandResult {
                command: Command::OpenLibraryBackup,
            },
            outcome(&result),
        );
        result
    }

    pub(super) fn return_library(
        &mut self,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        let command = Command::ReturnToLibrary;
        let resolution = file_resolution(options)?;
        trace_command(operation, command);
        let (result, disposition) = if matches!(resolution, Resolution::Cancel) {
            trace_resolution(operation, resolution, Disposition::Cancelled);
            (Ok("Return cancelled.\n".into()), Disposition::Cancelled)
        } else if self.parked_library.is_none() {
            (
                Err("There is no parked library in this tab.".into()),
                Disposition::Blocked,
            )
        } else {
            let result = self.resolve_dirty(resolution, operation).map(|()| {
                let library = self.parked_library.take().expect("parked library");
                self.document = library.document;
                self.has_library_origin = library.has_library_origin;
                self.live_edit = VariaxLiveEdit::default();
                self.model_collision = false;
                format!("Returned to library {:?}.\n", self.document.source)
            });
            let disposition = outcome(&result);
            (result, disposition)
        };
        operation.variax_editor(EditorAction::CommandResult { command }, disposition);
        result
    }
}

fn trace_command(operation: &Operation, command: Command) {
    operation.variax_editor(
        EditorAction::Command {
            command,
            input: INPUT,
        },
        Disposition::Accepted,
    );
}

fn file_resolution(options: &[String]) -> Result<Resolution<'_>, String> {
    match Resolution::parse(options)? {
        Resolution::Save(None) => Err("Use --save-as FILE to save a new copy.".into()),
        resolution => Ok(resolution),
    }
}
