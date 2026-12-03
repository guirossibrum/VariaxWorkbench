use serde::Serialize;
use std::path::PathBuf;

use super::Document;
use crate::{
    families::workbench_hd::{
        bank_bundle::{BANKS_PER_BUNDLE, PRESETS_PER_BANK},
        file_document::{Document as FileDocument, PresetEdits},
        preset::PresetParameter,
        preview::{FileKind, preset_name},
    },
    session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent},
};

/// Logical location within the loaded WB2 file. A standalone preset is 0/0.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
pub struct PresetSlot {
    bank_index: usize,
    slot_index: usize,
}

impl PresetSlot {
    pub fn new(bank_index: usize, slot_index: usize) -> Result<Self, String> {
        if bank_index >= BANKS_PER_BUNDLE || slot_index >= PRESETS_PER_BANK {
            return Err("Workbench HD bank or slot is out of range.".into());
        }
        Ok(Self {
            bank_index,
            slot_index,
        })
    }

    fn from_index(index: usize) -> Self {
        Self {
            bank_index: index / PRESETS_PER_BANK,
            slot_index: index % PRESETS_PER_BANK,
        }
    }

    fn index(self) -> usize {
        self.bank_index * PRESETS_PER_BANK + self.slot_index
    }
}

struct Entry {
    name: String,
    document: Document,
}

/// The editable presets from one source file. Each preset retains its own
/// parameters and history when selection moves elsewhere in the file.
#[derive(Default)]
pub struct Drafts {
    entries: Vec<Entry>,
    selected: usize,
}

impl Drafts {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let kind =
            FileKind::identify(bytes).ok_or("Expected a Workbench HD preset, bank, or bundle.")?;
        let entries = kind.map_presets(bytes, |preset| Entry {
            name: preset_name(preset),
            document: Document::new(preset.clone()),
        })?;
        Ok(Self {
            entries,
            selected: 0,
        })
    }

    pub fn selected(&self) -> Option<PresetSlot> {
        self.active().map(|_| PresetSlot::from_index(self.selected))
    }

    pub fn active(&self) -> Option<&Document> {
        self.entries.get(self.selected).map(|entry| &entry.document)
    }

    pub fn active_mut(&mut self) -> Option<&mut Document> {
        self.entries
            .get_mut(self.selected)
            .map(|entry| &mut entry.document)
    }

    pub fn entry(&self, slot: PresetSlot) -> Option<(&str, bool)> {
        self.entries
            .get(slot.index())
            .map(|entry| (entry.name.as_str(), entry.document.is_dirty()))
    }

    pub fn dirty_entries(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|entry| entry.document.is_dirty())
            .map(|entry| entry.name.as_str())
    }

    /// Supply full ordered known-group records for each changed preset to a
    /// lossless file writer. Clean presets need no patch.
    pub fn parameter_edits(&self) -> impl Iterator<Item = (usize, usize, &[PresetParameter])> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.document.is_dirty())
            .map(|(index, entry)| {
                let slot = PresetSlot::from_index(index);
                (
                    slot.bank_index,
                    slot.slot_index,
                    entry.document.parameters(),
                )
            })
    }

    /// Adopt all current parameter values as saved after publication succeeds.
    /// The loaded original and undo/redo steps remain available.
    pub fn mark_saved(&mut self) {
        for entry in &mut self.entries {
            entry.document.mark_saved();
        }
    }

    /// Publish the dirty records against the retained source and then update
    /// the saved checkpoint without replacing the selection or history.
    pub fn save_as(
        &mut self,
        source: &mut FileDocument,
        destination: PathBuf,
    ) -> Result<(), String> {
        let edits: Vec<_> = self
            .parameter_edits()
            .map(|(bank_index, slot_index, parameters)| PresetEdits {
                bank_index,
                slot_index,
                parameters,
            })
            .collect();
        source.save_as_with_edits(destination, &edits)?;
        self.mark_saved();
        Ok(())
    }

    pub fn select(
        &mut self,
        slot: PresetSlot,
        input: WidgetInput,
        operation: &Operation,
    ) -> Result<(), String> {
        let disposition = if slot.index() >= self.entries.len() {
            Disposition::Failed
        } else if slot.index() == self.selected {
            Disposition::NoOp
        } else {
            if let Some(document) = self.active_mut() {
                document.end_gesture();
            }
            self.selected = slot.index();
            Disposition::Applied
        };
        operation.workbench_hd_editor(input, WorkbenchHdIntent::SelectPreset { slot }, disposition);
        if disposition == Disposition::Failed {
            Err("That Workbench HD preset is outside the loaded file.".into())
        } else {
            Ok(())
        }
    }
}
