//! Single-slot G7 store, matched to Line 6 Edit 3.06's host transcript.
//! The caller must hold the rig lock and pass its own owner-approval gate.

use super::diagnostic::{Observation as Fact, Verification};
use super::*;
use crate::midi::Event;
use crate::session::POLL;
use std::sync::atomic::{AtomicU8, Ordering};

const STORE_WAIT: Duration = Duration::from_secs(7);
const PENDING: u8 = 0;
const CANCELLED: u8 = 1;
const STARTED: u8 = 2;

/// Cancellation and dispatch share one atomic state. Once dispatch starts,
/// dropping the caller or asking to cancel cannot skip block end or readback.
#[derive(Default)]
pub struct StoreControl(AtomicU8);

impl StoreControl {
    pub fn cancel(&self) -> bool {
        self.0
            .compare_exchange(PENDING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire) == CANCELLED
    }

    pub fn started(&self) -> bool {
        self.0.load(Ordering::Acquire) == STARTED
    }

    fn check(&self) -> Result<(), String> {
        if self.0.load(Ordering::Acquire) == PENDING {
            Ok(())
        } else {
            Err("The PODxt store was cancelled or already dispatched.".into())
        }
    }

    fn dispatch(&self) -> Result<(), String> {
        self.0
            .compare_exchange(PENDING, STARTED, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| "The PODxt store was cancelled or already dispatched.".into())
    }
}

#[derive(Clone, Copy, Debug)]
enum StoreFrame<'a> {
    Tone(Location, &'a TonePayload),
    Commit,
}

impl Request for StoreFrame<'_> {
    fn bytes(self) -> Vec<u8> {
        match self {
            Self::Tone(slot, tone) => tone.frame(0x71, Some(slot.address())),
            Self::Commit => vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7],
        }
    }

    fn path(self) -> Path {
        Path::PodxtMidi
    }

    fn operation(self) -> Operation {
        Operation::PodxtStoreRestore
    }
}

#[derive(Debug)]
pub enum StoreResult {
    Verified { slot: Location, tone: EditBuffer },
    SlotStateUnknown { slot: Location, reason: String },
}

/// Consume one confirmation. Err means dispatch never began. Any link error
/// at or after the 03 71 write is indeterminate, even if no bytes got through.
pub fn store_tone<L: Link>(
    session: &mut Session<L>,
    confirmation: ConfirmedStore,
    control: &StoreControl,
) -> Result<StoreResult, String> {
    store_tone_cancellable(session, confirmation, control, || false)
}

/// Check external cancellation before dispatch. Once dispatch starts, finish
/// the receipt and readback sequence, regardless of later cancellation.
pub fn store_tone_cancellable<L: Link>(
    session: &mut Session<L>,
    confirmation: ConfirmedStore,
    control: &StoreControl,
    stopping: impl Fn() -> bool,
) -> Result<StoreResult, String> {
    run_store(session, confirmation, control, stopping, |_| {})
}

/// Report the start and limit of the receipt wait, after sending the commit.
pub fn store_tone_observing_wait<L: Link>(
    session: &mut Session<L>,
    confirmation: ConfirmedStore,
    control: &StoreControl,
    waiting: impl FnOnce(Duration),
) -> Result<StoreResult, String> {
    run_store(session, confirmation, control, || false, waiting)
}

fn run_store<L: Link>(
    session: &mut Session<L>,
    confirmation: ConfirmedStore,
    control: &StoreControl,
    stopping: impl Fn() -> bool,
    waiting: impl FnOnce(Duration),
) -> Result<StoreResult, String> {
    let check = || {
        if stopping() {
            control.cancel();
        }
        control.check()
    };
    let slot = confirmation.0.backup.slot();
    if !session.allows(Operation::PodxtStoreRestore) {
        return Err("PODxt Live store is closed. No store was sent.".into());
    }
    check()?;
    identify_podxt_live(session)?;
    check()?;
    let preflight = confirmation.0.backup.verify_slot(session);
    observe_verification(session, Verification::StorePreflight, &preflight);
    preflight?;
    let candidate = confirmation.0.candidate;
    check()?;
    control.dispatch()?;

    let outcome = (|| {
        session.send(StoreFrame::Tone(slot, &candidate))?;
        session.send(StoreFrame::Commit)?;
        waiting(STORE_WAIT);
        wait_for_store(session)?;
        let readback = read_stored(session, slot).and_then(|tone| {
            if TonePayload::from_dump(&tone)? != candidate {
                return Err("The stored slot did not read back byte for byte.".into());
            }
            Ok(tone)
        });
        observe_verification(session, Verification::StoreReadback, &readback);
        readback
    })();
    Ok(match outcome {
        Ok(tone) => StoreResult::Verified { slot, tone },
        Err(reason) => StoreResult::SlotStateUnknown { slot, reason },
    })
}

fn observe_verification<L: Link, T>(
    session: &mut Session<L>,
    check: Verification,
    result: &Result<T, String>,
) {
    session.observe_podxt(
        Fact::Verify { check },
        if result.is_ok() {
            Outcome::Succeeded
        } else {
            Outcome::Rejected
        },
    );
}

fn wait_for_store<L: Link>(session: &mut Session<L>) -> Result<(), String> {
    use crate::session::{Outcome, ReplyKind, Stage};
    const OK: [u8; 7] = [0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7];
    const FAILURE: [u8; 7] = [0xf0, 0, 1, 0x0c, 3, 0x51, 0xf7];
    let started = session.link.elapsed();
    session.observe_stage(Stage::WaitForReply, Outcome::Started);
    let deadline = started + STORE_WAIT;
    while let Some(left) = deadline
        .checked_sub(session.link.elapsed())
        .filter(|left| !left.is_zero())
    {
        let packet = session.poll(left.min(POLL))?;
        if session.link.elapsed() > deadline {
            break;
        }
        let mut receipt = None;
        for event in packet.into_iter().flatten() {
            if let Event::Sysex(frame) = event {
                let next = match frame.as_slice() {
                    bytes if bytes == OK => Some(Ok(())),
                    bytes if bytes == FAILURE => {
                        Some(Err("PODxt reported flash write failure (03 51).".into()))
                    }
                    _ => None,
                };
                if next.is_some() && receipt.is_some() {
                    session.observe_reply(
                        Outcome::Rejected,
                        Some(ReplyKind::PodxtStoreAck),
                        Some(session.link.elapsed().saturating_sub(started)),
                    );
                    return Err("Ambiguous PODxt store replies.".into());
                }
                receipt = receipt.or(next);
            }
        }
        if let Some(result) = receipt {
            session.observe_reply(
                if result.is_ok() {
                    Outcome::Reply
                } else {
                    Outcome::Rejected
                },
                Some(ReplyKind::PodxtStoreAck),
                Some(session.link.elapsed().saturating_sub(started)),
            );
            return result;
        }
    }
    session.observe_reply(
        Outcome::Timeout,
        None,
        Some(session.link.elapsed().saturating_sub(started)),
    );
    Err("No PODxt store reply (03 50/03 51) within 7 seconds.".into())
}

#[cfg(test)]
mod tests;
