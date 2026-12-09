//! Document-local model and bank buffers. Buffer history shares the document history.
use super::{EditorDocument, PresetFile, validate_slot_model};
use std::{slice, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotBuffer {
    ModelClipboard,
    BankClipboard,
    ModelSwap,
    BankSwap,
}

impl SlotBuffer {
    pub fn is_bank(self) -> bool {
        matches!(self, Self::BankClipboard | Self::BankSwap)
    }

    fn is_swap(self) -> bool {
        matches!(self, Self::ModelSwap | Self::BankSwap)
    }
}

#[derive(Clone, Default)]
pub(super) struct SlotBuffers {
    entries: [Option<Arc<Snapshot>>; 4],
}

impl SlotBuffers {
    pub(super) fn same_contents(&self, other: &Self) -> bool {
        self.entries
            .iter()
            .zip(&other.entries)
            .all(|(left, right)| match (left, right) {
                (None, None) => true,
                (Some(left), Some(right)) => {
                    Arc::ptr_eq(left, right)
                        || (left.label == right.label && same_models(&left.models, &right.models))
                }
                _ => false,
            })
    }
}

struct Snapshot {
    label: String,
    models: Vec<PresetFile>,
}

fn same_models(left: &[PresetFile], right: &[PresetFile]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.as_bytes() == right.as_bytes())
}

impl EditorDocument {
    pub fn slot_buffer_label(&self, buffer: SlotBuffer) -> Option<&str> {
        self.state.buffers.entries[buffer as usize]
            .as_ref()
            .map(|snapshot| snapshot.label.as_str())
    }

    /// Capture the current model or bank contents for use elsewhere in this document.
    /// Recording a new buffer creates a history entry without changing file bytes.
    pub fn copy_to_slot_buffer(&mut self, buffer: SlotBuffer) -> Result<(), String> {
        let (label, models) = self.transfer_selection(buffer)?;
        if self.state.buffers.entries[buffer as usize]
            .as_ref()
            .is_some_and(|snapshot| {
                snapshot.label == label && same_models(&snapshot.models, models)
            })
        {
            return Ok(());
        }
        let snapshot = Snapshot {
            label,
            models: models.to_vec(),
        };
        self.end_gesture();
        let mut next = self.state.clone();
        next.buffers.entries[buffer as usize] = Some(Arc::new(snapshot));
        self.commit_state(next);
        Ok(())
    }

    /// Return destination and source labels after checking that a paste is admissible.
    pub fn slot_buffer_paste_labels(&self, buffer: SlotBuffer) -> Result<(String, &str), String> {
        let (label, _, snapshot) = self.paste_selection(buffer)?;
        Ok((label, &snapshot.label))
    }

    /// Paste or exchange with a buffer in one history entry.
    pub fn paste_from_slot_buffer(
        &mut self,
        buffer: SlotBuffer,
        exchange: bool,
    ) -> Result<(), String> {
        self.paste_buffer(buffer, exchange, false)
    }

    /// Workbench marks a device position unsynchronised on paste, even
    /// if the clipboard and destination have identical model bytes.
    pub fn paste_into_guitar_position(&mut self) -> Result<(), String> {
        self.paste_buffer(SlotBuffer::ModelClipboard, false, true)
    }

    fn paste_buffer(
        &mut self,
        buffer: SlotBuffer,
        exchange: bool,
        mark_position: bool,
    ) -> Result<(), String> {
        if exchange && !buffer.is_swap() {
            return Err("Choose a Swap Buffer to exchange models.".into());
        }
        let (label, models, snapshot) = self.paste_selection(buffer)?;
        let same_contents = same_models(&snapshot.models, models);
        let buffer_changed = exchange && (!same_contents || label != snapshot.label);
        let position = self
            .selection()
            .filter(|position| mark_position && !self.state.pasted_positions.contains(position));
        if same_contents && !buffer_changed && position.is_none() {
            return Ok(());
        }

        let mut next = self.state.clone();
        next.pasted_positions.extend(position);
        if buffer_changed {
            next.buffers.entries[buffer as usize] = Some(Arc::new(Snapshot {
                label,
                models: models.to_vec(),
            }));
        }
        if !same_contents {
            let bundle = next.bundle.as_mut().expect("validated bank selection");
            let start = if buffer.is_bank() { 0 } else { bundle.preset };
            bundle.file = Arc::new(
                bundle
                    .file
                    .with_replaced_models(bundle.bank, (start..).zip(&snapshot.models))?,
            );
            next.preset = Some(bundle.file.banks()[bundle.bank].presets()[bundle.preset].clone());
        }

        self.end_gesture();
        self.commit_state(next);
        Ok(())
    }

