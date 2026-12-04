//! Offline read framing for the Line 6 Edit 3.06 POD2 family.
//!
//! The dump header is shared by all three products. Match the current product
//! ID before preparing a read, as in `L6POD2Device.CheckConnectionStatus`.

use std::time::Duration;

const HEADER: [u8; 5] = [0xf0, 0x00, 0x01, 0x0c, 0x01];
const TONE_BYTES: usize = 71;
pub const TONE_SLOTS: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Pod20,
    PodPro,
    FlextoneII,
}

const PRODUCTS: [(u32, Product); 3] = [
    (0x0000_0300, Product::Pod20),
    (0x0000_0400, Product::PodPro),
    (0x0000_0200, Product::FlextoneII),
];

impl Product {
    /// Java product ID from the current MIDI endpoint, as in
    /// `L6ProductConstants.IsPOD2`. This is independent of the SysEx header.
    pub fn from_id(id: u32) -> Option<Self> {
        PRODUCTS
            .iter()
            .find_map(|&(candidate, product)| (candidate == id).then_some(product))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(u8);

impl Slot {
    /// The original address is bank × 64 + slot. The only bank is bank 0
    /// and its 36 slots are zero based on the wire.
    pub fn new(bank: usize, slot: usize) -> Result<Self, String> {
        if bank != 0 || slot >= TONE_SLOTS {
            return Err(format!("invalid POD2 tone address {bank}:{slot}"));
        }
        Ok(Self(slot as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadTarget {
    Working,
    Stored(Slot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    product: Product,
    target: ReadTarget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadTone {
    pub source: Product,
    pub location: ReadTarget,
    /// Unpacked bytes before the original patch's parameter conversions.
    /// The last 16 bytes hold the wire name.
    pub packed: [u8; TONE_BYTES],
}

impl ReadRequest {
    /// `L6POD2PatchManager.RequestDevicePatch` waits once for a reply.
    pub const REPLY_TIMEOUT: Duration = Duration::from_secs(1);

    /// Prepare a read for the currently identified endpoint.
    pub fn new(selected: Product, current_id: u32, target: ReadTarget) -> Result<Self, String> {
        if Product::from_id(current_id) != Some(selected) {
            return Err(format!(
                "POD2 identity mismatch: selected {selected:?}, connected ID {current_id:#010x}"
            ));
        }
        Ok(Self {
            product: selected,
            target,
        })
    }

    pub fn bytes(self) -> Vec<u8> {
        let body: &[u8] = match self.target {
            ReadTarget::Working => &[0x00, 0x01, 0xf7],
            ReadTarget::Stored(Slot(slot)) => &[0x00, 0x00, slot, 0xf7],
        };
        [HEADER.as_slice(), body].concat()
    }

    /// Decode one complete SysEx frame for this request. The shared family
    /// dump carries the location but has no per-product identity field.
    pub fn decode_reply(self, frame: &[u8]) -> Result<ReadTone, String> {
        let prefix: &[u8] = match self.target {
            ReadTarget::Working => &[0x01, 0x01, 0x00],
            ReadTarget::Stored(Slot(slot)) => &[0x01, 0x00, slot, 0x00],
        };
        let nibbles = frame
            .strip_prefix(HEADER.as_slice())
            .and_then(|body| body.strip_prefix(prefix))
            .and_then(|body| body.strip_suffix(&[0xf7]))
            .filter(|nibbles| nibbles.len() == 2 * TONE_BYTES)
            .ok_or("invalid POD2 reply envelope, location, or length")?;

        let mut packed = [0; TONE_BYTES];
        // L6POD2MIDITranscoder.DecodePatch combines the high nibble first.
        for (byte, &[high, low]) in packed.iter_mut().zip(nibbles.as_chunks::<2>().0) {
            if high > 0x0f || low > 0x0f {
                return Err("invalid nibble in POD2 reply".into());
            }
            *byte = (high << 4) | low;
        }
        Ok(ReadTone {
            source: self.product,
            location: self.target,
            packed,
        })
    }
}

#[cfg(test)]
mod tests;
