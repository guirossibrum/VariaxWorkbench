//! Workbench HD 2.15 `SetCurrentGuitar` and `ChangePreset` protocol slice
//! (H01 and H05, #505 wire notes). Exercised with fake links.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

pub mod dialog_frames;
pub mod upload;
pub mod upload_worker;
pub mod worker;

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
    read_requests(firmware, 0x7f)
}

/// Static host request plan for one addressed library slot.
pub fn preset_requests(firmware: u32, slot: PresetSlot) -> Vec<Vec<u8>> {
    read_requests(firmware, slot.0)
}

fn read_requests(firmware: u32, program: u8) -> Vec<Vec<u8>> {
    if firmware < 0x0200_006a {
        return vec![vec![0xf0, 0, 1, 0x0c, 7, 5, 0x44, program, 0xf7]];
    }
    let mut requests = Vec::with_capacity(4);
    for start in [0x000_u32, 0x333, 0x666, 0x999] {
        let end = start + 0x332;
        let mut frame = vec![0xf0, 0, 1, 0x0c, 7, 5, 0x21, program];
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
    Select {
        status: u8,
        slot: PresetSlot,
    },
    Read {
        slot: PresetSlot,
        firmware: u32,
        chunk: usize,
    },
}

impl Request for GuitarRequest {
    fn bytes(self) -> Vec<u8> {
        match self {
            Self::Identity => identity::REQUEST.to_vec(),
            Self::SessionOn => vec![0xf0, 0, 1, 0x0c, 7, 5, 0x2a, 1, 0xf7],
            Self::Model => vec![0xf0, 0, 1, 0x0c, 7, 5, 0x18, 0, 0, 0xf7],
            Self::Select { status, slot } => vec![status, slot.0],
            Self::Read {
                slot,
                firmware,
                chunk,
            } => preset_requests(firmware, slot)[chunk].clone(),
        }
    }

    fn path(self) -> Path {
        PATH
    }

    fn operation(self) -> Operation {
        match self {
            Self::Identity | Self::SessionOn | Self::Model => Operation::WorkbenchHdIdentity,
            Self::Select { .. } => Operation::WorkbenchHdPresetSwitch,
            Self::Read { .. } => Operation::WorkbenchHdLibraryRead,
        }
    }
}

/// Run the HD library exchange on the identified guitar's session. The
/// caller owns the link and supplies its checked release operation.
pub fn download_all<L: Link>(
    guitar: &mut Guitar<'_, '_, L>,
    firmware: u32,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
    release: impl FnOnce(&mut L) -> Result<(), String>,
) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let session = &mut *guitar.session;
    let work = (|| {
        if !guitar.caps.accepts_firmware(firmware) {
            return Err("Firmware does not meet this route's floor.".to_owned());
        }
        let mut presets = Vec::with_capacity(BANKS_PER_BUNDLE * PRESETS_PER_BANK);
        for bank in 0..BANKS_PER_BUNDLE {
            for slot in 0..PRESETS_PER_BANK {
                let slot = PresetSlot::new(bank, slot)?;
                let requests = preset_requests(firmware, slot);
                let mut replies = Vec::with_capacity(requests.len());
                for (chunk, request) in requests.iter().enumerate() {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Download cancelled; guitar state is unverified.".into());
                    }
                    session.send(GuitarRequest::Read {
                        slot,
                        firmware,
                        chunk,
                    })?;
                    let reply = session.wait_for_checked(
                        Duration::from_secs(5),
                        |frame| synthetic_reply_matches(frame, request),
                        false,
                        || {
                            if cancel.load(Ordering::Relaxed) {
                                Err("Download cancelled; guitar state is unverified.".into())
                            } else {
                                Ok(())
                            }
                        },
                    )?;
                    match reply {
                        Wait::Found(frame) => replies.push(frame),
                        _ => {
                            return Err(
                                "HD preset read timed out; guitar state is unverified.".into()
                            );
                        }
                    }
                }
                presets.push(replies);
                progress(presets.len());
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled.".to_owned());
        }
        Ok(presets)
    })();
    let released = release(&mut session.link);
    guitar.verified = false;
    match released {
        Ok(()) => work.map_err(|error| format!("{error} Guitar state is unverified.")),
        Err(error) => Err(format!(
            "Checked release failed; guitar state is unverified: {error}"
        )),
    }
}

// These synthetic layouts exercise the host-side fixture only. Native reply
// capacity and the meaning of the source buffer remain unresolved in #540.
fn synthetic_reply_matches(frame: &[u8], request: &[u8]) -> bool {
    let (length, prefix) = match request[6] {
        0x21 => (963, &request[..20]),
        0x44 => (0x19a1, &request[..8]),
        _ => return false,
    };
    frame.len() == length && frame.starts_with(prefix) && frame.last() == Some(&0xf7)
}

/// A guitar identified and queried over the same session used for selection.
pub struct Guitar<'session, 'policy, L: Link> {
    session: &'session mut Session<'policy, L>,
    caps: WorkbenchHdCaps,
    identity: Identity,
    model_byte: u8,
    selected: Option<PresetSlot>,
    verified: bool,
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
            verified: true,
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

    pub fn is_verified(&self) -> bool {
        self.verified
    }

    /// Publish the selection after the program change and its settle time.
    pub fn select(&mut self, slot: PresetSlot) -> Result<(), String> {
        if !self.verified {
            return Err("Workbench HD guitar needs identity verification.".into());
        }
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
