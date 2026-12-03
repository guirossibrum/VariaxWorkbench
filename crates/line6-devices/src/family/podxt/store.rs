//! G7 store, matched to Line 6 Edit 3.06's host transcript.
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
    Tone(u8, Location, &'a TonePayload),
    Commit,
}

impl Request for StoreFrame<'_> {
    fn bytes(self) -> Vec<u8> {
        match self {
            Self::Tone(member, slot, tone) => tone.frame(member, 0x71, Some(slot.address())),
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

/// The editor uses the acknowledged outgoing payload as its local slot image.
#[derive(Debug)]
pub enum EditorStoreResult {
    Acknowledged { slot: Location, tone: EditBuffer },
    SlotStateUnknown { slot: Location, reason: String },
}

/// Line 6 Edit's single-slot SendPatch / EndSendPatchBlock sequence.
pub fn store_editor_tone<L: Link>(
    session: &mut Session<L>,
    confirmation: ConfirmedStore,
    control: &StoreControl,
) -> Result<EditorStoreResult, String> {
    let slot = confirmation.0.slot;
    Ok(
        match store_editor_block(session, [confirmation.0], control, || false)? {
            EditorBlockResult::Acknowledged(mut entries) => EditorStoreResult::Acknowledged {
                slot,
                tone: entries.pop().expect("one submitted slot").tone,
            },
            EditorBlockResult::Unknown { reason, .. } => {
                EditorStoreResult::SlotStateUnknown { slot, reason }
            }
        },
    )
}

pub enum EditorBlockResult {
    Acknowledged(Vec<StoredTone>),
    Unknown {
        slots: Vec<Location>,
        reason: String,
    },
}

/// Line 6 Edit 3.06 L6PatchManager.Synchronize_Write and
/// L6SharcTonePatchManager.EndSendPatchBlock. The caller confirms the whole
/// prepared block and enforces the editor store approval before opening a link.
pub fn store_editor_block<L: Link>(
    session: &mut Session<L>,
    prepared: impl IntoIterator<Item = PreparedStore>,
    control: &StoreControl,
    stopping: impl Fn() -> bool,
) -> Result<EditorBlockResult, String> {
    let mut prepared: Vec<_> = prepared.into_iter().collect();
    if prepared.is_empty() {
        return Ok(EditorBlockResult::Acknowledged(Vec::new()));
    }
    admit_store(session, control, &stopping)?;
    for item in &mut prepared {
        if item.candidate.is_none() {
            let read =
                read_stored(session, item.slot).and_then(|tone| TonePayload::from_dump(&tone));
            observe_verification(session, Verification::StorePreflight, &read);
            item.candidate = Some(read?);
        }
    }
    check_store(control, &stopping)?;
    control.dispatch()?;
    let mut attempted = Vec::new();
    let outcome: Result<(), String> = (|| {
        for item in prepared {
            let slot = item.slot;
            let candidate = item
                .candidate
                .ok_or("Editor block requires an explicit candidate.")?;
            attempted.push(StoredTone {
                location: slot,
                tone: candidate.edit_dump(),
            });
            session.send(StoreFrame::Tone(PODXT_LIVE_TONE_MEMBER, slot, &candidate))?;
            if stopping() {
                break;
            }
        }
        session.send(StoreFrame::Commit)?;
        wait_for_store(session, true, None)
    })();
    Ok(match outcome {
        Ok(()) => EditorBlockResult::Acknowledged(attempted),
        Err(reason) => EditorBlockResult::Unknown {
            slots: attempted.into_iter().map(|entry| entry.location).collect(),
            reason,
        },
    })
}

/// L6SharcTonePatchManager.SendDevicePatch stages each addressed frame.
/// EndSendPatchBlock commits the block once and waits for the flash receipt.
pub(super) fn store_member_block<L: Link>(
    session: &mut Session<L>,
    profile: &SharcProfile,
    staged: &[(Location, TonePayload)],
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    if staged.is_empty() {
        return Ok(());
    }
    for (slot, tone) in staged {
        check()?;
        // EncodePatch substitutes the destination slot for the amp model in bank 1.
        let amp_setup;
        let tone = if slot.kind() == BankKind::AmpSetups {
            let mut body = *tone.as_bytes();
            body[32 + 12] = slot.index() as u8;
            amp_setup = TonePayload::from_bytes(body)?;
            &amp_setup
        } else {
            tone
        };
        session.send(StoreFrame::Tone(profile.tone_member, *slot, tone))?;
    }
    check()?;
    session.send(StoreFrame::Commit)?;
    wait_for_store(session, true, Some(profile))
}

/// The current device patch and its optional unsynchronized image, captured
/// locally before starting the Sync task.
pub struct EditorSyncCurrent {
    pub saved: StoredTone,
    pub draft: Option<TonePayload>,
}

pub struct EditorSyncSelection {
    pub saved: StoredTone,
    pub edited: Option<EditBuffer>,
}

/// L6EditorApp.SyncDeviceTask.DoTask reselects the current device patch
/// through L6PatchManager.SetCurrentPatch after EndSendPatchBlock succeeds.
pub fn reselect_after_editor_sync<L: Link>(
    session: &mut Session<L>,
    current: EditorSyncCurrent,
    acknowledged: &[StoredTone],
) -> Result<EditorSyncSelection, String> {
    let location = current.saved.location;
    if location.kind() != BankKind::Tones {
        return Err("The current PODxt Live patch must be a tone channel.".into());
    }
    let newly_stored = acknowledged.iter().find(|entry| entry.location == location);
    if newly_stored.is_none()
        && let Some(draft) = current.draft
    {
        send_editor_patch(session, &draft)?;
        return Ok(EditorSyncSelection {
            saved: current.saved,
            edited: Some(draft.edit_dump()),
        });
    }
    session.send(PodxtRequest::Program(location))?;
    let saved = newly_stored.map_or(current.saved, |entry| StoredTone {
        location,
        tone: entry.tone.clone(),
    });
    Ok(EditorSyncSelection {
        saved,
        edited: None,
    })
}

fn admit_store<L: Link>(
    session: &mut Session<L>,
    control: &StoreControl,
    stopping: &impl Fn() -> bool,
) -> Result<(), String> {
    if !session.allows(Operation::PodxtStoreRestore) {
        return Err("PODxt Live store is closed. No store was sent.".into());
    }
    check_store(control, stopping)?;
    identify_podxt_live(session)?;
    check_store(control, stopping)
}

fn check_store(control: &StoreControl, stopping: &impl Fn() -> bool) -> Result<(), String> {
    if stopping() {
        control.cancel();
    }
    control.check()
}

fn send_store<L: Link>(
    session: &mut Session<L>,
    slot: Location,
    candidate: &TonePayload,
    waiting: impl FnOnce(Duration),
    reset_on_unrelated_sysex: bool,
) -> Result<(), String> {
    session.send(StoreFrame::Tone(PODXT_LIVE_TONE_MEMBER, slot, candidate))?;
    session.send(StoreFrame::Commit)?;
    waiting(STORE_WAIT);
    wait_for_store(session, reset_on_unrelated_sysex, None)
}

fn run_store<L: Link>(
    session: &mut Session<L>,
    confirmation: ConfirmedStore,
    control: &StoreControl,
    stopping: impl Fn() -> bool,
    waiting: impl FnOnce(Duration),
) -> Result<StoreResult, String> {
    let slot = confirmation.0.slot;
    admit_store(session, control, &stopping)?;
    let plan = confirmation.0;
    let candidate = if let Some(original) = plan.original {
        let preflight = VerifiedToneBackup { slot, original }.verify_slot(session);
        observe_verification(session, Verification::StorePreflight, &preflight);
        preflight?;
        plan.candidate
            .expect("a backup-backed store has a candidate")
    } else if let Some(candidate) = plan.candidate {
        candidate
    } else {
        let preflight = read_stored(session, slot).and_then(|tone| TonePayload::from_dump(&tone));
        observe_verification(session, Verification::StorePreflight, &preflight);
        preflight?
    };
    check_store(control, &stopping)?;
    control.dispatch()?;

    let outcome = (|| {
        send_store(session, slot, &candidate, waiting, false)?;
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

fn wait_for_store<L: Link>(
    session: &mut Session<L>,
    reset_on_unrelated_sysex: bool,
    expected: Option<&SharcProfile>,
) -> Result<(), String> {
    use crate::session::{Outcome, ReplyKind, Stage};
    const OK: [u8; 7] = [0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7];
    const FAILURE: [u8; 7] = [0xf0, 0, 1, 0x0c, 3, 0x51, 0xf7];
    let started = session.link.elapsed();
    session.observe_stage(Stage::WaitForReply, Outcome::Started);
    let mut deadline = started + STORE_WAIT;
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
            if let Event::Sysex(frame) = &event
                && let Some(profile) = expected
                && is_edit_buffer(frame)
                && frame.last() == Some(&0xf7)
                && !profile.matches_tone_dump(frame)
            {
                session.observe_reply(
                    Outcome::Rejected,
                    Some(ReplyKind::PodxtTone),
                    Some(session.link.elapsed().saturating_sub(started)),
                );
                return Err(format!(
                    "Received a tone dump from the wrong member for {}.",
                    profile.name
                ));
            }
            if super::is_unsolicited_notification(&event) {
                // The editor's original store waits for SysEx silence.
                if reset_on_unrelated_sysex && receipt.is_none() && matches!(event, Event::Sysex(_))
                {
                    deadline = session.link.elapsed() + STORE_WAIT;
                }
                continue;
            }
            if let Event::Sysex(frame) = event {
                let next = match frame.as_slice() {
                    bytes if bytes == OK => Some(Ok(())),
                    bytes if bytes == FAILURE => {
                        Some(Err("PODxt reported flash write failure (03 51).".into()))
                    }
                    _ => None,
                };
                if reset_on_unrelated_sysex && next.is_some() {
                    receipt = next;
                    break;
                }
                if next.is_some() && receipt.is_some() {
                    session.observe_reply(
                        Outcome::Rejected,
                        Some(ReplyKind::PodxtStoreAck),
                        Some(session.link.elapsed().saturating_sub(started)),
                    );
                    return Err("Ambiguous PODxt store replies.".into());
                }
                if reset_on_unrelated_sysex && receipt.is_none() && next.is_none() {
                    deadline = session.link.elapsed() + STORE_WAIT;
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