    fn paste_selection(
        &self,
        buffer: SlotBuffer,
    ) -> Result<(String, &[PresetFile], &Snapshot), String> {
        let snapshot = self.state.buffers.entries[buffer as usize]
            .as_deref()
            .ok_or("Copy a model or bank to this buffer first.")?;
        let (label, models) = self.transfer_selection(buffer)?;
        if models.len() != snapshot.models.len() {
            return Err(format!(
                "Choose a bank with {} model slots. The selected bank has {}.",
                snapshot.models.len(),
                models.len()
            ));
        }
        Ok((label, models, snapshot))
    }

    fn transfer_selection(&self, buffer: SlotBuffer) -> Result<(String, &[PresetFile]), String> {
        let (bank, slot) = self
            .selection()
            .ok_or("Open a bank or collection and select a model slot first.")?;
        if buffer.is_bank() {
            let selected = &self.banks().expect("validated bank selection")[bank];
            for model in selected.presets() {
                validate_slot_model(model)?;
            }
            let label = if selected.name.is_empty() {
                format!("Bank {}", bank + 1)
            } else {
                format!("{} (bank {})", selected.name, bank + 1)
            };
            Ok((label, selected.presets()))
        } else {
            let model = self.selected_slot_model()?;
            Ok((
                format!("{} (bank {}, slot {})", model.name(), bank + 1, slot + 1),
                slice::from_ref(model),
            ))
        }
    }
}

/// A librarian transfer copies saved in-memory model data in either direction.
#[derive(Clone, Copy, Debug)]
pub enum LibraryTransfer {
    Get,
    Send,
}

pub fn save_selected_variax_models(
    directory: &std::path::Path,
    models: &[PresetFile],
) -> Result<Vec<std::path::PathBuf>, String> {
    crate::shared::document::save_named_copies(
        directory,
        "vwm",
        models.iter().map(|model| (model.name(), model.as_bytes())),
    )
}

pub enum CollectionEdit<'a> {
    AddFolder(&'a str),
    Delete { model: bool },
    Move { model: bool, to: usize },
}

impl EditorDocument {
    pub fn rename_library_row(
        &mut self,
        row: crate::bundle::LibraryRow,
        name: &str,
    ) -> Result<(), String> {
        let file = self.bundle().ok_or("Open a bundle or collection first.")?;
        let next = if let Some(slot) = row.slot {
            let mut model = file
                .banks()
                .get(row.bank)
                .and_then(|bank| bank.presets().get(slot))
                .ok_or("Model position is out of range.")?
                .clone();
            model.rename(name)?;
            file.with_replaced_models(row.bank, [(slot, &model)])?
        } else {
            file.with_renamed_bank(row.bank, name)?
        };
        let bank = self.selected_bank().map_or(0, |(bank, _)| bank);
        self.replace_library_tree(next, bank, self.selection().map_or(0, |(_, slot)| slot));
        Ok(())
    }

    pub fn drop_library_rows(
        &mut self,
        source: Option<&crate::bundle::BundleFile>,
        rows: &[crate::bundle::LibraryRow],
        target: crate::bundle::LibraryDrop,
        copy: bool,
    ) -> Result<(), String> {
        let current = crate::bundle::LibraryRow {
            bank: self.selected_bank().map_or(0, |(bank, _)| bank),
            slot: self.selection().map(|(_, slot)| slot),
        };
        let (file, current) = self
            .bundle()
            .ok_or("Open a bundle or collection first.")?
            .drop_rows(source, rows, target, copy, current)?;
        self.replace_library_tree(file, current.bank, current.slot.unwrap_or_default());
        Ok(())
    }

