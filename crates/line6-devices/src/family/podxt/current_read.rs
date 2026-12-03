//! Retry policy for an isolated, unaddressed PODxt Live edit-buffer read.

use super::diagnostic::{Observation as Fact, Read, RetryReason};
use super::procedures::observe_attempt;
use super::{
    EDIT_BUFFER_LEN, EditBuffer, Link, PODXT_LIVE_TONE_MEMBER, PodxtRequest, Session, WINDOW,
    remaining,
};
use crate::{
    midi::{Event, hex},
    session::{Outcome, POLL, ReplyKind, Stage},
};
use std::time::Duration;

const ATTEMPTS: u8 = 3;
const DRAIN: Duration = Duration::from_millis(300);
pub(super) const TONE_HEADER: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x74];

/// Treatment of an event outside the expected edit-buffer reply.
pub enum ToneReadEvent {
    Ignore,
    /// The observer handled a state change; it invalidates any retry.
    StateChanged,
    Unexpected,
}

/// Read the current tone on the caller's already verified, exclusively held
/// attachment with no earlier request outstanding. A timeout or an incomplete
/// reply permits reissuing only this read, provided observed tone state is stable.
/// The caller must quarantine the attachment if `outstanding` remains set.
/// `observe` sees non-tone events in wire order, including during the drain and
/// the reply guard. The timestamp is the packet arrival time. The final argument marks events
/// after a first-attempt candidate dump.
pub fn read_verified_current_tone<L: Link>(
    session: &mut Session<L>,
    check_stop: impl Fn() -> Result<(), String>,
    deadline: Option<Duration>,
    outstanding: &mut bool,
    observe: impl FnMut(&Event, Duration, bool) -> Result<ToneReadEvent, String>,
) -> Result<EditBuffer, String> {
    read_current_tone_in_window(session, check_stop, deadline, outstanding, observe, WINDOW)
}

pub(super) fn read_current_tone_in_window<L: Link>(
    session: &mut Session<L>,
    check_stop: impl Fn() -> Result<(), String>,
    deadline: Option<Duration>,
    outstanding: &mut bool,
    mut observe: impl FnMut(&Event, Duration, bool) -> Result<ToneReadEvent, String>,
    window: Duration,
) -> Result<EditBuffer, String> {
    if *outstanding || session.assembler.partial_sysex().is_some() {
        *outstanding = true;
        return Err("A previous PODxt reply may still be pending. The tone is ambiguous.".into());
    }

    let mut changed = false;
    for attempt in 1..=ATTEMPTS {
        check_stop()?;
        let now = session.link.elapsed();
        let required = if attempt == 1 {
            Duration::ZERO
        } else {
            window * 2
        };
        if deadline.is_some_and(|end| now >= end || now + required > end) {
            return Err("The PODxt tone read reached its time limit.".into());
        }
        // A failed transport write may still have reached the device.
        *outstanding = true;
        observe_attempt(session, Read::CurrentTone, attempt, ATTEMPTS);
        session.send(PodxtRequest::EditBuffer)?;
        let started = session.link.elapsed();
        session.observe_stage(Stage::WaitForReply, Outcome::Started);
        let end = (started + window).min(deadline.unwrap_or(Duration::MAX));
        let mut reason = "No 168-byte edit-buffer dump arrived.".to_owned();
        let mut incomplete = false;
        let mut reply = None;
        while let Some(left) = remaining(session, end) {
            check_stop()?;
            let events = session.poll(left.min(POLL))?;
            check_stop()?;
            let mut issue = Ok(());
            let mut rejected_kind = None;
            for event in events.into_iter().flatten() {
                let kind = ReplyKind::classify(&event);
                match event {
                    Event::Sysex(frame) if frame.starts_with(TONE_HEADER) => {
                        if reply.is_some() {
                            issue = Err("More than one PODxt tone reply arrived.".into());
                        } else if frame.len() == EDIT_BUFFER_LEN
                            && frame[6] == PODXT_LIVE_TONE_MEMBER
                        {
                            match EditBuffer::parse(frame) {
                                Ok(tone) => reply = Some(tone),
                                Err(error) => issue = Err(error),
                            }
                        } else if frame.len() < EDIT_BUFFER_LEN
                            && (frame.len() == TONE_HEADER.len() + 1
                                || frame[6] == PODXT_LIVE_TONE_MEMBER)
                        {
                            incomplete = true;
                            reason = format!(
                                "Incomplete PODxt tone reply has {} bytes, expected {EDIT_BUFFER_LEN}.",
                                frame.len()
                            );
                        } else {
                            issue = Err(format!("Unexpected PODxt tone reply: {}", hex(&frame)));
                        }
                    }
                    other => {
                        if let Err(error) = observe_event(
                            &other,
                            session.link.elapsed(),
                            attempt == 1 && reply.is_some(),
                            &mut observe,
                            &mut changed,
                        ) {
                            issue = Err(error);
                        }
                    }
                }
                if issue.is_err() && rejected_kind.is_none() {
                    rejected_kind = Some(kind);
                }
            }
            if let Some(kind) = rejected_kind {
                session.observe_reply(
                    Outcome::Rejected,
                    Some(kind),
                    Some(session.link.elapsed().saturating_sub(started)),
                );
            }
            issue?;
            if attempt == 1 && reply.is_some() && session.assembler.partial_sysex().is_some() {
                // Finish a trailing notification within this attempt's original window.
                // It could also be the start of a duplicate reply.
                continue;
            }
            if changed && (attempt > 1 || reply.is_some()) {
                if attempt == 1 {
                    // The sole reply arrived. The data is stale for the
                    // observed playing state, but no dump is still pending.
                    *outstanding = false;
                }
                session.observe_reply(
                    Outcome::Rejected,
                    None,
                    Some(session.link.elapsed().saturating_sub(started)),
                );
                return Err("The PODxt tone changed while waiting. The reply is ambiguous.".into());
            }
            if let Some(tone) = reply.take() {
                if attempt > 1 {
                    session.note("Checking for an extra PODxt dump before using the retried tone.");
                    let end = session.link.elapsed() + window;
                    observe_pending(session, &check_stop, end, true, &mut observe, &mut changed)?;
                }
                if session.assembler.partial_sysex().is_some() {
                    session.observe_reply(
                        Outcome::Incomplete,
                        Some(ReplyKind::PodxtTone),
                        Some(session.link.elapsed().saturating_sub(started)),
                    );
                    return Err("An unfinished SysEx followed the PODxt tone reply.".into());
                }
                session.observe_reply(
                    Outcome::Reply,
                    Some(ReplyKind::PodxtTone),
                    Some(session.link.elapsed().saturating_sub(started)),
                );
                *outstanding = false;
                return Ok(tone);
            }
        }
        let (outcome, kind) = if incomplete || reply.is_some() {
            (Outcome::Incomplete, Some(ReplyKind::PodxtTone))
        } else if let Some(frame) = session.assembler.partial_sysex() {
            (
                Outcome::Incomplete,
                frame
                    .starts_with(TONE_HEADER)
                    .then_some(ReplyKind::PodxtTone),
            )
        } else {
            (Outcome::Timeout, None)
        };
        session.observe_reply(
            outcome,
            kind,
            Some(session.link.elapsed().saturating_sub(started)),
        );
        if reply.is_some() {
            return Err("An unfinished SysEx followed the PODxt tone reply.".into());
        }
        if changed {
            return Err(format!(
                "{reason} The PODxt tone changed while waiting. The read was not retried."
            ));
        }
        if attempt == ATTEMPTS {
            return Err(format!(
                "{reason} The PODxt tone read used all {ATTEMPTS} attempts."
            ));
        }
        let end = session.link.elapsed() + DRAIN;
        if deadline.is_some_and(|deadline| end + window * 2 > deadline) {
            return Err(format!(
                "{reason} The PODxt tone read reached its time limit."
            ));
        }
        session.note("Discarding pending PODxt input after an incomplete read.");
        observe_pending(session, &check_stop, end, false, &mut observe, &mut changed)?;
        // Discard only a possible tone prefix. Keep running status and any
        // identifiable unsolicited message that is still arriving.
        if session
            .assembler
            .partial_sysex()
            .is_some_and(|frame| TONE_HEADER.starts_with(frame) || frame.starts_with(TONE_HEADER))
        {
            session.assembler.discard_partial_sysex();
        }
        session.observe_stage(Stage::Retry, Outcome::Started);
        session.observe_podxt(
            Fact::Retry {
                read: Read::CurrentTone,
                reason: if outcome == Outcome::Timeout {
                    RetryReason::Timeout
                } else {
                    RetryReason::Incomplete
                },
                next_attempt: attempt + 1,
            },
            Outcome::Started,
        );
        session.note(format!(
            "Retrying PODxt EditBuffer (attempt {}/{ATTEMPTS}): {reason}",
            attempt + 1
        ));
    }
    unreachable!("the final attempt returns")
}

