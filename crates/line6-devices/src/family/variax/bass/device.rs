//! Read-only device requests shared by direct and relayed Variax links.

use super::{BassBlock, BassSlot, HEADER, block_words, read_request};
use crate::{
    family::variax::{IDENTITY_FAMILY, identify_if_present_cancellable},
    gate::Operation,
    session::{Link, Path, Request, Session, Wait},
};
use std::time::Duration;

const REPLY_WINDOW: Duration = Duration::from_secs(10);
const INTERRUPTED: &str = "Switch the bass off and on before trying again.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Current,
    Slot(BassSlot),
    AllSlots,
}

#[derive(Clone, Copy, Debug)]
struct Fetch(BassSlot);

impl Request for Fetch {
    fn bytes(self) -> Vec<u8> {
        read_request(self.0).into()
    }

    fn path(self) -> Path {
        Path::VariaxViaPodxt
    }

    fn operation(self) -> Operation {
        Operation::VariaxSlotRead
    }
}

/// Recheck identity on the held link, then request only the selected blocks.
/// The caller owns route admission, the lease and checked link release.
pub fn read_blocks<L: Link>(
    session: &mut Session<L>,
    read: Read,
    stopping: impl Fn() -> bool,
) -> Result<Vec<BassBlock>, String> {
    if matches!(read, Read::Slot(slot) if slot.program().is_none()) {
        return Err("Choose a stored Variax Bass slot from 40 through 6F.".into());
    }
    if !session.allows(Operation::VariaxIdentity) || !session.allows(Operation::VariaxSlotRead) {
        return Err("Variax Bass requires identity and read permission.".into());
    }
    let identified = identify_if_present_cancellable(session, None, &stopping)?
        .ok_or("No Variax Bass identity reply.")?;
    let identity = identified.identity;
    if !identity.is_line6()
        || identity.family != IDENTITY_FAMILY
        || block_words(identity.member).is_none()
    {
        return Err("Expected a Variax Bass 700 or 705. No model read was sent.".into());
    }

    let mut fetch = |slot| {
        check_cancel(&stopping)?;
        fetch_block(session, identity.member, slot, &stopping)
    };
    match read {
        Read::Current => fetch(BassSlot::CURRENT).map(|block| vec![block]),
        Read::Slot(slot) => fetch(slot).map(|block| vec![block]),
        Read::AllSlots => BassSlot::all_stored().map(fetch).collect(),
    }
}

fn check_cancel(stopping: &impl Fn() -> bool) -> Result<(), String> {
    if stopping() {
        return Err("Variax Bass read cancelled.".into());
    }
    Ok(())
}

fn fetch_block<L: Link>(
    session: &mut Session<L>,
    member: u16,
    slot: BassSlot,
    stopping: &impl Fn() -> bool,
) -> Result<BassBlock, String> {
    let interrupted = |error| format!("{slot}: {error} {INTERRUPTED}");
    session.send(Fetch(slot)).map_err(interrupted)?;
    let reply = session
        .wait_for_checked(
            REPLY_WINDOW,
            |reply| reply.starts_with(&HEADER) && reply.get(6) == Some(&0x45),
            false,
            || check_cancel(stopping),
        )
        .map_err(interrupted)?;
    match reply {
        Wait::Found(reply) => BassBlock::decode(member, slot, &reply).map_err(interrupted),
        Wait::Timeout | Wait::OrphanQuiet if session.has_partial_sysex() => {
            Err(interrupted("Incomplete Variax Bass read reply.".into()))
        }
        Wait::Timeout | Wait::OrphanQuiet => Err(interrupted("No Variax Bass read reply.".into())),
    }
}

#[cfg(test)]
mod tests;
