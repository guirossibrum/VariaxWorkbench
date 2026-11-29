use super::{
    EditorServices, PickRequest, VariaxEditor,
    diagnostics::{self, Command, Decision, Dialog, Disposition, EditorAction, Operation},
    egui,
};
use variax_workbench::{
    document::{CollectionEdit, save_new},
    ui::interaction::button_input,
};

mod browsers;

#[derive(Clone, Copy)]
enum Pending {
    Delete { model: bool },
    Convert,
}

#[derive(Default)]
pub(super) struct Librarian {
    name: String,
    pending: Option<(Pending, Operation)>,
    browsers: browsers::Browsers,
}

impl Librarian {
    pub(super) fn confirming(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn reset(&mut self) {
        self.pending = None;
        self.name.clear();
        self.browsers.reset_selection();
    }
}

impl VariaxEditor {
    pub(super) fn library_edit_menu(&mut self, ui: &mut egui::Ui, available: bool) {
        let Some(document) = self.document.as_ref() else {
            return;
        };
        let Some(bundle) = document.bundle() else {
            return;
        };
        if bundle.fixed {
            let button = ui.add_enabled(
                available,
                egui::Button::new("Convert bundle to collection…"),
            );
            if let Some(trace) = diagnostics::command_button(&button, Command::ConvertLibrary) {
                self.librarian.pending = Some((Pending::Convert, trace));
                ui.close();
            }
            return;
        }
        let Some((bank, folder)) = document.selected_bank() else {
            return;
        };
        let model = document.selection().map(|(_, slot)| slot);
        let model_count = folder.presets().len();
        let bank_count = bundle.banks().len();
        let folder_names: Vec<_> = bundle
            .banks()
            .iter()
            .map(|folder| folder.name.clone())
            .collect();
        ui.add_enabled_ui(available, |ui| {
            let menu = ui.menu_button("Collection folders", |ui| {
                for (index, name) in folder_names.iter().enumerate() {
                    let response = ui.selectable_label(index == bank, name);
                    if let Some(trace) =
                        diagnostics::command_button(&response, Command::SelectCollectionFolder)
                    {
                        let result = self
                            .document
                            .as_mut()
                            .expect("current collection")
                            .select_bank(index);
                        self.library_edit_result(&trace, Command::SelectCollectionFolder, result);
                        ui.close();
                    }
                }
                ui.separator();
                let response = ui.text_edit_singleline(&mut self.librarian.name);
                if response.changed() {
                    diagnostics::action(
                        EditorAction::CommandResult {
                            command: Command::AddCollectionFolder,
                        },
                        Disposition::Accepted,
                    );
                }
                if let Some(trace) = diagnostics::command_button(
                    &ui.button("New folder"),
                    Command::AddCollectionFolder,
                ) {
                    let name = if self.librarian.name.trim().is_empty() {
                        "New Folder"
                    } else {
                        self.librarian.name.as_str()
                    };
                    let result = self
                        .document
                        .as_mut()
                        .expect("current collection")
                        .edit_collection(CollectionEdit::AddFolder(name));
                    self.library_edit_result(&trace, Command::AddCollectionFolder, result);
                    self.librarian.name.clear();
                    ui.close();
                }
                for (label, model, current, count) in [
                    ("folder", false, bank, bank_count),
                    ("model", true, model.unwrap_or_default(), model_count),
                ] {
                    if model && model_count == 0 {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        for (direction, target) in [
                            ("up", current.checked_sub(1)),
                            ("down", (current + 1 < count).then_some(current + 1)),
                        ] {
                            if let Some(to) = target
                                && let Some(trace) = diagnostics::command_button(
                                    &ui.button(format!("Move {label} {direction}")),
                                    Command::MoveCollectionItem,
                                )
                            {
                                let result = self
                                    .document
                                    .as_mut()
                                    .expect("current collection")
                                    .edit_collection(CollectionEdit::Move { model, to });
                                self.library_edit_result(
                                    &trace,
                                    Command::MoveCollectionItem,
                                    result,
                                );
                                ui.close();
                            }
                        }
                    });
                    if let Some(trace) = diagnostics::command_button(
                        &ui.button(format!("Delete {label}…")),
                        Command::DeleteCollectionItem,
                    ) {
                        self.librarian.pending = Some((Pending::Delete { model }, trace));
                        ui.close();
                    }
                }
            });
            diagnostics::popup_open(&menu, Command::OpenCollectionMenu);
        });
    }