    pub fn delete_library_rows(
        &mut self,
        rows: &[crate::bundle::LibraryRow],
    ) -> Result<(), String> {
        use crate::bundle::LibraryRow;
        let file = self.bundle().ok_or("Open a bundle or collection first.")?;
        let rows: std::collections::BTreeSet<_> = rows.iter().copied().collect();
        let mut next = file.clone();
        for row in rows.iter().rev() {
            if row.slot.is_none()
                || !rows.contains(&LibraryRow {
                    bank: row.bank,
                    slot: None,
                })
            {
                next = next.delete_item(row.bank, row.slot)?;
            }
        }
        let bank = self.selected_bank().map_or(0, |(bank, _)| bank);
        self.replace_library_tree(next, bank, 0);
        Ok(())
    }

    pub fn unlock_library(&mut self) -> Result<(), String> {
        let file = self
            .bundle()
            .ok_or("Open a fixed bundle first.")?
            .unlocked_copy()?;
        let bank = self.selected_bank().map_or(0, |(bank, _)| bank);
        let slot = self.selection().map_or(0, |(_, slot)| slot);
        self.replace_library_tree(file, bank, slot);
        Ok(())
    }

    fn replace_library_tree(&mut self, file: crate::bundle::BundleFile, bank: usize, slot: usize) {
        if file.as_bytes() == self.as_bytes() {
            if self.selection().is_some() && self.selection() != Some((bank, slot)) {
                let _ = self.select(bank, slot);
            }
            return;
        }
        let bank = bank.min(file.banks().len() - 1);
        let models = file.banks()[bank].presets();
        let slot = slot.min(models.len().saturating_sub(1));
        let preset = models.get(slot).cloned();
        self.end_gesture();
        let mut next = self.state.clone();
        next.bundle = Some(super::SelectedBundle {
            file: Arc::new(file),
            bank,
            preset: slot,
            bank_selected: true,
            slot_selected: preset.is_some(),
            working_buffer: false,
            working_matches: None,
        });
        next.preset = preset;
        self.commit_state(next);
    }
}

impl EditorDocument {
    pub fn edit_collection(&mut self, edit: CollectionEdit<'_>) -> Result<(), String> {
        let selected = self
            .state
            .bundle
            .as_ref()
            .ok_or("Open a collection first.")?;
        let (mut bank, mut slot) = (selected.bank, selected.preset);
        let file = match edit {
            CollectionEdit::AddFolder(name) => selected.file.append_folder(name)?,
            CollectionEdit::Delete { model } => {
                let file = selected.file.delete_item(bank, model.then_some(slot))?;
                bank = bank.min(file.banks().len() - 1);
                slot = if model {
                    slot.min(file.banks()[bank].presets().len().saturating_sub(1))
                } else {
                    0
                };
                file
            }
            CollectionEdit::Move { model, to } => {
                let file = selected.file.move_item(bank, model.then_some(slot), to)?;
                if model {
                    slot = to;
                } else {
                    bank = to;
                }
                file
            }
        };
        self.replace_library_tree(file, bank, slot);
        Ok(())
    }

    pub fn save_unlocked_collection(&self, path: &std::path::Path) -> Result<(), String> {
        let file = self
            .bundle()
            .ok_or("Open a fixed bundle first.")?
            .unlocked_copy()?;
        super::save_new(path, file.as_bytes())
    }

    pub fn models_for_export(
        &self,
        positions: &[(usize, usize)],
    ) -> Result<Vec<PresetFile>, String> {
        let banks = self.banks().ok_or("Open a library first.")?;
        positions
            .iter()
            .map(|&(bank, slot)| {
                banks
                    .get(bank)
                    .and_then(|bank| bank.presets().get(slot))
                    .cloned()
                    .ok_or_else(|| {
                        format!("Position {}:{} is outside the library.", bank + 1, slot + 1)
                    })
            })
            .collect()
    }

