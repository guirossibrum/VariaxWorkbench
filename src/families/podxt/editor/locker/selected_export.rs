use super::diagnostics::CommandLog;
use super::*;
use std::collections::VecDeque;
use std::path::Path;

#[derive(Clone, Copy)]
enum Step {
    Choose,
    Pick,
    Waiting,
    Skip,
}

pub(in super::super) struct SelectedExport {
    tones: VecDeque<PodTone>,
    step: Step,
    log: CommandLog,
}

impl SelectedExport {
    pub(super) fn new(tones: Vec<PodTone>, log: CommandLog) -> Self {
        let step = if tones.len() > 1 {
            Step::Choose
        } else {
            Step::Pick
        };
        Self {
            tones: tones.into(),
            step,
            log,
        }
    }
}

impl FileBrowser {
    #[cfg(feature = "usb")]
    pub(in super::super) fn begin_selected_save(&mut self, tones: Vec<PodTone>, log: CommandLog) {
        if self.selected_export.is_some() {
            log.record(Disposition::Blocked);
        } else if !tones.is_empty() {
            self.selected_export = Some(SelectedExport::new(tones, log));
        }
    }

    pub(super) fn show_selected_export(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        let Some(mut pending) = self.selected_export.take() else {
            return;
        };
        match pending.step {
            Step::Choose => {
                let modal =
                    egui::Modal::new(egui::Id::new("podxt-save-selected-choice")).show(ctx, |ui| {
                        ui.heading("File name");
                        ui.label(
                            "Save each tone manually, or use tone names to generate file names?",
                        );
                        ui.horizontal(|ui| {
                            let automatic = ui.add_enabled(
                                self.directory.is_some(),
                                egui::Button::new("Automatic"),
                            );
                            let automatic = diagnostics::click_input(&automatic).is_some();
                            let manual = diagnostics::click_input(&ui.button("Manual")).is_some();
                            let cancel = diagnostics::click_input(&ui.button("Cancel")).is_some();
                            (automatic, manual, cancel)
                        })
                        .inner
                    });
                let (automatic, manual, cancel) = modal.inner;
                if automatic && let Some(directory) = &self.directory {
                    let tones = pending.tones.make_contiguous();
                    let result = pod_preset::save_selected_podxt_tones(directory, tones)
                        .map_err(|error| error.detail());
                    self.finish_selected_save(result, pending.log);
                    return;
                }
                if cancel || modal.should_close() {
                    pending.log.record(Disposition::Cancelled);
                    return;
                }
                if manual {
                    pending.step = Step::Pick;
                    ctx.request_repaint();
                }
            }
            Step::Pick => {
                let tone = pending.tones.front().expect("pending export has a tone");
                let stem: String = tone
                    .name()
                    .chars()
                    .map(|character| {
                        if character.is_control() || "/\\:*?\"<>|".contains(character) {
                            '_'
                        } else {
                            character
                        }
                    })
                    .collect();
                let stem = stem.trim_matches([' ', '.']);
                let name = format!("{}.l6t", if stem.is_empty() { "(unnamed)" } else { stem });
                let discarded = pending.log.clone();
                if services.request_picker_with_discard::<PodxtEditor>(
                    ctx,
                    PickRequest::SaveWorkbenchFile {
                        name,
                        extension: "l6t".into(),
                    },
                    move |editor, path, _| {
                        editor.locker.files.finish_selected_picker(path.as_deref())
                    },
                    move || discarded.record(Disposition::Cancelled),
                ) {
                    pending.log.record(Disposition::Accepted);
                    pending.step = Step::Waiting;
                }
            }
            Step::Waiting => {}
            Step::Skip => {
                let modal =
                    egui::Modal::new(egui::Id::new("podxt-skip-selected-tone")).show(ctx, |ui| {
                        ui.label("Cancel saving the remaining selected tones?");
                        ui.horizontal(|ui| {
                            let next = diagnostics::click_input(&ui.button("Continue")).is_some();
                            let cancel = diagnostics::click_input(&ui.button("Cancel")).is_some();
                            (next, cancel)
                        })
                        .inner
                    });
                let (next, cancel) = modal.inner;
                if cancel || modal.should_close() {
                    pending.log.record(Disposition::Cancelled);
                    return;
                }
                if next {
                    pending.step = Step::Pick;
                    ctx.request_repaint();
                }
            }
        }
        self.selected_export = Some(pending);
    }

    fn finish_selected_picker(&mut self, path: Option<&Path>) {
        let Some(mut pending) = self.selected_export.take() else {
            return;
        };
        let Some(tone) = pending.tones.pop_front() else {
            return;
        };
        if let Some(path) = path {
            let result = tone
                .save_copy(path)
                .map_err(|error| error.detail())
                .map(|()| vec![path.to_owned()]);
            let successful = result.is_ok();
            self.finish_selected_save(result, pending.log.clone());
            if !successful {
                return;
            }
            pending.step = Step::Pick;
        } else {
            pending.log.record(Disposition::Cancelled);
            pending.step = Step::Skip;
        }
        if !pending.tones.is_empty() {
            self.selected_export = Some(pending);
        }
    }

    fn finish_selected_save(&mut self, result: Result<Vec<PathBuf>, String>, log: CommandLog) {
        let result = result.and_then(|paths| {
            self.refresh_files()?;
            Ok(paths.len())
        });
        log.result(result.is_ok());
        self.status =
            result.map_or_else(|error| error, |count| format!("Saved {count} tone files."));
    }
}
