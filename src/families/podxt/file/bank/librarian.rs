use super::*;
use crate::families::podxt::swap_librarian_rows;
use std::fmt::Write as _;
use std::path::PathBuf;

/// An empty Line 6 Edit collection starts with one editable folder.
pub fn new_empty_podxt_collection() -> Result<PodBundleLibrary, ToneError> {
    pod_bundle_from_tones(false, &[("New Folder", Vec::new())])
}

impl PodBundleLibrary {
    pub fn is_collection(&self) -> bool {
        self.collection
    }

    /// Convert in memory so the original bundle can be saved independently.
    pub fn unlock(&mut self) -> Result<(), ToneError> {
        if self.collection {
            return Ok(());
        }
        let mut bytes = self.bytes.clone();
        bytes[8..12].copy_from_slice(b"L6CO");
        for bank in &self.banks {
            bytes[bank.chunk_start + 8..bank.chunk_start + 12].copy_from_slice(b"FLDR");
        }
        self.apply_librarian_edit(bytes)
    }

    /// Restrict bank-structure edits to homogeneous existing fixed bundles.
    pub fn empty_bank_structure_editable(&self) -> bool {
        !self.collection
            && !self.banks.is_empty()
            && self.banks.iter().all(|bank| !bank.folder)
            && (0..self.bank_count()).all(|bank| {
                (0..self.preset_count(bank).unwrap_or(0)).all(|slot| {
                    self.tone(bank, slot).is_ok_and(|tone| {
                        tone.container() == ContainerKind::L6pa
                            && tone.device_id() == PODXT_LIVE_TONE_ID
                    })
                })
            })
    }

    /// Append an empty fixed bank, leaving all existing chunks unchanged.
    pub fn add_empty_bank(&mut self, name: &str) -> Result<(), ToneError> {
        if !self.empty_bank_structure_editable() {
            return Err(ToneError::format(
                "Bank edits require a homogeneous PODxt Live L6BA bundle.",
            ));
        }
        let mut info = vec![0; 68];
        info[4..].copy_from_slice(&folder_name(name)?);
        let mut data = b"BANK".to_vec();
        data.extend(chunk(b"BINF", &info));
        let encoded = chunk(b"LIST", &data);
        if self.bytes.len() + encoded.len() > BUNDLE_BYTES_CEILING as usize {
            return Err(ToneError::format(
                "POD bank exceeds the 16 MiB offline librarian ceiling",
            ));
        }
        let mut bytes = self.bytes.clone();
        bytes.extend(encoded);
        self.apply_librarian_edit(bytes)
    }

    /// Delete an empty fixed bank; nonempty banks are never removed here.
    pub fn delete_empty_bank(&mut self, index: usize) -> Result<(), ToneError> {
        if !self.empty_bank_structure_editable() {
            return Err(ToneError::format(
                "Bank edits require a homogeneous PODxt Live L6BA bundle.",
            ));
        }
        let bank = self
            .banks
            .get(index)
            .ok_or_else(|| ToneError::format("Bank index is outside the file."))?;
        if !bank.entry_ranges.is_empty() {
            return Err(ToneError::format("Only an empty bank can be deleted."));
        }
        let mut bytes = self.bytes.clone();
        bytes.drain(bank_span(bank));
        self.apply_librarian_edit(bytes)
    }

    pub fn add_folder(&mut self, name: &str) -> Result<(), ToneError> {
        if !self.collection {
            return Err(ToneError::format(
                "Unlock the bundle before adding a folder.",
            ));
        }
        let mut info = vec![0; 68];
        info[4..].copy_from_slice(&folder_name(name)?);
        let mut data = b"FLDR".to_vec();
        data.extend(chunk(b"BINF", &info));
        let mut bytes = self.bytes.clone();
        bytes.extend(chunk(b"LIST", &data));
        self.apply_librarian_edit(bytes)
    }

    pub fn rename_folder(&mut self, folder: usize, name: &str) -> Result<(), ToneError> {
        let bank = self.folder(folder)?;
        let mut bytes = self.bytes.clone();
        bytes[bank.name_start..bank.name_start + 64].copy_from_slice(&folder_name(name)?);
        self.apply_librarian_edit(bytes)
    }