    pub fn transfer_library_models(
        &mut self,
        direction: LibraryTransfer,
        bank: usize,
        slot: Option<usize>,
    ) -> Result<(), String> {
        let (active_bank, active_slot) =
            self.selection().ok_or("Select a library position first.")?;
        let (from_bank, to_bank, positions) = match (direction, slot) {
            (LibraryTransfer::Get, Some(slot)) => (bank, active_bank, vec![(slot, active_slot)]),
            (LibraryTransfer::Send, Some(slot)) => (active_bank, bank, vec![(active_slot, slot)]),
            (direction, None) => {
                let (from, to) = match direction {
                    LibraryTransfer::Get => (bank, active_bank),
                    LibraryTransfer::Send => (active_bank, bank),
                };
                let banks = self.banks().expect("library selection");
                let source = banks
                    .get(from)
                    .ok_or("Source bank is outside the library.")?;
                let target = banks
                    .get(to)
                    .ok_or("Destination bank is outside the library.")?;
                if source.presets().len() != target.presets().len() {
                    return Err("Select banks with the same number of model positions.".into());
                }
                (
                    from,
                    to,
                    (0..source.presets().len())
                        .map(|index| (index, index))
                        .collect(),
                )
            }
        };
        let banks = self.banks().expect("library selection");
        let source = banks
            .get(from_bank)
            .ok_or("Source bank is outside the library.")?;
        let target = banks
            .get(to_bank)
            .ok_or("Destination bank is outside the library.")?;
        let replacements = positions
            .into_iter()
            .map(|(from, to)| {
                let source = source
                    .presets()
                    .get(from)
                    .ok_or("Source position is outside the bank.")?;
                let target = target
                    .presets()
                    .get(to)
                    .ok_or("Destination position is outside the bank.")?;
                validate_slot_model(source)?;
                validate_slot_model(target)?;
                Ok((to, source.clone()))
            })
            .collect::<Result<Vec<_>, String>>()?;

        let mut next = self.state.clone();
        let bundle = next.bundle.as_mut().expect("validated library");
        let changed = bundle.file.with_replaced_models(
            to_bank,
            replacements.iter().map(|(slot, model)| (*slot, model)),
        )?;
        if changed.as_bytes() != bundle.file.as_bytes() {
            bundle.file = Arc::new(changed);
            next.preset = Some(bundle.file.banks()[active_bank].presets()[active_slot].clone());
            self.end_gesture();
            self.commit_state(next);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn collection() -> EditorDocument {
        EditorDocument::from_file_bytes(
            include_bytes!("../../../../../tests/fixtures/synthetic-collection.l6c").to_vec(),
            Path::new("library.l6c"),
        )
        .unwrap()
    }

    #[test]
    fn model_clipboard_paste_and_swap_have_separate_single_undo_steps() {
        let mut doc = collection();
        let original = doc.as_bytes().to_vec();
        let first = doc.selection().unwrap();
        assert_eq!(first, (1, 0));
        let source = doc.preset().as_bytes().to_vec();
        doc.copy_to_slot_buffer(SlotBuffer::ModelClipboard).unwrap();
        let clipboard_label = doc
            .slot_buffer_label(SlotBuffer::ModelClipboard)
            .unwrap()
            .to_owned();
        assert_eq!(doc.as_bytes(), original);
        assert!(!doc.is_dirty());
        assert!(doc.can_undo());
        assert!(
            collection()
                .slot_buffer_label(SlotBuffer::ModelClipboard)
                .is_none()
        );

        doc.undo();
        assert!(doc.slot_buffer_label(SlotBuffer::ModelClipboard).is_none());
        assert!(!doc.can_undo());
        doc.redo();
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::ModelClipboard),
            Some(clipboard_label.as_str())
        );

        doc.select(2, 1).unwrap();
        let destination = doc.preset().as_bytes().to_vec();
        doc.paste_from_slot_buffer(SlotBuffer::ModelClipboard, false)
            .unwrap();
        assert_eq!(doc.preset().as_bytes(), source);
        assert!(doc.slot_is_dirty(2, 1));
        assert!(!doc.slot_is_dirty(1, 0));
        doc.undo();
        assert_eq!(doc.preset().as_bytes(), destination);
        assert!(!doc.is_dirty());
        doc.redo();
        assert_eq!(doc.preset().as_bytes(), source);
        doc.undo();

        doc.copy_to_slot_buffer(SlotBuffer::ModelSwap).unwrap();
        let swap_label = doc
            .slot_buffer_label(SlotBuffer::ModelSwap)
            .unwrap()
            .to_owned();
        doc.select(first.0, first.1).unwrap();
        doc.paste_from_slot_buffer(SlotBuffer::ModelSwap, true)
            .unwrap();
        assert_eq!(doc.preset().as_bytes(), destination);
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::ModelSwap),
            Some(clipboard_label.as_str())
        );
        assert!(doc.slot_is_dirty(first.0, first.1));
        assert!(!doc.slot_is_dirty(2, 1));
        doc.undo();
        assert_eq!(doc.as_bytes(), original);
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::ModelSwap),
            Some(swap_label.as_str())
        );
        doc.redo();
        assert_eq!(doc.preset().as_bytes(), destination);
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::ModelSwap),
            Some(clipboard_label.as_str())
        );
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::ModelClipboard),
            Some(clipboard_label.as_str())
        );

        doc.select(2, 2).unwrap();
        doc.paste_from_slot_buffer(SlotBuffer::ModelSwap, false)
            .unwrap();
        assert_eq!(doc.preset().as_bytes(), source);
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::ModelSwap),
            Some(clipboard_label.as_str())
        );
    }

    #[test]
    fn mismatched_bank_counts_leave_the_buffer_file_selection_and_redo_intact() {
        let mut doc = collection();
        let original = doc.as_bytes().to_vec();
        doc.copy_to_slot_buffer(SlotBuffer::BankClipboard).unwrap();
        doc.copy_to_slot_buffer(SlotBuffer::BankSwap).unwrap();
        doc.copy_to_slot_buffer(SlotBuffer::ModelClipboard).unwrap();
        doc.undo();
        assert!(doc.can_redo());

        doc.select(2, 1).unwrap();
        for (buffer, exchange) in [
            (SlotBuffer::BankClipboard, false),
            (SlotBuffer::BankSwap, true),
        ] {
            let error = doc.slot_buffer_paste_labels(buffer).unwrap_err();
            assert!(error.contains("2 model slots") && error.contains("has 3"));
            assert!(doc.paste_from_slot_buffer(buffer, exchange).is_err());
        }
        assert!(
            doc.paste_from_slot_buffer(SlotBuffer::BankClipboard, true)
                .is_err()
        );
        assert_eq!(doc.as_bytes(), original);
        assert_eq!(doc.selection(), Some((2, 1)));
        assert!(doc.can_redo());
        assert_eq!(
            doc.slot_buffer_label(SlotBuffer::BankSwap),
            doc.slot_buffer_label(SlotBuffer::BankClipboard)
        );
        assert!(doc.slot_buffer_label(SlotBuffer::ModelClipboard).is_none());
    }
}

