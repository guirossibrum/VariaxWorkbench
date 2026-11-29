use super::*;
use std::collections::BTreeMap;
use variax_workbench::pod_preset::{
    PodMetadata, PodModelChange, PodTone, PodxtSwap, PodxtToneHistory, ToneError,
    replace_podxt_draft_tone,
};

#[derive(Default)]
pub(super) struct ParameterPanel {
    pub(super) packs: u8,
    pub(super) keep_amp_settings: bool,
    pub(super) history: PodxtToneHistory,
    metadata: Option<MetadataDraft>,
    pub(super) slider: Option<(usize, u32, f64)>,
}

struct MetadataDraft {
    index: usize,
    original: BTreeMap<PodMetadata, String>,
    values: BTreeMap<PodMetadata, String>,
}

impl ParameterPanel {
    pub(super) fn clear_history(&mut self) {
        self.history.clear_history();
        self.metadata = None;
        self.slider = None;
    }

    pub(super) fn take_dirty_metadata(&mut self) -> bool {
        self.metadata
            .take()
            .is_some_and(|draft| draft.original != draft.values)
    }

    pub(super) fn can_history(&self, index: Option<usize>, redo: bool) -> bool {
        self.history.can_history(index, redo)
    }
}

impl PodxtEditor {
    pub(super) fn table_edit(
        &mut self,
        index: usize,
        edit: impl FnOnce(&mut PodTone) -> Result<PodModelChange, ToneError>,
    ) -> Result<(), ToneError> {
        let packs = self.parameter_panel.packs;
        if self.with_tone_history(index, |history, tone, replace| {
            history.edit(index, tone, packs, edit, replace)
        })? {
            self.pod_message = "Tone edited offline.".into();
        }
        Ok(())
    }

    fn with_tone_history<T>(
        &mut self,
        index: usize,
        apply: impl FnOnce(
            &mut PodxtToneHistory,
            &PodTone,
            &mut dyn FnMut(Vec<u8>) -> Result<(), ToneError>,
        ) -> Result<T, ToneError>,
    ) -> Result<T, ToneError> {
        let prior = self
            .pod_library
            .tone(index)
            .cloned()
            .ok_or_else(|| ToneError::format("Select a PODxt tone"))?;
        let mut replaced = false;
        let result = apply(&mut self.parameter_panel.history, &prior, &mut |bytes| {
            replace_podxt_draft_tone(&mut self.pod_library, &mut self.pod_bundle, index, bytes)?;
            replaced = true;
            Ok(())
        })?;
        if replaced {
            self.pod_tone_replaced(index, Some(&prior));
        }
        Ok(result)
    }

    pub(super) fn apply_file_tone_settings(
        &mut self,
        buffer: pod_preset::PodxtSettingsBuffer,
        paste: bool,
    ) -> Disposition {
        let Some(index) = self.pod_selected else {
            return Disposition::Blocked;
        };
        if !paste {
            let Some(tone) = self.pod_library.tone(index) else {
                return Disposition::Blocked;
            };
            self.parameter_panel
                .history
                .copy_settings(index, tone, buffer);
            return Disposition::Applied;
        }
        match self.with_tone_history(index, |history, tone, replace| {
            history.paste_settings(index, tone, buffer, replace)
        }) {
            Ok(true) => Disposition::Applied,
            Ok(false) => Disposition::NoOp,
            Err(error) => {
                self.pod_message = error.detail();
                Disposition::Failed
            }
        }
    }

    pub(super) fn swap_tone_settings(&mut self) -> Disposition {
        let Some(index) = self
            .pod_selected
            .filter(|&index| self.pod_library.tone(index).is_some())
        else {
            return Disposition::Blocked;
        };
        let (message, disposition) = match self
            .with_tone_history(index, |history, tone, replace| {
                history.swap(index, tone, replace)
            }) {
            Ok(PodxtSwap::Captured) => (
                "Captured settings in the Swap Buffer.".into(),
                Disposition::Applied,
            ),
            Ok(PodxtSwap::NoChange) => (
                "This tone already matches the Swap Buffer.".into(),
                Disposition::NoOp,
            ),
            Ok(PodxtSwap::Exchanged) => (
                "Swapped tone settings locally.".into(),
                Disposition::Applied,
            ),
            Err(error) => (error.detail(), Disposition::Failed),
        };
        self.pod_message = message;
        disposition
    }

    pub(super) fn table_history(&mut self, redo: bool) -> Disposition {
        let Some(index) = self
            .pod_selected
            .filter(|&index| self.pod_library.tone(index).is_some())
        else {
            return Disposition::Blocked;
        };
        match self.with_tone_history(index, |history, tone, replace| {
            history.step(index, tone, redo, replace)
        }) {
            Ok(false) => Disposition::Blocked,
            Ok(true) => {
                self.refresh_selected_pod_name();
                self.pod_message = if redo {
                    "Tone edit redone."
                } else {
                    "Tone edit undone."
                }
                .into();
                Disposition::Applied
            }
            Err(error) => {
                self.pod_message = error.detail();
                Disposition::Failed
            }
        }
    }

    pub(super) fn metadata_panel(&mut self, ui: &mut egui::Ui, index: usize) {
        let panel = ui.collapsing("Tone metadata", |ui| {
            let Some(tone) = self.pod_library.tone(index) else {
                return;
            };
            let original = PodMetadata::ALL
                .into_iter()
                .filter_map(|key| {
                    tone.metadata(key)
                        .ok()
                        .map(|stored| (key, stored.unwrap_or_default()))
                })
                .collect::<BTreeMap<_, _>>();
            if self
                .parameter_panel
                .metadata
                .as_ref()
                .is_none_or(|draft| draft.index != index || draft.original != original)
            {
                if self.parameter_panel.take_dirty_metadata() {
                    diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::DiscardTextDraft)
                        .with_input(diagnostics::PodxtCommandInput::Other)
                        .record(Disposition::Applied);
                }
                self.parameter_panel.metadata = Some(MetadataDraft {
                    index,
                    values: original.clone(),
                    original,
                });
            }
            let draft = self.parameter_panel.metadata.as_mut().unwrap();
            for key in PodMetadata::ALL {
                ui.horizontal(|ui| {
                    ui.label(key.label());
                    if let Some(value) = draft.values.get_mut(&key) {
                        let response = if key == PodMetadata::Notes {
                            ui.text_edit_multiline(value)
                        } else {
                            ui.text_edit_singleline(value)
                        };
                        if response.changed() {
                            self.stage
                                .text_draft_log
                                .get_or_insert_with(|| diagnostics::operation(ui.ctx()));
                        }
                    } else {
                        ui.small("Stored field unavailable");
                    }
                });
            }
            if let Some(log) = self
                .pod_button_response(ui, "apply-metadata", "Apply metadata", true)
                .podxt_command(PodxtAction::ApplyMetadata)
            {
                let draft = self
                    .parameter_panel
                    .metadata
                    .take()
                    .expect("visible metadata draft");
                let generation = self.pod_document_generation;
                let outcome = self.table_edit(index, |tone| {
                    for (key, value) in &draft.values {
                        tone.set_metadata(*key, value)?;
                    }
                    Ok(PodModelChange::default())
                });
                match outcome {
                    Ok(()) if self.pod_document_generation == generation => {
                        log.finish(Disposition::NoOp);
                    }
                    Ok(()) => log.result(true),
                    Err(error) => {
                        log.result(false);
                        self.parameter_panel.metadata = Some(draft);
                        self.pod_message = error.detail();
                    }
                }
            }
        });
        panel
            .header_response
            .podxt_clicked(PodxtAction::ToggleToneMetadata);
    }
}