    pub fn delete_folder(&mut self, folder: usize) -> Result<(), ToneError> {
        let bank = self.folder(folder)?;
        let mut bytes = self.bytes.clone();
        bytes.drain(bank_span(bank));
        if self.bank_count() == 1 {
            let fallback = new_empty_podxt_collection()?;
            bytes.extend_from_slice(&fallback.bytes[bank_span(&fallback.banks[0])]);
        }
        self.apply_librarian_edit(bytes)
    }

    pub fn move_folder(&mut self, from: usize, to: usize) -> Result<(), ToneError> {
        self.folder(from)?;
        self.folder(to)?;
        if from == to {
            return Ok(());
        }
        let mut order: Vec<_> = (0..self.bank_count()).collect();
        let moving = order.remove(from);
        order.insert(to, moving);
        self.apply_bank_order(&order)
    }

    /// Insert selected folders at a boundary in the original tree.
    pub fn move_selected_folders(
        &mut self,
        selection: &[usize],
        boundary: usize,
    ) -> Result<(), ToneError> {
        if boundary > self.bank_count() {
            return Err(ToneError::format("Folder boundary is outside the library."));
        }
        let selected: std::collections::BTreeSet<_> = selection.iter().copied().collect();
        for &folder in &selected {
            self.folder(folder)?;
        }
        let mut order: Vec<_> = (0..self.bank_count())
            .filter(|folder| !selected.contains(folder))
            .collect();
        let index = boundary - selected.range(..boundary).count();
        order.splice(index..index, selected);
        self.apply_bank_order(&order)
    }

    /// Drop banks on a bank row, pairing the selection with successive rows.
    pub fn swap_selected_folders(
        &mut self,
        selection: &[usize],
        target: usize,
    ) -> Result<(), ToneError> {
        self.folder(target)?;
        let mut order: Vec<_> = (0..self.bank_count()).collect();
        let result = swap_librarian_rows(
            selection,
            target,
            target..order.len(),
            |source, destination| {
                self.folder(source)?;
                self.folder(destination)?;
                order.swap(source, destination);
                Ok(())
            },
        );
        self.apply_bank_order(&order)?;
        result
    }

    fn apply_bank_order(&mut self, order: &[usize]) -> Result<(), ToneError> {
        if order.iter().copied().eq(0..self.bank_count()) {
            return Ok(());
        }
        let mut bytes = Vec::with_capacity(self.bytes.len());
        let mut offset = 0;
        for (bank, &source) in self.banks.iter().zip(order) {
            let destination = bank_span(bank);
            bytes.extend_from_slice(&self.bytes[offset..destination.start]);
            bytes.extend_from_slice(&self.bytes[bank_span(&self.banks[source])]);
            offset = destination.end;
        }
        bytes.extend_from_slice(&self.bytes[offset..]);
        self.apply_librarian_edit(bytes)
    }

    pub fn insert_tone(
        &mut self,
        folder: usize,
        position: usize,
        tone: &PodTone,
    ) -> Result<(), ToneError> {
        let bank = self.folder(folder)?;
        let offset = match bank.entry_ranges.get(position) {
            Some(range) => range.start,
            None if position == bank.entry_ranges.len() => bank.chunk_start + 8 + bank.data_length,
            None => return Err(ToneError::format("Tone position is outside the folder.")),
        };
        let mut bytes = self.bytes.clone();
        let encoded = tone.as_bytes();
        let pad = encoded.len() & 1;
        let bank_len = bank.data_length + encoded.len() + pad;
        bytes.splice(
            offset..offset,
            encoded.iter().copied().chain((pad == 1).then_some(0)),
        );
        bytes[bank.chunk_start + 4..bank.chunk_start + 8]
            .copy_from_slice(&(bank_len as u32).to_be_bytes());
        self.apply_librarian_edit(bytes)
    }