#[cfg(test)]
mod direct_tests {
    use super::*;
    use crate::bundle::BundleFile;

    #[test]
    fn collection_mutations_preserve_the_original_fixed_file_and_are_undoable() {
        let fixed = BundleFile::new_default_bundle().unwrap();
        let source = fixed.as_bytes().to_vec();
        let mut doc = EditorDocument::from_bundle(fixed, Default::default()).unwrap();
        assert!(
            doc.edit_collection(CollectionEdit::Delete { model: true })
                .is_err()
        );
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("copy.l6c");
        doc.save_unlocked_collection(&target).unwrap();
        assert_eq!(doc.as_bytes(), source);
        let mut collection = EditorDocument::open(&target).unwrap();
        assert!(!collection.bundle().unwrap().fixed);
        let original = collection.as_bytes().to_vec();
        assert_eq!(collection.banks().unwrap().len(), 12);
        collection
            .edit_collection(CollectionEdit::AddFolder("Encore"))
            .unwrap();
        collection.select_bank(12).unwrap();
        collection
            .edit_collection(CollectionEdit::Move {
                model: false,
                to: 0,
            })
            .unwrap();
        assert_eq!(collection.selected_bank().unwrap().1.name, "Encore");
        collection
            .edit_collection(CollectionEdit::Delete { model: false })
            .unwrap();
        assert_eq!(collection.as_bytes(), original);
        collection.undo();
        assert_eq!(collection.selected_bank().unwrap().1.name, "Encore");
        assert_eq!(std::fs::read(target).unwrap(), original);
    }

