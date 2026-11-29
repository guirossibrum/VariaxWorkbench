//! The linked editor controls shown by the PODxt Live personality.
use super::*;
use variax_workbench::podxt_live_actions::linked_variax::Panel;

fn preference_file(path: &std::path::Path) -> PathBuf {
    path.with_file_name("podxt-variax-panel")
}

pub(super) fn load_panel(preferences: &std::path::Path) -> Option<Panel> {
    Panel::parse(
        std::fs::read_to_string(preference_file(preferences))
            .ok()?
            .trim(),
    )
}

fn save_panel(preferences: &std::path::Path, panel: Panel) -> std::io::Result<()> {
    use std::io::Write;
    let path = preference_file(preferences);
    let directory = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    writeln!(file, "{}", panel.name())?;
    file.persist(path)?;
    Ok(())
}

impl PodxtEditor {
    pub(super) fn stage_linked_variax(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        rows: &[PodControl<'static>],
    ) {
        let previous = self.stage.variax_panel;
        let picker = ui.vertical(|ui| {
            let label = ui.label("Variax family");
            let combo = egui::ComboBox::from_id_salt("variax-panel")
                .selected_text(previous.label())
                .width(142.0)
                .show_ui(ui, |ui| {
                    Panel::ALL.into_iter().find_map(|panel| {
                        let response = ui.selectable_label(panel == previous, panel.label());
                        diagnostics::click_input(&response).map(|input| (panel, input))
                    })
                });
            diagnostics::popup_open(&combo, PodxtAction::OpenStageChoices);
            combo.response.labelled_by(label.id);
            combo.inner.flatten()
        });

        if let Some((panel, input)) = picker.inner {
            let log =
                diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::SelectLinkedVariaxPanel)
                    .with_input(input.into());
            if panel == previous {
                log.record(Disposition::NoOp);
            } else {
                self.stage.variax_panel = panel;
                let saved = self
                    .stage
                    .preferences
                    .as_deref()
                    .map_or(Ok(()), |path| save_panel(path, panel));
                if let Err(error) = saved {
                    self.pod_message = format!("Could not save the Variax panel: {error}");
                    log.result(false);
                } else {
                    log.finish(Disposition::Applied);
                }
            }
        }

        let fields = self.stage.variax_panel.fields();
        if let Some(model) = linked_model_row(rows, fields) {
            self.stage_strip_choice(ui, index, model, "Model", 134.0);
        }
        for key in fields.iter().skip(1) {
            if let Some(row) = get(rows, key) {
                self.stage_control(ui, index, row);
            }
        }
    }
}

pub(super) fn linked_model_row<'a>(
    rows: &'a [PodControl<'static>],
    fields: &[&str],
) -> Option<&'a PodControl<'static>> {
    get(rows, fields.first()?)
}