    pub fn copy_tone_to(
        &mut self,
        bank: usize,
        position: usize,
        tone: &PodTone,
    ) -> Result<(), ToneError> {
        if !self.membership_editable(bank)
            && self.tone(bank, position)?.container() != tone.container()
        {
            return Err(ToneError::format(
                "The tone type must match the fixed bank slot.",
            ));
        }
        self.replace_tone(bank, position, tone)
    }

    pub fn move_tone_to_folder(
        &mut self,
        from_bank: usize,
        from_slot: usize,
        to_bank: usize,
        to_slot: usize,
    ) -> Result<(), ToneError> {
        if from_bank == to_bank {
            return self.move_entry(from_bank, from_slot, to_slot).map(|_| ());
        }
        let mut next = self.clone();
        let tone = next.tone(from_bank, from_slot)?;
        next.delete_collection_tone(from_bank, from_slot)?;
        next.insert_tone(to_bank, to_slot, &tone)?;
        *self = next;
        Ok(())
    }

    /// Move the selected tones, in tree order, to the end of an unlocked folder.
    pub fn move_selected_tones(
        &mut self,
        selection: &[(usize, usize)],
        target: usize,
    ) -> Result<(), ToneError> {
        let end = self.folder(target)?.entry_ranges.len();
        self.insert_selected_tones(selection, target, end)
    }

    pub fn insert_selected_tones(
        &mut self,
        selection: &[(usize, usize)],
        target: usize,
        boundary: usize,
    ) -> Result<(), ToneError> {
        let count = self
            .preset_count(target)
            .ok_or_else(|| ToneError::format("Bank is outside the library."))?;
        if boundary > count {
            return Err(ToneError::format("Tone boundary is outside the folder."));
        }
        let positions: std::collections::BTreeSet<_> = selection.iter().copied().collect();
        if !self.membership_editable(target) {
            let mut order: Vec<_> = (0..count)
                .filter(|&slot| !positions.contains(&(target, slot)))
                .collect();
            for &(bank, slot) in &positions {
                if bank != target || slot >= count {
                    return Err(ToneError::format(
                        "Reorder entries within the same fixed bank.",
                    ));
                }
            }
            let start = boundary - positions.range((target, 0)..(target, boundary)).count();
            order.splice(start..start, positions.into_iter().map(|(_, slot)| slot));
            let mut next = self.clone();
            for (destination, source) in order.into_iter().enumerate() {
                if destination != source {
                    let tone = self.tone(target, source)?;
                    if tone.container() == ContainerKind::L6as {
                        return Err(ToneError::format("Amp setups cannot be reordered."));
                    }
                    next.copy_tone_to(target, destination, &tone)?;
                }
            }
            *self = next;
            return Ok(());
        }
        let tones = positions
            .iter()
            .map(|&(bank, slot)| self.tone(bank, slot))
            .collect::<Result<Vec<_>, _>>()?;
        let start = boundary - positions.range((target, 0)..(target, boundary)).count();
        let mut next = self.clone();
        for (bank, slot) in positions.into_iter().rev() {
            if self.membership_editable(bank) {
                next.delete_collection_tone(bank, slot)?;
            }
        }
        for (slot, tone) in (start..).zip(&tones) {
            next.insert_tone(target, slot, tone)?;
        }
        *self = next;
        Ok(())
    }

    pub fn swap_selected_tones(
        &mut self,
        selection: &[(usize, usize)],
        target: (usize, usize),
    ) -> Result<(), ToneError> {
        self.tone(target.0, target.1)?;
        let mut next = self.clone();
        let count = self.preset_count(target.0).expect("validated bank");
        let destinations = (target.1..count).map(|slot| (target.0, slot));
        let result = swap_librarian_rows(selection, target, destinations, |source, destination| {
            if !self.membership_editable(target.0)
                && next.tone(source.0, source.1)?.container() == ContainerKind::L6as
            {
                return Err(ToneError::format(
                    "Amp setups cannot be swapped in a fixed bank.",
                ));
            }
            next.swap_library_tones(source, destination)
        });
        *self = next;
        result
    }

