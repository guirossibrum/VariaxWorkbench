//! Workbench HD 2.15 host policy from H02 and the checked-in #505 wire notes.
//! The original methods are `SetCurrentGuitar`, `SendMIDI`, `ChangePreset`,
//! and `MIDIEventCallback`.

use std::time::Duration;

/// SysEx submission and MIDI status behavior at the original host API boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkbenchHdCaps {
    pod_hd: bool,
    helix: bool,
}

impl WorkbenchHdCaps {
    pub(super) const USB_INTERFACE: Self = Self {
        pod_hd: false,
        helix: false,
    };
    pub(super) const POD_HD: Self = Self {
        pod_hd: true,
        helix: false,
    };
    pub(super) const HELIX: Self = Self {
        pod_hd: false,
        helix: true,
    };

    /// Apply the original case-sensitive port-name flags to an already
    /// identified Workbench HD host. Both flags may be set.
    pub fn from_original_port_name(name: &str) -> Self {
        Self {
            pod_hd: name.contains("POD HD"),
            helix: name.contains("Helix"),
        }
    }

    pub const fn program_change_status(self) -> u8 {
        if self.helix { 0xcf } else { 0xc0 }
    }

    /// The original scan applies the later firmware floor to POD HD routes.
    pub const fn accepts_firmware(self, version: u32) -> bool {
        version >= 0x0199_0070 && (!self.pod_hd || version >= 0x0200_006a)
    }

    pub const fn accepts_voice_status(self, status: u8) -> bool {
        if self.helix {
            matches!(status, 0xbf | 0xcf)
        } else {
            matches!(status & 0xf0, 0xb0 | 0xc0)
        }
    }

    /// Plan submissions for a complete SysEx buffer. Each duration is the
    /// pause after that slice succeeds, including after the final paced slice.
    /// The slices borrow the original bytes at the host API boundary.
    pub fn sysex_slices(self, bytes: &[u8]) -> impl Iterator<Item = (&[u8], Duration)> {
        const SLICE_BYTES: usize = 0x200;
        let (size, pause) = if (self.pod_hd || self.helix) && bytes.len() > SLICE_BYTES {
            (SLICE_BYTES, Duration::from_millis(5))
        } else {
            (bytes.len().max(1), Duration::ZERO)
        };
        bytes.chunks(size).map(move |slice| (slice, pause))
    }
}

#[cfg(test)]
mod tests;
