use super::*;
use std::borrow::Cow;

/// Rows use the visible tree order: a bank followed by its models.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LibraryRow {
    pub bank: usize,
    pub slot: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LibraryDrop {
    On(LibraryRow),
    Before(LibraryRow),
    After(LibraryRow),
}

impl LibraryDrop {
    fn row(self) -> LibraryRow {
        match self {
            Self::On(row) | Self::Before(row) | Self::After(row) => row,
        }
    }
}

impl BundleFile {
    pub fn unlocked_copy(&self) -> Result<Self, String> {
        if !self.fixed && !self.banks.iter().any(|bank| bank.fixed) {
            return Err("This library is already an unlocked collection.".into());
        }
        let mut bytes = self.bytes.clone();
        bytes[8..12].copy_from_slice(b"L6CO");
        for bank in &self.banks {
            bytes[bank.chunk_start + 8..bank.chunk_start + 12].copy_from_slice(b"FLDR");
        }
        Self::parse(bytes)
    }

    pub(in super::super) fn append_folder(&self, name: &str) -> Result<Self, String> {
        if self.fixed {
            return Err("Unlock the bundle before adding folders.".into());
        }
        const MAX_NAME: usize = 32;
        if name.trim().is_empty() || name.contains('\0') || name.encode_utf16().count() > MAX_NAME {
            return Err("Enter a folder name of up to 32 UTF-16 units.".into());
        }
        let mut bytes = self.bytes.clone();
        let mut payload = b"FLDR".to_vec();
        let mut info = vec![0; 4];
        info.extend_from_slice(&bank_name_field(name));
        write_chunk(&mut payload, b"BINF", &info)?;
        write_chunk(&mut bytes, b"LIST", &payload)?;
        Self::with_updated_length(bytes)
    }

    pub(in super::super) fn delete_item(
        &self,
        bank: usize,
        slot: Option<usize>,
    ) -> Result<Self, String> {
        let folder = self.folder(bank)?;
        let mut bytes = self.bytes.clone();
        if let Some(slot) = slot {
            let range = folder
                .ranges
                .get(slot)
                .ok_or("Model position is out of range.")?;
            let range = padded_model(range);
            let length = u32::try_from(folder.data_length - range.len())
                .map_err(|_| "Folder size overflow.")?;
            bytes.drain(range);
            bytes[folder.chunk_start + 4..folder.chunk_start + 8]
                .copy_from_slice(&length.to_be_bytes());
        } else {
            bytes.drain(folder_span(folder));
            if self.banks.len() == 1 {
                let empty = Self::with_updated_length(bytes)?;
                return empty.append_folder("New Folder");
            }
        }
        Self::with_updated_length(bytes)
    }

    pub(in super::super) fn move_item(
        &self,
        bank: usize,
        slot: Option<usize>,
        to: usize,
    ) -> Result<Self, String> {
        let folder = self.folder(bank)?;
        let (positions, from) = if let Some(slot) = slot {
            (
                folder.ranges.iter().map(padded_model).collect::<Vec<_>>(),
                slot,
            )
        } else {
            self.folder(to)?;
            (self.banks.iter().map(folder_span).collect(), bank)
        };
        if from >= positions.len() || to >= positions.len() {
            return Err("The destination is outside the collection.".into());
        }
        let mut order = positions.clone();
        let moving = order.remove(from);
        order.insert(to, moving);
        let mut bytes = Vec::with_capacity(self.bytes.len());
        let mut offset = 0;
        for (destination, source) in positions.into_iter().zip(order) {
            bytes.extend_from_slice(&self.bytes[offset..destination.start]);
            bytes.extend_from_slice(&self.bytes[source]);
            offset = destination.end;
        }
        bytes.extend_from_slice(&self.bytes[offset..]);
        Self::parse(bytes)
    }

    pub(in super::super) fn drop_rows(
        &self,
        source: Option<&Self>,
        rows: &[LibraryRow],
        target: LibraryDrop,
        copy: bool,
        current: LibraryRow,
    ) -> Result<(Self, LibraryRow), String> {
        let source_file = source.unwrap_or(self);
        let rows: std::collections::BTreeSet<_> = rows.iter().copied().collect();
        let mut models: Vec<_> = rows
            .iter()
            .copied()
            .filter(|row| {
                row.slot.is_some()
                    && !rows.contains(&LibraryRow {
                        bank: row.bank,
                        slot: None,
                    })
            })
            .collect();
        let internal_move = source.is_none() && !copy;
        let (next, current) = if models.is_empty() {
            models.extend(rows.into_iter().filter(|row| row.slot.is_none()));
            if models.is_empty() {
                return Err("Select models or banks to drag.".into());
            }
            self.drop_banks(source_file, &models, target, internal_move, current)?
        } else {
            self.drop_models(source_file, &models, target, internal_move, current)?
        };
        if self.fixed {
            self.validate_fixed_drop(&next)?;
        }
        Ok((next, current))
    }