    pub fn rename_library_tone(
        &mut self,
        bank: usize,
        slot: usize,
        name: &str,
    ) -> Result<(), ToneError> {
        self.edit_tone(bank, slot, |tone| {
            if tone.container() == ContainerKind::L6as {
                return Err(ToneError::format("Amp setup names cannot be changed."));
            }
            tone.rename(name)
        })
    }

    pub fn swap_library_tones(
        &mut self,
        first: (usize, usize),
        second: (usize, usize),
    ) -> Result<(), ToneError> {
        let first_tone = self.tone(first.0, first.1)?;
        let second_tone = self.tone(second.0, second.1)?;
        let mut next = self.clone();
        next.copy_tone_to(first.0, first.1, &second_tone)?;
        next.copy_tone_to(second.0, second.1, &first_tone)?;
        *self = next;
        Ok(())
    }

    /// Selected folders and tones are independent objects. Deleting a folder
    /// also removes its children, while locked entries remain in place.
    pub fn delete_library_items(
        &mut self,
        items: impl IntoIterator<Item = (usize, Option<usize>)>,
    ) -> Result<usize, ToneError> {
        use std::collections::BTreeSet;
        let items: BTreeSet<_> = items.into_iter().collect();
        let mut next = self.clone();
        let mut locked = 0;
        for &(bank, slot) in items.iter().rev() {
            if self.banks.get(bank).is_none()
                || slot.is_some_and(|slot| self.entry_index(bank, slot).is_none())
            {
                return Err(ToneError::format("Selected item is outside the library."));
            }
            if !self.membership_editable(bank) {
                locked += 1;
                continue;
            }
            if let Some(slot) = slot {
                if !items.contains(&(bank, None)) {
                    next.delete_collection_tone(bank, slot)?;
                }
            } else {
                next.delete_folder(bank)?;
            }
        }
        *self = next;
        Ok(locked)
    }

    pub fn copy_bank_from(
        &mut self,
        destination: Option<usize>,
        source: &Self,
        bank: usize,
    ) -> Result<(), ToneError> {
        let source_bank = source
            .banks
            .get(bank)
            .ok_or_else(|| ToneError::format("Bank is outside the library."))?;
        let mut next = self.clone();
        if self.collection {
            let mut bytes = self.bytes.clone();
            let mut folder = source.bytes[bank_span(source_bank)].to_vec();
            folder[8..12].copy_from_slice(b"FLDR");
            bytes.extend(folder);
            next.apply_librarian_edit(bytes)?;
        } else {
            let target =
                destination.ok_or_else(|| ToneError::format("Select a destination bank."))?;
            if self.preset_count(target) != Some(source_bank.entry_ranges.len()) {
                return Err(ToneError::format(
                    "The fixed banks need the same number of entries.",
                ));
            }
            for slot in 0..source_bank.entry_ranges.len() {
                next.copy_tone_to(target, slot, &source.tone(bank, slot)?)?;
            }
        }
        *self = next;
        Ok(())
    }

    /// Copy a group onto consecutive rows or insert it at an editable edge.
    pub fn drop_external_tones(
        &mut self,
        bank: usize,
        start: usize,
        replace: bool,
        tones: &[PodTone],
    ) -> Result<(), ToneError> {
        let count = self
            .preset_count(bank)
            .ok_or_else(|| ToneError::format("Bank is outside the library."))?;
        if start > count || replace && start == count {
            return Err(ToneError::format("Tone position is outside the bank."));
        }
        let mut next = self.clone();
        for (position, tone) in (start..).zip(tones) {
            if replace && position < count {
                next.copy_tone_to(bank, position, tone)?;
            } else if self.membership_editable(bank) {
                next.insert_tone(bank, position, tone)?;
            } else if !replace {
                return Err(ToneError::format("Cannot insert into a fixed bank."));
            } else {
                break;
            }
        }
        *self = next;
        Ok(())
    }