    #[test]
    fn direct_get_and_send_change_only_the_destination_and_keep_selection() {
        let mut doc = EditorDocument::from_bundle(
            BundleFile::new_default_bundle().unwrap(),
            Default::default(),
        )
        .unwrap();
        doc.select(0, 0).unwrap();
        doc.apply(|model| model.rename("Copied Model")).unwrap();
        let before = doc.as_bytes().to_vec();
        let target_name = doc.banks().unwrap()[1].name.clone();
        let model = doc.preset().as_bytes().to_vec();

        doc.transfer_library_models(LibraryTransfer::Send, 1, None)
            .unwrap();
        assert_eq!(doc.banks().unwrap()[1].name, target_name);
        assert_eq!(doc.banks().unwrap()[1].presets()[0].as_bytes(), model);
        assert_eq!(doc.selection(), Some((0, 0)));
        doc.undo();
        assert_eq!(doc.as_bytes(), before);

        let other = doc.banks().unwrap()[1].presets()[2].as_bytes().to_vec();
        doc.transfer_library_models(LibraryTransfer::Get, 1, Some(2))
            .unwrap();
        assert_eq!(doc.preset().as_bytes(), other);
        assert_eq!(doc.banks().unwrap()[1].presets()[2].as_bytes(), other);
        assert_eq!(doc.selection(), Some((0, 0)));
        let exported = doc.models_for_export(&[(0, 0), (1, 2)]).unwrap();
        let output = tempfile::tempdir().unwrap();
        for file in save_selected_variax_models(output.path(), &exported).unwrap() {
            assert_eq!(std::fs::read(file).unwrap(), other);
        }
        doc.undo();
        assert_eq!(doc.as_bytes(), before);
        assert!(
            doc.transfer_library_models(LibraryTransfer::Get, 50, None)
                .is_err()
        );
        assert_eq!(doc.as_bytes(), before);
    }
}

#[cfg(test)]
mod grouped_browser_tests {
    use super::*;
    use crate::bundle::{BundleFile, LibraryDrop, LibraryRow};
    use std::path::PathBuf;

    fn model(bank: usize, slot: usize) -> LibraryRow {
        LibraryRow {
            bank,
            slot: Some(slot),
        }
    }

    fn folder(bank: usize) -> LibraryRow {
        LibraryRow { bank, slot: None }
    }

    fn names(doc: &EditorDocument, bank: usize) -> Vec<&str> {
        doc.banks().unwrap()[bank]
            .presets()
            .iter()
            .map(PresetFile::name)
            .collect()
    }

    #[test]
    fn group_swaps_fixed_positions_in_tree_order_and_preserves_the_playing_model() {
        let mut document =
            EditorDocument::from_bundle(BundleFile::new_default_bundle().unwrap(), PathBuf::new())
                .unwrap();
        for bank in 0..4 {
            document
                .rename_library_row(folder(bank), &format!("Bank {bank}"))
                .unwrap();
            for slot in 0..5 {
                document
                    .rename_library_row(model(bank, slot), &format!("Model {bank}-{slot}"))
                    .unwrap();
            }
        }
        let before = document.as_bytes().to_vec();
        document.select(0, 1).unwrap();
        document
            .drop_library_rows(
                None,
                &[model(0, 3), model(0, 1)],
                LibraryDrop::On(model(1, 2)),
                false,
            )
            .unwrap();
        assert_eq!(document.selection(), Some((1, 2)));
        assert_eq!(document.preset().name(), "Model 0-1");
        assert_eq!(&names(&document, 1)[2..4], ["Model 0-1", "Model 0-3"]);
        assert_eq!(names(&document, 0)[1], "Model 1-2");
        assert_eq!(names(&document, 0)[3], "Model 1-3");
        assert!(document.slot_is_unsent(0, 1));
        document.undo();
        assert_eq!(document.as_bytes(), before);

        document
            .drop_library_rows(
                None,
                &[folder(1), folder(0)],
                LibraryDrop::On(folder(2)),
                false,
            )
            .unwrap();
        assert_eq!(document.selection(), Some((2, 1)));
        assert_eq!(document.banks().unwrap()[2].name, "Bank 0");
        assert_eq!(document.banks().unwrap()[3].name, "Bank 1");
        assert_eq!(document.banks().unwrap()[0].name, "Bank 2");
        assert_eq!(document.banks().unwrap()[1].name, "Bank 3");
        assert!(
            BundleFile::parse(document.as_bytes().to_vec())
                .unwrap()
                .fixed
        );
    }

