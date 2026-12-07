//! Workbench HD 2.15 `SetCurrentGuitar` and `ChangePreset` protocol slice
//! (H01 and H05, #505 wire notes). Exercised with fake links.

use std::time::Duration;

pub mod dialog_frames;

use crate::{
    gate::Operation,
    identity::{self, Identity},
    session::{Link, Path, Request, Session, Wait, WorkbenchHdCaps},
};

/// Dedicated link path. Native adapters do not open this path.
pub const PATH: Path = Path::new("workbench-hd");
pub const BANKS_PER_BUNDLE: usize = 12;
pub const PRESETS_PER_BANK: usize = 5;

const IDENTITY_WINDOW: Duration = Duration::from_millis(500);
const MODEL_WINDOW: Duration = Duration::from_secs(5);
const PROGRAM_SETTLE: Duration = Duration::from_millis(500);
const FAMILY: u16 = 7;
const MEMBER: u16 = 5;

/// Zero-based slot in the Workbench HD 12-by-5 library.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PresetSlot(u8);

impl PresetSlot {
    pub fn new(bank: usize, slot: usize) -> Result<Self, String> {
        if bank >= BANKS_PER_BUNDLE || slot >= PRESETS_PER_BANK {
            return Err("Workbench HD bank or slot is out of range.".into());
        }
        Ok(Self(((bank * PRESETS_PER_BANK + slot) & 0x7f) as u8))
    }
}

/// Static host request plan. Native reads remain unavailable until #540.
/// `WB2GuitarComm::RequestEditBuffer` selects the original firmware branch.
pub fn edit_buffer_requests(firmware: u32) -> Vec<Vec<u8>> {
    if firmware < 0x0200_006a {
        return vec![vec![0xf0, 0, 1, 0x0c, 7, 5, 0x44, 0x7f, 0xf7]];
    }
    let mut requests = Vec::with_capacity(4);
    for start in [0x000_u32, 0x333, 0x666, 0x999] {
        let end = start + 0x332;
        let mut frame = vec![0xf0, 0, 1, 0x0c, 7, 5, 0x21, 0x7f];
        for value in [start, end] {
            for shift in [0, 4, 8, 12, 16, 20] {
                frame.push(((value >> shift) & 0xf) as u8);
            }
        }
        frame.push(0xf7);
        requests.push(frame);
    }
    requests
}

#[derive(Clone, Copy, Debug)]
enum GuitarRequest {
    Identity,
    SessionOn,
    Model,
    Select { status: u8, slot: PresetSlot },
}

impl Request for GuitarRequest {
    fn bytes(self) -> Vec<u8> {
        match self {
            Self::Identity => identity::REQUEST.to_vec(),
            Self::SessionOn => vec![0xf0, 0, 1, 0x0c, 7, 5, 0x2a, 1, 0xf7],
            Self::Model => vec![0xf0, 0, 1, 0x0c, 7, 5, 0x18, 0, 0, 0xf7],
            Self::Select { status, slot } => vec![status, slot.0],
        }
    }

    fn path(self) -> Path {
        PATH
    }

    fn operation(self) -> Operation {
        match self {
            Self::Identity | Self::SessionOn | Self::Model => Operation::WorkbenchHdIdentity,
            Self::Select { .. } => Operation::WorkbenchHdPresetSwitch,
        }
    }
}

/// A guitar identified and queried over the same session used for selection.
pub struct Guitar<'session, 'policy, L: Link> {
    session: &'session mut Session<'policy, L>,
    caps: WorkbenchHdCaps,
    identity: Identity,
    model_byte: u8,
    selected: Option<PresetSlot>,
}

impl<'session, 'policy, L: Link> Guitar<'session, 'policy, L> {
    /// Exercise the exchange on an already supplied link. Discovery and
    /// firmware admission belong to the later native connection workflow.
    pub fn identify(session: &'session mut Session<'policy, L>) -> Result<Self, String> {
        let caps = session
            .link
            .route_caps()
            .workbench_hd
            .ok_or("This route has no Workbench HD host policy.")?;
        session.send(GuitarRequest::Identity)?;
        let Wait::Found(reply) = session.wait_for(IDENTITY_WINDOW, is_guitar_identity, false)?
        else {
            return Err("Workbench HD guitar identity was not found.".into());
        };
        let identity = Identity::parse(&reply).expect("the reply matched the identity parser");
        // Workbench HD ignores the 2A result and does not wait for its reply.
        let _ = session.send(GuitarRequest::SessionOn);
        session.send(GuitarRequest::Model)?;
        let Wait::Found(model) = session.wait_for(MODEL_WINDOW, is_model_reply, false)? else {
            return Err("Workbench HD model query timed out.".into());
        };
        Ok(Self {
            session,
            caps,
            identity,
            model_byte: model[6],
            selected: None,
        })
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn model_byte(&self) -> u8 {
        self.model_byte
    }

    pub fn selected(&self) -> Option<PresetSlot> {
        self.selected
    }

    /// Publish the selection after the program change and its settle time.
    pub fn select(&mut self, slot: PresetSlot) -> Result<(), String> {
        self.session.send(GuitarRequest::Select {
            status: self.caps.program_change_status(),
            slot,
        })?;
        self.session.link.pause(PROGRAM_SETTLE);
        self.selected = Some(slot);
        Ok(())
    }
}

fn is_guitar_identity(frame: &[u8]) -> bool {
    Identity::parse(frame).is_some_and(|identity| {
        identity.is_line6() && identity.family == FAMILY && identity.member == MEMBER
    })
}

fn is_model_reply(frame: &[u8]) -> bool {
    // The 2.23 response places the model byte at 6 without echoing 18.
    matches!(frame, [0xf0, 0, 1, 0x0c, 7, 5, _, 0xf7])
}

#[cfg(test)]
mod tests;
