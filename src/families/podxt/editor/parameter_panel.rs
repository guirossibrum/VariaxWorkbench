use super::*;
use std::collections::BTreeMap;
use variax_workbench::HistoryAction;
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

    #[cfg(test)]
    pub(crate) fn table_edit_for_test(
        &mut self,
        index: usize,
        edit: impl FnOnce(&mut PodTone) -> Result<PodModelChange, ToneError>,
    ) -> Result<(), ToneError> {
        self.table_edit(index, edit)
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
        self.restore_file_history(if redo {
            HistoryAction::Redo
        } else {
            HistoryAction::Undo
        })
    }

    pub(super) fn file_history_available(&self, action: HistoryAction) -> bool {
        self.pod_bundle.as_ref().is_some_and(|bundle| {
            self.parameter_panel
                .history
                .can_restore_bundle(bundle, action)
        }) || ((self.pod_bundle.is_none() || action != HistoryAction::RevertToOriginal)
            && self.file_history_available_at(self.pod_selected, action))
    }

    pub(super) fn file_history_available_at(
        &self,
        index: Option<usize>,
        action: HistoryAction,
    ) -> bool {
        index.is_some_and(|index| {
            self.pod_library
                .tone(index)
                .is_some_and(|tone| self.parameter_panel.history.can_step(index, tone, action))
        })
    }

    pub(super) fn begin_file_history_gesture(&mut self, index: usize) {
        if let Some(tone) = self.pod_library.tone(index) {
            self.parameter_panel.history.begin_gesture(index, tone);
        }
    }

    pub(super) fn finish_file_history_gesture(&mut self) {
        self.parameter_panel
            .history
            .end_gesture(|index| self.pod_library.tone(index).cloned());
    }

    pub(super) fn restore_file_history(&mut self, action: HistoryAction) -> Disposition {
        let tone_step = action != HistoryAction::RevertToOriginal
            && self.file_history_available_at(self.pod_selected, action);
        if !tone_step && let Some(bundle) = &mut self.pod_bundle {
            return match self.parameter_panel.history.restore_bundle(
                &mut self.pod_library,
                bundle,
                action,
            ) {
                Ok(true) => {
                    self.pod_document_generation = self.pod_document_generation.wrapping_add(1);
                    self.clear_pod_stages();
                    self.parameter_panel.metadata = None;
                    self.parameter_panel.slider = None;
                    let selected = self
                        .pod_selected
                        .filter(|&index| index < self.pod_library.len())
                        .or_else(|| (!self.pod_library.is_empty()).then_some(0));
                    if let Some(index) = selected {
                        self.select_pod_index(index);
                    } else {
                        self.pod_selected = None;
                        self.pod_bank = 0;
                        self.refresh_selected_pod_name();
                    }
                    self.pod_message = "Restored the library snapshot.".into();
                    Disposition::Applied
                }
                Ok(false) => Disposition::NoOp,
                Err(error) => {
                    self.pod_message = error.detail();
                    Disposition::Failed
                }
            };
        }
        let Some(index) = self
            .pod_selected
            .filter(|&index| self.pod_library.tone(index).is_some())
        else {
            return Disposition::Blocked;
        };
        match self.with_tone_history(index, |history, tone, replace| {
            history.step(index, tone, action, replace)
        }) {
            Ok(false) => Disposition::NoOp,
            Ok(true) => {
                self.refresh_selected_pod_name();
                self.parameter_panel.metadata = None;
                self.parameter_panel.slider = None;
                self.pod_message = match action {
                    HistoryAction::Undo => "Tone edit undone.",
                    HistoryAction::Redo => "Tone edit redone.",
                    HistoryAction::RevertToOriginal => "Original tone restored.",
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
            let mut edits = Vec::new();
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
                            edits.push((key, value.clone()));
                        }
                    } else {
                        ui.small("Stored field unavailable");
                    }
                });
            }
            for (key, value) in edits {
                let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::ApplyMetadata)
                    .with_input(diagnostics::PodxtCommandInput::Keyboard);
                log.record(Disposition::Accepted);
                let generation = self.pod_document_generation;
                match self.table_edit(index, |tone| {
                    tone.set_metadata(key, &value)?;
                    Ok(PodModelChange::default())
                }) {
                    Ok(()) => {
                        if let Some(draft) = &mut self.parameter_panel.metadata {
                            draft.original.insert(key, value);
                        }
                        log.finish(if self.pod_document_generation == generation {
                            Disposition::NoOp
                        } else {
                            Disposition::Applied
                        });
                    }
                    Err(error) => {
                        log.result(false);
                        self.stage
                            .text_draft_log
                            .get_or_insert_with(|| diagnostics::operation(ui.ctx()));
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
