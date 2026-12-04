//! Static Line 6 Edit 3.06 Sharc profiles from research/line6-edit-models.json.
//! Source capabilities and USB declarations describe the original products.

use super::{BankKind, IDENTITY_FAMILY, is_edit_buffer};
use crate::identity::Identity;

/// Explicit registrations in `L6EditorAppDeviceMap.GetEntryForDeviceID`.
/// `L6SharcToneMIDITranscoder.DecodePatch` uses this Java ID as the PINF target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SharcProduct {
    Podxt = 0x0003_0002,
    PodxtPro = 0x0003_0005,
    PodxtLive = 0x0003_000a,
}

impl SharcProduct {
    pub const fn file_id(self) -> u32 {
        self as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharcLayout {
    Desktop,
    Pro,
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharcBanks {
    pub tones: u16,
    pub amp_setups: u16,
    pub fx_setups: Option<u16>,
}

impl SharcBanks {
    pub const fn size(self, bank: BankKind) -> Option<u16> {
        match bank {
            BankKind::Tones => Some(self.tones),
            BankKind::AmpSetups => Some(self.amp_setups),
            BankKind::FxSetups => self.fx_setups,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharcReadCompletion {
    BlockEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharcCapabilities {
    pub get_patch: bool,
    pub send_patch: bool,
    pub tuner: bool,
    pub query_packs: bool,
}

/// Static driver declaration. Endpoint pairing requires separate evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharcUsbId {
    pub vid: u16,
    pub pid: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharcProfile {
    pub product: SharcProduct,
    pub name: &'static str,
    pub layout: SharcLayout,
    /// The 16-bit member field of a Line 6 universal identity reply.
    pub identity_member: u16,
    /// The one-byte member of a tone dump (`EncodePatch`: Java ID & 0x7f).
    pub tone_member: u8,
    pub static_usb_id: Option<SharcUsbId>,
    /// The integer compared in `L6SharcToneDevice.CheckConnectionStatus`,
    /// using the Java version representation from `L6Version.ParseVersionString`.
    pub java_firmware_minimum: u32,
    /// Exact Workbench identity reply bytes established by owner evidence.
    pub(crate) verified_identity_version: Option<[u8; 4]>,
    pub banks: SharcBanks,
    pub program_change_offset: u8,
    pub read_completion: SharcReadCompletion,
    pub capabilities: SharcCapabilities,
}

impl SharcProfile {
    pub fn for_file_id(id: u32) -> Option<&'static Self> {
        SHARC_PROFILES
            .iter()
            .find(|row| row.product.file_id() == id)
    }

    /// Match the expected product fields independently of firmware admission.
    pub fn matches_identity(&self, identity: &Identity) -> bool {
        identity.is_line6()
            && identity.family == IDENTITY_FAMILY
            && identity.member == self.identity_member
    }

    /// Compare raw reply bytes against the version verified for this model.
    pub fn matches_verified_identity(&self, identity: &Identity) -> bool {
        self.matches_identity(identity) && self.verified_identity_version == Some(identity.version)
    }

    /// Match the complete Sharc dump and the selected product's member.
    pub fn matches_tone_dump(&self, frame: &[u8]) -> bool {
        is_edit_buffer(frame) && frame[6] == self.tone_member && frame.last() == Some(&0xf7)
    }
}

const fn usb(pid: u16) -> Option<SharcUsbId> {
    Some(SharcUsbId { vid: 0x0e41, pid })
}

// L6SharcToneDevice.GetDeviceCapabilities returns 7 (read, write, tuner).
// L6PODxtDevice.UpdateInstalledPacks adds the guitar XT pack query.
// The Guitar XT constructor sets the banks and Java version floor.
const PODXT: SharcProfile = SharcProfile {
    product: SharcProduct::Podxt,
    name: "PODxt",
    layout: SharcLayout::Desktop,
    identity_member: 0x0002,
    tone_member: 0x02,
    static_usb_id: usb(0x5044),
    java_firmware_minimum: 0x0300_0000,
    verified_identity_version: None,
    banks: SharcBanks {
        tones: 128,
        amp_setups: 107,
        fx_setups: Some(64),
    },
    program_change_offset: 0,
    read_completion: SharcReadCompletion::BlockEnd,
    capabilities: SharcCapabilities {
        get_patch: true,
        send_patch: true,
        tuner: true,
        query_packs: true,
    },
};

pub const PODXT_LIVE_PROFILE: SharcProfile = SharcProfile {
    product: SharcProduct::PodxtLive,
    name: "PODxt Live",
    layout: SharcLayout::Live,
    identity_member: 0x000a,
    tone_member: 0x0a,
    static_usb_id: usb(0x4650),
    verified_identity_version: Some(super::PODXT_LIVE_VERSION),
    ..PODXT
};

pub const SHARC_PROFILES: [SharcProfile; 3] = [
    PODXT,
    SharcProfile {
        product: SharcProduct::PodxtPro,
        name: "PODxt Pro",
        layout: SharcLayout::Pro,
        identity_member: 0x0005,
        tone_member: 0x05,
        static_usb_id: usb(0x5050),
        ..PODXT
    },
    PODXT_LIVE_PROFILE,
];

#[cfg(test)]
mod tests;