fn observe_event(
    event: &Event,
    at: Duration,
    after_reply: bool,
    observe: &mut impl FnMut(&Event, Duration, bool) -> Result<ToneReadEvent, String>,
    changed: &mut bool,
) -> Result<(), String> {
    match observe(event, at, after_reply)? {
        ToneReadEvent::Ignore => Ok(()),
        ToneReadEvent::StateChanged => {
            *changed = true;
            Ok(())
        }
        ToneReadEvent::Unexpected => Err(format!(
            "Unexpected PODxt tone reply: {}",
            match event {
                Event::Sysex(bytes) | Event::Short(bytes) => hex(bytes),
            }
        )),
    }
}

fn observe_pending<L: Link>(
    session: &mut Session<L>,
    check_stop: &impl Fn() -> Result<(), String>,
    end: Duration,
    guarding: bool,
    observe: &mut impl FnMut(&Event, Duration, bool) -> Result<ToneReadEvent, String>,
    changed: &mut bool,
) -> Result<(), String> {
    while let Some(left) = remaining(session, end) {
        check_stop()?;
        let events = session.poll(left.min(POLL))?;
        check_stop()?;
        let mut issue = Ok(());
        for event in events.into_iter().flatten() {
            if matches!(&event, Event::Sysex(frame) if frame.starts_with(TONE_HEADER)) {
                if guarding {
                    session.observe_reply_class(Outcome::Rejected, ReplyKind::PodxtTone);
                    issue = Err(
                        "An extra PODxt tone reply arrived after the retry. The tone is ambiguous."
                            .into(),
                    );
                }
            } else if let Err(error) =
                observe_event(&event, session.link.elapsed(), false, observe, changed)
            {
                session.observe_reply_class(Outcome::Rejected, ReplyKind::classify(&event));
                issue = Err(error);
            }
        }
        issue?;
        if *changed {
            return Err("The PODxt tone changed during recovery. The reply is ambiguous.".into());
        }
    }
    check_stop()
}