    fn drop_banks(
        &self,
        source: &Self,
        rows: &[LibraryRow],
        target: LibraryDrop,
        internal_move: bool,
        current: LibraryRow,
    ) -> Result<(Self, LibraryRow), String> {
        let row = target.row();
        let bank = self
            .banks
            .get(row.bank)
            .ok_or("Destination bank is out of range.")?;
        let (overwrite, index) = match row.slot {
            None => (
                matches!(target, LibraryDrop::On(_)),
                row.bank + usize::from(matches!(target, LibraryDrop::After(_))),
            ),
            Some(0) if matches!(target, LibraryDrop::Before(_)) => (false, row.bank),
            Some(slot)
                if slot < bank.ranges.len()
                    && slot + 1 == bank.ranges.len()
                    && matches!(target, LibraryDrop::After(_)) =>
            {
                (false, row.bank + 1)
            }
            Some(_) => return Err("Drop banks on a bank or at a bank boundary.".into()),
        };
        let mut groups = [self
            .banks
            .iter()
            .enumerate()
            .map(|(index, bank)| RowChunk {
                origin: Some((0, index)),
                bytes: Cow::Borrowed(&self.bytes[folder_span(bank)]),
            })
            .collect()];
        let incoming = rows
            .iter()
            .map(|row| {
                let bank = source
                    .banks
                    .get(row.bank)
                    .ok_or("Dragged bank is out of range.")?;
                let raw = &source.bytes[folder_span(bank)];
                let mut bytes = Cow::Borrowed(raw);
                if !internal_move && bank.fixed != self.fixed {
                    bytes.to_mut()[8..12].copy_from_slice(if self.fixed {
                        b"BANK"
                    } else {
                        b"FLDR"
                    });
                }
                Ok(RowChunk {
                    origin: internal_move.then_some((0, row.bank)),
                    bytes,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        apply_drop(&mut groups, incoming, (overwrite, 0, index), &[self.fixed])?;
        let current = LibraryRow {
            bank: locate(&groups, (0, current.bank)).map_or(current.bank, |(_, bank)| bank),
            ..current
        };
        let [banks] = groups;
        let bytes = replace_chunks(&self.bytes, self.banks.iter().map(folder_span), banks);
        Ok((Self::with_updated_length(bytes)?, current))
    }

    fn drop_models(
        &self,
        source: &Self,
        rows: &[LibraryRow],
        target: LibraryDrop,
        internal_move: bool,
        current: LibraryRow,
    ) -> Result<(Self, LibraryRow), String> {
        let row = target.row();
        let bank = self
            .banks
            .get(row.bank)
            .ok_or("Destination bank is out of range.")?;
        let mut groups: Vec<Vec<_>> = self
            .banks
            .iter()
            .enumerate()
            .map(|(bank_index, bank)| {
                bank.ranges
                    .iter()
                    .enumerate()
                    .map(|(slot, range)| RowChunk {
                        origin: Some((bank_index, slot)),
                        bytes: Cow::Borrowed(&self.bytes[padded_model(range)]),
                    })
                    .collect()
            })
            .collect();
        let destination = match row.slot {
            Some(slot) if slot < bank.ranges.len() => {
                let index = slot + usize::from(matches!(target, LibraryDrop::After(_)));
                (matches!(target, LibraryDrop::On(_)), row.bank, index)
            }
            Some(_) => return Err("Destination model is out of range.".into()),
            None if matches!(target, LibraryDrop::Before(_)) && row.bank > 0 => {
                let previous = row.bank - 1;
                (false, previous, groups[previous].len())
            }
            None if matches!(target, LibraryDrop::Before(_)) => {
                return Err("Drop models into a bank or folder.".into());
            }
            None if matches!(target, LibraryDrop::After(_)) => (false, row.bank, 0),
            None => (false, row.bank, bank.ranges.len()),
        };
        let incoming = rows
            .iter()
            .map(|row| {
                let slot = row.slot.expect("model row");
                let range = source
                    .banks
                    .get(row.bank)
                    .and_then(|bank| bank.ranges.get(slot))
                    .ok_or("Dragged model is out of range.")?;
                Ok(RowChunk {
                    origin: internal_move.then_some((row.bank, slot)),
                    bytes: Cow::Borrowed(&source.bytes[padded_model(range)]),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let fixed: Vec<_> = self
            .banks
            .iter()
            .map(|bank| self.fixed || bank.fixed)
            .collect();
        apply_drop(&mut groups, incoming, destination, &fixed)?;
        let current = current
            .slot
            .and_then(|slot| locate(&groups, (current.bank, slot)))
            .map_or(current, |(bank, slot)| LibraryRow {
                bank,
                slot: Some(slot),
            });
        let mut bytes = self.bytes.clone();
        for (bank, models) in self.banks.iter().zip(groups).rev() {
            if models.len() == bank.ranges.len()
                && models
                    .iter()
                    .zip(&bank.ranges)
                    .all(|(model, range)| model.bytes.as_ref() == &self.bytes[padded_model(range)])
            {
                continue;
            }
            let start = bank.chunk_start + 8;
            let chunks = bank.ranges.iter().map(|range| {
                let range = padded_model(range);
                range.start - start..range.end - start
            });
            let payload =
                replace_chunks(&self.bytes[start..start + bank.data_length], chunks, models);
            let mut chunk = Vec::new();
            write_chunk(&mut chunk, b"LIST", &payload)?;
            bytes.splice(folder_span(bank), chunk);
        }
        Ok((Self::with_updated_length(bytes)?, current))
    }

    fn validate_fixed_drop(&self, next: &Self) -> Result<(), String> {
        if self.banks.len() != next.banks.len() {
            return Err("The drop would resize a fixed bundle.".into());
        }
        for (old, new) in self.banks.iter().zip(&next.banks) {
            if old.presets.len() != new.presets.len()
                || old.presets.iter().zip(&new.presets).any(|(old, new)| {
                    old.as_bytes().get(8..12) != new.as_bytes().get(8..12)
                        || !(old.device_id() == new.device_id()
                            || old.is_legacy_electric() && new.is_legacy_electric())
                })
            {
                return Err("The drop is incompatible with the fixed Variax bank.".into());
            }
        }
        Ok(())
    }

    fn folder(&self, index: usize) -> Result<&Bank, String> {
        self.banks
            .get(index)
            .filter(|bank| !self.fixed && !bank.fixed)
            .ok_or_else(|| "Choose an unlocked collection folder.".to_owned())
    }

    fn with_updated_length(mut bytes: Vec<u8>) -> Result<Self, String> {
        let length = u32::try_from(bytes.len() - 8).map_err(|_| "Collection size overflow.")?;
        bytes[4..8].copy_from_slice(&length.to_be_bytes());
        Self::parse(bytes)
    }
}

fn folder_span(bank: &Bank) -> Range<usize> {
    bank.chunk_start..bank.chunk_start + 8 + bank.data_length + (bank.data_length & 1)
}

fn padded_model(range: &Range<usize>) -> Range<usize> {
    range.start..range.end + (range.len() & 1)
}

struct RowChunk<'a> {
    origin: Option<(usize, usize)>,
    bytes: Cow<'a, [u8]>,
}

fn locate(groups: &[Vec<RowChunk<'_>>], origin: (usize, usize)) -> Option<(usize, usize)> {
    groups.iter().enumerate().find_map(|(group, items)| {
        items
            .iter()
            .position(|item| item.origin == Some(origin))
            .map(|index| (group, index))
    })
}

/// Rewrite only model/bank chunks. Keep all other native chunks verbatim.
fn replace_chunks(
    bytes: &[u8],
    spans: impl Iterator<Item = Range<usize>>,
    replacements: Vec<RowChunk<'_>>,
) -> Vec<u8> {
    let spans: Vec<_> = spans.collect();
    let target = spans.last().map_or(bytes.len(), |span| span.end);
    let mut result = Vec::new();
    let mut offset = 0;
    let mut replacements = replacements.into_iter();
    for span in spans {
        result.extend_from_slice(&bytes[offset..span.start]);
        if let Some(chunk) = replacements.next() {
            result.extend_from_slice(&chunk.bytes);
        }
        offset = span.end;
    }
    result.extend_from_slice(&bytes[offset..target]);
    for chunk in replacements {
        result.extend_from_slice(&chunk.bytes);
    }
    result.extend_from_slice(&bytes[target..]);
    result
}

fn apply_drop<'a>(
    groups: &mut [Vec<RowChunk<'a>>],
    mut incoming: Vec<RowChunk<'a>>,
    (overwrite, group, index): (bool, usize, usize),
    fixed: &[bool],
) -> Result<(), String> {
    if overwrite && incoming[0].origin.is_some() {
        for (offset, item) in incoming.iter().enumerate() {
            let to = index + offset;
            let origin = item.origin.expect("internal row");
            if origin == (group, index) || to >= groups[group].len() {
                continue;
            }
            let (from_group, from_index) = locate(groups, origin).expect("dragged row");
            if from_group == group {
                groups[group].swap(from_index, to);
            } else {
                let low = from_group.min(group);
                let high = from_group.max(group);
                let (before, after) = groups.split_at_mut(high);
                let (left, right) = if from_group == low {
                    (from_index, to)
                } else {
                    (to, from_index)
                };
                std::mem::swap(&mut before[low][left], &mut after[0][right]);
            }
        }
    } else if overwrite {
        let destination = &mut groups[group];
        let end = (index + incoming.len()).min(destination.len());
        if fixed[group] {
            incoming.truncate(end - index);
        }
        destination.splice(index..end, incoming);
    } else {
        if fixed[group]
            && incoming
                .iter()
                .any(|item| item.origin.is_none_or(|origin| origin.0 != group))
        {
            return Err("The drop would resize a fixed bank or bundle.".into());
        }
        let mut insertion = index;
        for item in incoming.iter_mut().rev() {
            if let Some((from_group, from_index)) = item.origin.take() {
                if from_group != group && fixed[from_group] {
                    continue;
                }
                item.origin = Some((from_group, from_index));
                groups[from_group].remove(from_index);
                insertion -= usize::from(from_group == group && from_index < index);
            }
        }
        groups[group].splice(insertion..insertion, incoming);
    }
    Ok(())
}
