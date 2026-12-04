//! Offline Vetta II preset protocol from the Line 6 Edit 3.06 evidence for
//! #495. Editor product IDs identify the decoded preset. The long dump
//! itself carries a family header and does not identify Combo versus Head.

use std::time::Duration;

pub mod globals;

const HEADER: [u8; 5] = [0xf0, 0x00, 0x01, 0x0c, 0x03];
const PAYLOAD_LEN: usize = 512;
const NAME_OFFSET: usize = 18;
const NAME_LEN: usize = 16;
const SLOTS_PER_BANK: u8 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Model {
    Combo = 0x0003_0008,
    Head = 0x0003_0009,
}

impl Model {
    /// Explicit editor registrations in GetEntryForDeviceID. These are
    /// editor IDs. MIDI discovery and firmware admission are separate.
    pub fn from_editor_id(id: u32) -> Option<Self> {
        match id {
            0x0003_0008 => Some(Self::Combo),
            0x0003_0009 => Some(Self::Head),
            _ => None,
        }
    }

    pub fn editor_id(self) -> u32 {
        self as u32
    }
}

/// A zero-based address in the User (0) or Factory (1) bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(u8);

impl Slot {
    pub fn new(bank: u8, index: u8) -> Option<Self> {
        if bank >= 2 || index >= SLOTS_PER_BANK {
            return None;
        }
        Some(Self(bank * SLOTS_PER_BANK + index))
    }

    pub fn address(self) -> u8 {
        self.0
    }
}

/// Read requests from L6VettaPatchManager.RequestDevicePatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Current,
    Stored(Slot),
}

impl Read {
    pub const REPLY_WAIT: Duration = Duration::from_secs(3);

    pub fn request(self) -> [u8; 8] {
        let [command, data] = match self {
            Self::Current => [0x0c, 0x01],
            Self::Stored(slot) => [0x00, slot.address()],
        };
        let [start, vendor1, vendor2, vendor3, family] = HEADER;
        [
            start, vendor1, vendor2, vendor3, family, command, data, 0xf7,
        ]
    }

    /// Match the requested dump form and decode the bytes high nibble
    /// first, as in L6VettaMIDITranscoder.DecodePatch.
    ///
    /// A reader can ignore frames that fail this check while waiting for a
    /// reply. Address matching prevents assigning a different slot's dump
    /// to the requested slot.
    pub fn decode_reply(self, model: Model, frame: &[u8]) -> Option<Dump> {
        let body = frame.strip_prefix(&HEADER)?.strip_suffix(&[0xf7])?;
        let nibbles = match self {
            Self::Current => body.strip_prefix(&[0x01])?,
            Self::Stored(slot) => body.strip_prefix(&[0x03, slot.address()])?,
        };
        if nibbles.len() != PAYLOAD_LEN * 2 {
            return None;
        }
        let mut bytes = [0; PAYLOAD_LEN];
        let (pairs, _) = nibbles.as_chunks::<2>();
        for (byte, &[high, low]) in bytes.iter_mut().zip(pairs) {
            if high > 0x0f || low > 0x0f {
                return None;
            }
            *byte = high << 4 | low;
        }
        Some(Dump { model, bytes })
    }
}

/// The decoded image preserves the expected editor product ID and all
/// packed bytes. Parameter interpretation is separate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dump {
    pub model: Model,
    pub bytes: [u8; PAYLOAD_LEN],
}

impl Dump {
    /// The original uses a 16-byte field starting at packed offset 18.
    pub fn name_bytes(&self) -> &[u8] {
        &self.bytes[NAME_OFFSET..NAME_OFFSET + NAME_LEN]
    }
}

#[cfg(test)]
mod tests;