    #[test]
    fn group_copy_and_insert_round_trip_and_keep_both_sources_unchanged() {
        let mut source =
            EditorDocument::from_bundle(BundleFile::new_default_bundle().unwrap(), PathBuf::new())
                .unwrap();
        for slot in 0..5 {
            source
                .rename_library_row(model(0, slot), &format!("Model {slot}"))
                .unwrap();
        }
        let original = source.as_bytes().to_vec();
        let mut target =
            EditorDocument::from_bundle(BundleFile::new_collection().unwrap(), PathBuf::new())
                .unwrap();
        target
            .edit_collection(CollectionEdit::AddFolder("Destination"))
            .unwrap();
        target
            .drop_library_rows(
                source.bundle(),
                &[model(0, 4), model(0, 0), model(0, 2)],
                LibraryDrop::On(folder(0)),
                true,
            )
            .unwrap();
        assert_eq!(names(&target, 0), ["Model 0", "Model 2", "Model 4"]);
        target.select(0, 2).unwrap();
        target
            .drop_library_rows(
                None,
                &[model(0, 0), model(0, 2)],
                LibraryDrop::On(folder(1)),
                false,
            )
            .unwrap();
        assert_eq!(names(&target, 0), ["Model 2"]);
        assert_eq!(names(&target, 1), ["Model 0", "Model 4"]);
        assert_eq!(target.selection(), Some((1, 1)));
        let path = tempfile::tempdir().unwrap();
        let copy = path.path().join("copy.l6c");
        target.save_as(&copy).unwrap();
        let reopened = EditorDocument::open(&copy).unwrap();
        assert_eq!(reopened.as_bytes(), target.as_bytes());
        assert_eq!(source.as_bytes(), original);

        // A cloned folder conforms to the collection and carries its models.
        target
            .drop_library_rows(
                source.bundle(),
                &[folder(0), folder(2)],
                LibraryDrop::After(folder(1)),
                true,
            )
            .unwrap();
        assert_eq!(target.banks().unwrap().len(), 4);
        assert!(!target.banks().unwrap()[2].fixed);
        assert_eq!(
            names(&target, 2),
            ["Model 0", "Model 1", "Model 2", "Model 3", "Model 4"]
        );
    }

    #[test]
    fn grouped_operations_refuse_incompatible_or_invalid_targets_without_partial_edits() {
        let mut fixed =
            EditorDocument::from_bundle(BundleFile::new_default_bundle().unwrap(), PathBuf::new())
                .unwrap();
        let before = fixed.as_bytes().to_vec();
        assert!(
            fixed
                .drop_library_rows(
                    None,
                    &[model(0, 0), model(0, 88)],
                    LibraryDrop::On(model(1, 0)),
                    false
                )
                .is_err()
        );
        assert!(
            fixed
                .drop_library_rows(
                    None,
                    &[model(0, 0)],
                    LibraryDrop::Before(model(1, 0)),
                    false
                )
                .is_err()
        );
        assert!(
            fixed
                .delete_library_rows(&[folder(0), model(1, 0)])
                .is_err()
        );
        assert_eq!(fixed.as_bytes(), before);
        assert!(!fixed.can_undo());

        fixed.unlock_library().unwrap();
        assert_eq!(fixed.extension(), "l6c");
        fixed
            .delete_library_rows(&[folder(0), model(0, 0), model(1, 0), model(1, 2)])
            .unwrap();
        assert_eq!(fixed.banks().unwrap().len(), 11);
        assert_eq!(fixed.banks().unwrap()[0].presets().len(), 3);
        fixed.undo();
        assert_eq!(fixed.banks().unwrap().len(), 12);
        fixed.undo();
        assert_eq!(fixed.as_bytes(), before);
    }
}