    pub fn drop_external_banks(
        &mut self,
        start: usize,
        replace: bool,
        source: &Self,
        banks: &[usize],
    ) -> Result<(), ToneError> {
        let count = self.bank_count();
        if start > count || replace && start == count {
            return Err(ToneError::format("Bank position is outside the library."));
        }
        let mut next = self.clone();
        for (position, &bank) in (start..).zip(banks) {
            if !self.collection {
                if !replace {
                    return Err(ToneError::format("Cannot insert into a fixed bundle."));
                }
                if position == count {
                    break;
                }
                next.copy_bank_from(Some(position), source, bank)?;
                continue;
            }
            let source_bank = source
                .banks
                .get(bank)
                .ok_or_else(|| ToneError::format("Bank is outside the source library."))?;
            let mut folder = source.bytes[bank_span(source_bank)].to_vec();
            folder[8..12].copy_from_slice(b"FLDR");
            let span = if let Some(target) = next.banks.get(position) {
                next.folder(position)?;
                let span = bank_span(target);
                span.start..if replace { span.end } else { span.start }
            } else {
                next.bytes.len()..next.bytes.len()
            };
            let mut bytes = next.bytes.clone();
            bytes.splice(span, folder);
            next.apply_librarian_edit(bytes)?;
        }
        *self = next;
        Ok(())
    }

    pub fn save_html(&self, path: &Path) -> Result<(), ToneError> {
        save_library_html(path, |html| {
            for (bank, data) in self.banks.iter().enumerate() {
                writeln!(
                    html,
                    "<tr><th colspan=\"3\">{}</th></tr>",
                    escape_html(&data.name)
                )
                .unwrap();
                for slot in 0..data.entry_ranges.len() {
                    let tone = self.tone(bank, slot)?;
                    let location = match (self.collection, bank) {
                        (false, 0) => {
                            format!("{}{}", slot / 4 + 1, char::from(b'A' + (slot % 4) as u8))
                        }
                        (false, 1) => format!("Amp {slot}"),
                        (false, 2) => format!("FX{}", slot + 1),
                        _ => (slot + 1).to_string(),
                    };
                    write_html_tone(html, &location, &tone)?;
                }
            }
            Ok(())
        })
    }

    fn folder(&self, index: usize) -> Result<&PodBundleBank, ToneError> {
        if self.membership_editable(index) {
            Ok(&self.banks[index])
        } else {
            Err(ToneError::format("Select an unlocked collection folder."))
        }
    }

    fn apply_librarian_edit(&mut self, mut bytes: Vec<u8>) -> Result<(), ToneError> {
        let length = bytes.len() - 8;
        bytes[4..8].copy_from_slice(&(length as u32).to_be_bytes());
        let mut next = Self::parse(bytes)?;
        next.saved = std::mem::take(&mut self.saved);
        *self = next;
        Ok(())
    }
}

fn bank_span(bank: &PodBundleBank) -> Range<usize> {
    bank.chunk_start..bank.chunk_start + 8 + bank.data_length + (bank.data_length & 1)
}

fn folder_name(name: &str) -> Result<[u8; 64], ToneError> {
    let units: Vec<_> = name.encode_utf16().collect();
    if name.is_empty() || units.len() > 32 || name.contains('\0') {
        return Err(ToneError::format(
            "Enter a folder name of up to 32 UTF-16 units.",
        ));
    }
    let mut bytes = [0; 64];
    for (unit, target) in units.into_iter().zip(bytes.as_chunks_mut::<2>().0) {
        target.copy_from_slice(&unit.to_be_bytes());
    }
    Ok(bytes)
}

fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = tag.to_vec();
    chunk.extend((data.len() as u32).to_be_bytes());
    chunk.extend(data);
    if data.len() & 1 == 1 {
        chunk.push(0);
    }
    chunk
}

impl PodTone {
    pub fn save_html(&self, path: &Path) -> Result<(), ToneError> {
        save_library_html(path, |html| write_html_tone(html, "1", self))
    }
}

fn save_library_html(
    path: &Path,
    write_rows: impl FnOnce(&mut String) -> Result<(), ToneError>,
) -> Result<(), ToneError> {
    let mut html = String::from(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<title>PODxt Live library</title>\n<table>\n<tr><th>Location</th><th>Name</th><th>Notes</th></tr>\n",
    );
    write_rows(&mut html)?;
    html.push_str("</table>\n");
    document::save_new(path, html.as_bytes()).map_err(ToneError::format)
}