    pub(super) fn library_edit_dialog(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        let Some((pending, trace)) = self.librarian.pending.take() else {
            return;
        };
        let message = match pending {
            Pending::Delete { model: true } => "Delete the selected model?",
            Pending::Delete { model: false } => "Delete the selected folder and its models?",
            Pending::Convert => {
                "Convert this bundle to a collection? A collection cannot be sent as a device bundle."
            }
        };
        let modal = egui::Modal::new(egui::Id::new("variax-collection-edit")).show(ctx, |ui| {
            ui.label(message);
            ui.horizontal(|ui| {
                let no = button_input(&ui.button("No"));
                let yes = button_input(&ui.button("Yes"));
                (no, yes)
            })
            .inner
        });
        let (no, yes) = modal.inner;
        let decision = |decision, input| EditorAction::Decision {
            dialog: Dialog::CollectionEdit,
            decision,
            input,
        };
        if let Some(input) = no.or_else(|| diagnostics::modal_dismissal(&modal)) {
            trace.variax_editor(decision(Decision::Cancel, input), Disposition::Cancelled);
        } else if let Some(input) = yes {
            trace.variax_editor(decision(Decision::Confirm, input), Disposition::Accepted);
            let Some(document) = self.document.as_mut() else {
                return;
            };
            match pending {
                Pending::Delete { model } => {
                    let result = document.edit_collection(CollectionEdit::Delete { model });
                    self.library_edit_result(&trace, Command::DeleteCollectionItem, result);
                }
                Pending::Convert => {
                    let Some(bundle) = document.bundle() else {
                        return;
                    };
                    let bytes = match bundle.unlocked_copy() {
                        Ok(collection) => collection.as_bytes().to_vec(),
                        Err(error) => {
                            self.library_edit_result(&trace, Command::ConvertLibrary, Err(error));
                            return;
                        }
                    };
                    let request = PickRequest::SaveWorkbenchFile {
                        name: "Variax Collection.l6c".into(),
                        extension: "l6c".into(),
                    };
                    Self::with_operation(&trace, || {
                        diagnostics::request_picker(
                            services,
                            ctx,
                            request,
                            Command::ConvertLibrary,
                            move |editor, path, _| {
                                let Some(path) = path else {
                                    return Disposition::Cancelled;
                                };
                                let result = save_new(
                                    &super::slot_files::with_file_extension(path, "l6c"),
                                    &bytes,
                                );
                                match result {
                                    Ok(()) => {
                                        editor.error = None;
                                        editor.status = "Saved an unlocked collection copy.".into();
                                        Disposition::Applied
                                    }
                                    Err(error) => {
                                        editor.error = Some(error);
                                        Disposition::Failed
                                    }
                                }
                            },
                        );
                    });
                }
            }
        } else {
            self.librarian.pending = Some((pending, trace));
        }
    }

    fn library_edit_result(
        &mut self,
        trace: &Operation,
        command: Command,
        result: Result<(), String>,
    ) {
        trace.variax_editor(
            EditorAction::CommandResult { command },
            diagnostics::applied_or_failed(result.is_ok()),
        );
        match result {
            Ok(()) => {
                self.export_selection.clear();
                self.error = None;
                self.drag_origin = None;
                self.clear_text_drafts();
                #[cfg(feature = "usb")]
                self.live_paste_completed();
            }
            Err(error) => self.error = Some(error),
        }
    }
}
