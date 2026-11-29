use super::*;

impl BundleFile {
    pub fn unlocked_copy(&self) -> Result<Self, String> {
        if !self.fixed {
            return Err("This library is already a collection.".into());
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