fn write_html_tone(html: &mut String, location: &str, tone: &PodTone) -> Result<(), ToneError> {
    let notes = tone.metadata(PodMetadata::Notes)?.unwrap_or_default();
    let notes = notes.replace("\r\n", "\n").replace('\r', "\n");
    writeln!(
        html,
        "<tr><td>{location}</td><td>{}</td><td>{}</td></tr>",
        escape_html(tone.name()),
        escape_html(&notes).replace('\n', "<br>"),
    )
    .unwrap();
    Ok(())
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Save selected patch objects individually, in selection order.
pub fn save_selected_podxt_tones(
    directory: &Path,
    tones: &[PodTone],
) -> Result<Vec<PathBuf>, ToneError> {
    document::save_named_copies(
        directory,
        "l6t",
        tones.iter().map(|tone| (tone.name(), tone.as_bytes())),
    )
    .map_err(ToneError::format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_name_rules_are_scoped_to_editable_folders() {
        let mut collection = new_empty_podxt_collection().unwrap();
        for invalid in ["", "x\0y", &"a".repeat(33)] {
            assert!(collection.add_folder(invalid).is_err());
        }
        collection.rename_folder(0, "A\u{a0}").unwrap();
        assert_eq!(collection.bank_name(0), Some("A\u{a0}"));
        collection
            .insert_tone(0, 0, &PodTone::new_podxt_tone("Test").unwrap())
            .unwrap();
        let mut fixed = collection.as_bytes().to_vec();
        fixed[8..12].copy_from_slice(b"L6BA");
        let folder = fixed.windows(4).position(|part| part == b"FLDR").unwrap();
        fixed[folder..folder + 4].copy_from_slice(b"BANK");
        let fixed = PodBundleLibrary::parse(fixed).unwrap();
        assert_eq!(fixed.bank_name(0), Some("A"));
    }

    #[test]
    fn grouped_folders_swap_or_insert_in_tree_order_and_copy_without_mutating_source() {
        let mut collection = pod_bundle_from_tones(
            false,
            &[("A", vec![]), ("B", vec![]), ("C", vec![]), ("D", vec![])],
        )
        .unwrap();
        let source = collection.clone();
        let original = source.as_bytes().to_vec();
        collection.swap_selected_folders(&[0, 1], 2).unwrap();
        let names = |library: &PodBundleLibrary| {
            (0..library.bank_count())
                .map(|bank| library.bank_name(bank).unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&collection), ["C", "D", "A", "B"]);
        collection.move_selected_folders(&[1, 3], 0).unwrap();
        assert_eq!(names(&collection), ["D", "B", "C", "A"]);
        collection
            .drop_external_banks(2, true, &source, &[0, 1])
            .unwrap();
        assert_eq!(names(&collection), ["D", "B", "A", "B"]);
        collection
            .drop_external_banks(4, false, &source, &[2, 3])
            .unwrap();
        assert_eq!(names(&collection), ["D", "B", "A", "B", "C", "D"]);
        assert_eq!(
            PodBundleLibrary::parse(collection.as_bytes().to_vec())
                .unwrap()
                .bank_count(),
            6
        );
        assert_eq!(source.as_bytes(), original);
    }

    #[test]
    fn grouped_tone_drop_supports_fixed_reorder_and_truncates_copy_at_the_boundary() {
        let tones =
            ["One", "Two", "Three", "Four"].map(|name| PodTone::new_podxt_tone(name).unwrap());
        let mut bundle = crate::pod_preset::new_podxt_bundle(true).unwrap();
        for (slot, tone) in (124..128).zip(&tones) {
            bundle.copy_tone_to(0, slot, tone).unwrap();
        }
        let names = |bundle: &PodBundleLibrary| {
            (124..128)
                .map(|slot| bundle.tone(0, slot).unwrap().name().to_owned())
                .collect::<Vec<_>>()
        };
        bundle
            .insert_selected_tones(&[(0, 124), (0, 126)], 0, 128)
            .unwrap();
        assert_eq!(names(&bundle), ["Two", "Four", "One", "Three"]);
        bundle
            .drop_external_tones(0, 127, true, &tones[..2])
            .unwrap();
        assert_eq!(names(&bundle), ["Two", "Four", "One", "One"]);
    }

    #[test]
    fn collection_browsing_preserves_native_forms_and_selected_source_bytes() {
        let mut library = new_empty_podxt_collection().unwrap();
        let original = library.as_bytes().to_vec();
        let mut first = PodTone::new_podxt_tone("Same tone").unwrap();
        first
            .set_metadata(PodMetadata::Notes, "Keep & <these> notes")
            .unwrap();
        let second = PodTone::new_podxt_tone("Same tone").unwrap();
        library.rename_folder(0, "Open & stage").unwrap();
        library.add_folder("Second").unwrap();
        library.insert_tone(0, 0, &first).unwrap();
        library.insert_tone(0, 1, &second).unwrap();
        library.move_tone_to_folder(0, 0, 1, 0).unwrap();
        library.move_folder(1, 0).unwrap();
        assert_eq!(library.bank_name(0), Some("Second"));
        assert_eq!(library.tone(0, 0).unwrap().as_bytes(), first.as_bytes());

        let temp = tempfile::tempdir().unwrap();
        let paths =
            save_selected_podxt_tones(temp.path(), &[first.clone(), second.clone()]).unwrap();
        assert_eq!(paths.len(), 2);
        assert_ne!(paths[0], paths[1]);
        assert_eq!(std::fs::read(&paths[0]).unwrap(), first.as_bytes());
        assert_eq!(std::fs::read(&paths[1]).unwrap(), second.as_bytes());
        let html = temp.path().join("set.html");
        library.save_html(&html).unwrap();
        let output = std::fs::read_to_string(html).unwrap();
        assert!(output.contains("<th>Location</th><th>Name</th><th>Notes</th>"));
        assert!(output.contains("Open &amp; stage"));
        assert!(output.contains("Keep &amp; &lt;these&gt; notes"));
        assert_eq!(output.matches("<tr><td>1</td>").count(), 2);

        let deleted = library
            .delete_library_items([(0, None), (0, Some(0)), (1, Some(0))])
            .unwrap();
        assert_eq!(deleted, 0);
        assert_eq!(library.entry_count(), 0);
        assert_eq!(library.bank_count(), 1);
        assert_eq!(
            PodBundleLibrary::parse(library.as_bytes().to_vec())
                .unwrap()
                .entry_count(),
            0
        );
        library.delete_folder(0).unwrap();
        assert_eq!(library.as_bytes(), original);
    }

    #[test]
    fn unlocking_changes_only_container_types_and_allows_copying_a_fixed_bank() {
        let fixed = new_podxt_bundle(true).unwrap();
        let source_bytes = fixed.as_bytes().to_vec();
        let first = fixed.tone(0, 0).unwrap();
        let mut unlocked = fixed.clone();
        assert!(
            unlocked
                .delete_library_items([(0, Some(0))])
                .is_ok_and(|locked| locked == 1)
        );
        assert!(unlocked.rename_library_tone(1, 0, "Disallowed").is_err());
        unlocked.unlock().unwrap();
        assert!(unlocked.is_collection());
        assert!(unlocked.is_dirty());
        for bank in 0..unlocked.bank_count() {
            assert!(unlocked.membership_editable(bank));
            assert_eq!(unlocked.bank_name(bank), fixed.bank_name(bank));
            for slot in 0..unlocked.preset_count(bank).unwrap() {
                assert_eq!(
                    unlocked.tone(bank, slot).unwrap().as_bytes(),
                    fixed.tone(bank, slot).unwrap().as_bytes()
                );
            }
        }
        let mut collection = new_empty_podxt_collection().unwrap();
        collection.copy_bank_from(None, &fixed, 0).unwrap();
        assert_eq!(collection.preset_count(1), Some(128));
        assert_eq!(collection.tone(1, 0).unwrap().as_bytes(), first.as_bytes());
        assert_eq!(source_bytes, fixed.as_bytes());
    }
}
