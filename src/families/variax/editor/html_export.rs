use super::diagnostics::{self, Command, Disposition, EditorAction};
#[cfg(test)]
use super::{EditorDocument, PresetFile};
use super::{EditorServices, PickRequest, VariaxEditor, egui};
#[cfg(test)]
use variax_workbench::preset::PresetText;
use variax_workbench::{
    document::{save_new, save_selected_variax_models},
    variax_html::render_model_list,
};

impl VariaxEditor {
    pub(super) fn save_selected_models_menu(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        available: bool,
    ) {
        let Some(document) = self.document.as_ref() else {
            return;
        };
        let Some(banks) = document.banks() else {
            return;
        };
        ui.add_enabled_ui(available, |ui| {
            let menu = ui.menu_button("Save selected models", |ui| {
                for (bank, folder) in banks.iter().enumerate().filter(|(_, folder)| !folder.presets().is_empty()) {
                    let folder_menu = ui.menu_button(&folder.name, |ui| {
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            for (slot, model) in folder.presets().iter().enumerate() {
                                let mut selected = self.export_selection.contains(&(bank, slot));
                                let response = ui.checkbox(&mut selected, format!("{} · {}", slot + 1, model.name()));
                                if response.changed() {
                                    if selected {
                                        self.export_selection.insert((bank, slot));
                                    } else {
                                        self.export_selection.remove(&(bank, slot));
                                    }
                                    diagnostics::action(EditorAction::SlotCommand {
                                        command: Command::SelectModelForExport,
                                        position: (bank, slot).into(),
                                        previous: None,
                                        input: variax_workbench::ui::interaction::button_input(&response)
                                            .unwrap_or(variax_workbench::session_log::WidgetInput::Other),
                                    }, Disposition::Applied);
                                }
                            }
                        });
                    });
                    diagnostics::popup_open(&folder_menu, Command::SelectModelForExport);
                }
                let response = ui.add_enabled(!self.export_selection.is_empty(), egui::Button::new("Save to folder…"));
                if let Some(trace) = diagnostics::command_button(&response, Command::SaveSelectedModels) {
                    let positions: Vec<_> = self.export_selection.iter().copied().collect();
                    let models = match document.models_for_export(&positions) {
                        Ok(models) => models,
                        Err(error) => {
                            self.error = Some(error);
                            return;
                        }
                    };
                    Self::with_operation(&trace, || {
                        diagnostics::request_picker(services, ui.ctx(), PickRequest::Folder, Command::SaveSelectedModels, move |editor, path, _| {
                            let Some(path) = path else { return Disposition::Cancelled; };
                            match save_selected_variax_models(&path, &models) {
                                Ok(paths) => {
                                    editor.status = format!("Saved {} models.", paths.len());
                                    editor.error = None;
                                    Disposition::Applied
                                }
                                Err(error) => {
                                    editor.error = Some(error);
                                    Disposition::Failed
                                }
                            }
                        });
                    });
                    ui.close();
                }
            });
            diagnostics::popup_open(&menu, Command::SelectModelForExport);
        });
    }

    pub(super) fn html_export_button(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        available: bool,
    ) -> bool {
        let button = ui.add_enabled(available, egui::Button::new("Export HTML Model List…"));
        #[cfg(test)]
        {
            self.html_export_button = Some(button.rect);
        }
        let clicked = variax_workbench::ui::interaction::button_input(&button);
        if let Some(input) = clicked
            && let Some(document) = &self.document
        {
            let command = Command::ExportHtml;
            let trace = diagnostics::action(
                EditorAction::Command { command, input },
                Disposition::Accepted,
            );
            let html = render_model_list(document);
            let request = PickRequest::SaveWorkbenchFile {
                name: "Variax Model List.html".into(),
                extension: "html".into(),
            };
            Self::with_operation(&trace, || {
                diagnostics::request_picker(
                    services,
                    ui.ctx(),
                    request,
                    command,
                    move |editor, path, _| {
                        let Some(path) = path else {
                            return Disposition::Cancelled;
                        };
                        let path = if path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("htm"))
                        {
                            path
                        } else {
                            super::slot_files::with_file_extension(path, "html")
                        };
                        match save_new(&path, html.as_bytes()) {
                            Ok(()) => {
                                editor.error = None;
                                editor.status =
                                    format!("Exported model list to {}", path.display());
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
        clicked.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{FakeDialogs, Workbench, tests::app};
    use std::fs;
    use variax_workbench::bundle::BundleFile;

    #[test]
    fn model_list_uses_original_scope_and_escapes_fields() {
        let model = PresetFile::default_legacy_model().unwrap();
        let mut document =
            EditorDocument::from_bundle(BundleFile::new_collection().unwrap(), Default::default())
                .unwrap();
        let empty = render_model_list(&document);
        assert!(empty.contains(">New Folder</th>"));
        assert!(!empty.contains("<td>"));
        document.rename_selected_bank("Rock & <Jazz>").unwrap();
        document.append_collection_model(model).unwrap();
        document
            .apply(|model| {
                model.rename("A <B> & C")?;
                model.set_metadata(PresetText::Notes, "Résumé: \"A\" & 'B'\n<script>")
            })
            .unwrap();

        let html = render_model_list(&document);
        assert!(html.contains(">Rock &amp; &lt;Jazz&gt;</th>"));
        assert!(html.contains(">A &lt;B&gt; &amp; C</td>"));
        assert!(html.contains("<th>Location</th><th>Name</th><th>Notes</th>"));
        assert!(html.contains("<td>1</td>"));
        assert!(html.contains("Résumé: &quot;A&quot; &amp; &#39;B&#39;\n&lt;script&gt;"));
        assert!(!html.contains("<script>"));
    }

    #[test]
    fn html_export_picker_cancels_and_refuses_collisions_without_changing_the_document() {
        fn frame(ctx: &egui::Context, app: &mut Workbench, events: Vec<egui::Event>) {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1120.0, 760.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| app.render(ctx),
            );
        }
        fn export(ctx: &egui::Context, app: &mut Workbench) {
            frame(ctx, app, vec![]);
            frame(ctx, app, vec![]);
            let click = |app: &mut Workbench, position| {
                let button = |pressed| egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(
                    ctx,
                    app,
                    vec![egui::Event::PointerMoved(position), button(true)],
                );
                frame(ctx, app, vec![button(false)]);
                frame(ctx, app, vec![]);
            };
            click(
                app,
                app.variax().slot_file_buttons["library-actions"].center(),
            );
            click(app, app.variax().html_export_button.unwrap().center());
        }

        let (ctx, mut app) = app();
        app.variax_mut().open_example();
        app.variax_mut()
            .change(|model| model.rename("Edited <model>"));
        let before = app.variax().document.as_ref().unwrap().as_bytes().to_vec();
        let directory = tempfile::tempdir().unwrap();
        let collision = directory.path().join("Existing.HTM");
        let output = directory.path().join("model-list");
        save_new(&collision, b"Keep this").unwrap();
        app.dialogs = Box::new(FakeDialogs {
            save: [None, Some(collision.clone()), Some(output.clone())].into(),
            ..Default::default()
        });
        use variax_workbench::session_log::{SessionLog, Severity};
        let log_folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(log_folder.path().to_owned()), Severity::Trace);
        diagnostics::with_log(&log, || {
            export(&ctx, &mut app);
            assert!(app.variax().error.is_none());
            assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
            export(&ctx, &mut app);
            assert!(app.variax().error.is_some());
            assert_eq!(fs::read(&collision).unwrap(), b"Keep this");
            export(&ctx, &mut app);
            assert!(app.variax().error.is_none());
        });
        drop(guard);
        let text = fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(!text.contains("Edited <model>"));
        assert!(!text.contains("Existing.HTM"));
        assert!(!text.contains(directory.path().to_str().unwrap()));
        let rows: Vec<_> = text
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["action"]["command"] == "export_html")
            .collect();
        assert_eq!(rows.len(), 9);
        for (group, outcome) in
            rows.as_chunks::<3>()
                .0
                .iter()
                .zip(["cancelled", "failed", "applied"])
        {
            let [intent, admission, completion] = group;
            assert_eq!(intent["action"]["id"], "command");
            assert_eq!(intent["action"]["input"], "pointer");
            assert_eq!(admission["action"]["id"], "picker_admission");
            assert_eq!(admission["disposition"], "accepted");
            assert_eq!(completion["action"]["id"], "picker_result");
            assert_eq!(completion["disposition"], outcome);
            assert_eq!(intent["operation"], admission["operation"]);
            assert_eq!(intent["operation"], completion["operation"]);
        }

        let html = fs::read_to_string(output.with_extension("html")).unwrap();
        for label in [
            "Custom 1",
            "Custom 2",
            "Edited &lt;model&gt;",
            "Lester Goldtop example",
            "<td>BM</td>",
        ] {
            assert!(html.contains(label), "missing {label}");
        }
        let document = app.variax().document.as_ref().unwrap();
        assert_eq!(document.as_bytes(), before);
        assert!(document.is_dirty());
    }
}
