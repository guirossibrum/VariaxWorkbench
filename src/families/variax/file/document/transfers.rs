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
        if file.as_bytes() == selected.file.as_bytes() {
            return Ok(());
        }
        let preset = file.banks()[bank].presets().get(slot).cloned();
        self.end_gesture();
        let mut next = self.state.clone();
        next.bundle = Some(super::SelectedBundle {
            file: Arc::new(file),
            bank,
            preset: slot,
        });
        next.preset = preset;
        self.commit_state(next);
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
