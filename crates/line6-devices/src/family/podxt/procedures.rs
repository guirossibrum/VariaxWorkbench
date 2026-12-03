//! Shared protocol operations over an already-open PODxt MIDI link.
//! The caller owns the rig lock and supplies the session's gate policy.

use super::diagnostic::{Observation as Fact, Read, RetryReason, StoredFailure, Verification};
use super::profile::SharcProfile;
use super::{
    BankKind, CC_GAP, CurrentTone, EditBuffer, IDENTITY_FAMILY, LiveControl, Location,
    PODXT_LIVE_PROFILE, PODXT_LIVE_TONE_MEMBER, PodxtRequest, STORED_GAP, STORED_READ_END,
    STORED_WINDOW, StoredTone, WINDOW, is_edit_buffer, is_unsolicited_notification, read_current,
};
use crate::{
    identity::Identity,
    midi::Event,
    session::{Link, Outcome, POLL, ReplyKind, Session, Stage, Wait},
};
use std::time::Duration;

pub(super) fn remaining<L: Link>(session: &Session<L>, end: Duration) -> Option<Duration> {
    end.checked_sub(session.link.elapsed())
        .filter(|duration| !duration.is_zero())
}

pub(super) fn observe_attempt<L: Link>(
    session: &mut Session<L>,
    read: Read,
    number: u8,
    limit: u8,
) {
    session.observe_podxt(
        Fact::Attempt {
            read,
            number,
            limit,
        },
        Outcome::Started,
    );
}

pub(super) fn observe_stored_failure<L: Link>(session: &mut Session<L>, reason: StoredFailure) {
    session.observe_podxt(Fact::StoredReadFailed { reason }, Outcome::Failed);
}

/// Instrument a family-owned reply window without changing its poll loop.
pub(super) fn observe_optional_reply<L: Link, T>(
    session: &mut Session<L>,
    kind: ReplyKind,
    read: impl FnOnce(&mut Session<L>) -> Result<Option<T>, String>,
) -> Result<Option<T>, String> {
    let started = session.link.elapsed();
    session.observe_stage(Stage::WaitForReply, Outcome::Started);
    let result = read(session);
    let (outcome, reply) = match &result {
        Ok(Some(_)) => (Outcome::Reply, Some(kind)),
        Ok(None) => (Outcome::Timeout, None),
        Err(_) => (Outcome::Failed, None),
    };
    let elapsed = session.link.elapsed().saturating_sub(started);
    session.observe_reply(outcome, reply, Some(elapsed));
    result
}

/// Drain, then identity; errors unless the reply is a PODxt.
pub(super) fn identify_podxt<L: Link>(
    session: &mut Session<L>,
) -> Result<(Vec<u8>, Identity), String> {
    identify_podxt_checked(session, || Ok(()), |_| Ok(()))
}

pub(super) fn identify_podxt_checked<L: Link>(
    session: &mut Session<L>,
    check_stop: impl Fn() -> Result<(), String>,
    check_identity: impl FnOnce(&Identity) -> Result<(), String>,
) -> Result<(Vec<u8>, Identity), String> {
    let (reply, identity) = request_identity_checked(session, check_stop)?;
    check_identity(&identity)?;
    if !identity.is_line6() || identity.family != IDENTITY_FAMILY {
        return Err("The reply is not a PODxt-family identity. Nothing else was sent.".into());
    }
    Ok((reply, identity))
}

/// Verify the attached PODxt Live and its firmware before any device write.
pub fn identify_podxt_live<L: Link>(session: &mut Session<L>) -> Result<Vec<u8>, String> {
    let (reply, identity) = request_identity(session)?;
    let verified = check_live_identity(&identity);
    session.observe_podxt(
        Fact::Verify {
            check: Verification::Identity,
        },
        if verified.is_ok() {
            Outcome::Succeeded
        } else {
            Outcome::Rejected
        },
    );
    verified?;
    Ok(reply)
}

pub fn check_live_identity(identity: &Identity) -> Result<(), String> {
    if PODXT_LIVE_PROFILE.matches_verified_identity(identity) {
        Ok(())
    } else {
        Err(format!(
            "Found firmware {} (family 0x{:04x}, member 0x{:04x}). The verified target is PODxt Live firmware 3.01.",
            identity.version_text(),
            identity.family,
            identity.member,
        ))
    }
}

fn request_identity<L: Link>(session: &mut Session<L>) -> Result<(Vec<u8>, Identity), String> {
    request_identity_checked(session, || Ok(()))
}

fn request_identity_checked<L: Link>(
    session: &mut Session<L>,
    check: impl Fn() -> Result<(), String>,
) -> Result<(Vec<u8>, Identity), String> {
    let answer = exchange_identity(session, &check, |session, retry| {
        session.wait_for_checked(
            WINDOW,
            |message| Identity::parse(message).is_some(),
            retry,
            &check,
        )
    })?;
    let Wait::Found(reply) = answer else {
        return Err("No identity reply from the PODxt. Nothing else was sent.".into());
    };
    let identity = Identity::parse(&reply).expect("checked above");
    Ok((reply, identity))
}

fn exchange_identity<L: Link>(
    session: &mut Session<L>,
    check: impl Fn() -> Result<(), String>,
    mut receive: impl FnMut(&mut Session<L>, bool) -> Result<Wait, String>,
) -> Result<Wait, String> {
    // Drain anything already queued. Sends nothing.
    session.listen_checked(Duration::from_millis(200), &check)?;
    check()?;
    observe_attempt(session, Read::Identity, 1, 2);
    session.send(PodxtRequest::Identity)?;
    let answer = receive(session, true)?;
    if matches!(answer, Wait::OrphanQuiet) {
        check()?;
        resend_identity(session)?;
        return receive(session, false);
    }
    Ok(answer)
}

/// Workbench startup uses the same identity sends and orphan recovery as Rig
/// Check, and keeps listening through its existing duplicate-reply window.
/// A completely silent exchange returns `None`.
pub fn discover_unique_identity<L: Link>(
    session: &mut Session<L>,
    check: impl Fn() -> Result<(), String>,
) -> Result<Option<Identity>, String> {
    const DISCOVERY_WINDOW: Duration = Duration::from_secs(3);
    let mut packets = 0;
    let mut orphans = 0;
    let mut malformed_identity = 0;
    let mut other_messages = 0;
    let answer = exchange_identity(session, &check, |session, can_resend| {
        let malformed_before = malformed_identity;
        let packets_before = session.packets_in;
        let orphans_before = session.assembler.orphans;
        let started = session.link.elapsed();
        session.observe_stage(Stage::WaitForReply, Outcome::Started);
        let mut last_packet = started;
        let until = last_packet + DISCOVERY_WINDOW;
        let mut identity = None;
        while let Some(left) = remaining(session, until) {
            check()?;
            let quiet_for = session.link.elapsed().saturating_sub(last_packet);
            if can_resend
                && identity.is_none()
                && session.orphaned_then_quiet(orphans_before, quiet_for)
            {
                orphans += session.assembler.orphans - orphans_before;
                packets += session.packets_in - packets_before;
                session.observe_reply(
                    Outcome::OrphanQuiet,
                    None,
                    Some(session.link.elapsed().saturating_sub(started)),
                );
                return Ok(Wait::OrphanQuiet);
            }
            if let Some(events) = session.poll(left.min(POLL))? {
                last_packet = session.link.elapsed();
                for event in events {
                    if let Event::Sysex(frame) = event {
                        if Identity::parse(&frame).is_some() {
                            if identity.replace(frame).is_some() {
                                session.observe_reply(
                                    Outcome::Rejected,
                                    Some(ReplyKind::Identity),
                                    Some(session.link.elapsed().saturating_sub(started)),
                                );
                                return Err("More than one PODxt identity answered.".into());
                            }
                            continue;
                        }
                        if matches!(frame.as_slice(), [0xf0, 0x7e, _, 0x06, 0x02, ..]) {
                            malformed_identity += 1;
                            continue;
                        }
                    }
                    other_messages += 1;
                }
            }
        }
        check()?;
        orphans += session.assembler.orphans - orphans_before;
        packets += session.packets_in - packets_before;
        let (outcome, kind) = if identity.is_some() {
            (Outcome::Reply, Some(ReplyKind::Identity))
        } else {
            missing_identity_reply(session, malformed_identity > malformed_before)
        };
        session.observe_reply(
            outcome,
            kind,
            Some(session.link.elapsed().saturating_sub(started)),
        );
        Ok(identity.map_or(Wait::Timeout, Wait::Found))
    })?;
    if let Wait::Found(reply) = answer {
        return Ok(Some(Identity::parse(&reply).expect("checked above")));
    }
    if packets == 0 {
        return Ok(None);
    }
    Err(format!(
        "No PODxt identity answered. Receive chunks: {packets}, orphan bytes: {orphans}, \
         malformed identity frames: {malformed_identity}, other messages: {other_messages}."
    ))
}

pub(super) fn missing_identity_reply<L: Link>(
    session: &Session<L>,
    malformed_identity: bool,
) -> (Outcome, Option<ReplyKind>) {
    if malformed_identity {
        (Outcome::Incomplete, Some(ReplyKind::Identity))
    } else if let Some(frame) = session.assembler.partial_sysex() {
        (
            Outcome::Incomplete,
            matches!(frame, [0xf0, 0x7e, _, 0x06, 0x02, ..]).then_some(ReplyKind::Identity),
        )
    } else {
        (Outcome::Timeout, None)
    }
}

pub(super) fn resend_identity<L: Link>(session: &mut Session<L>) -> Result<(), String> {
    session.observe_stage(Stage::Retry, Outcome::Started);
    session.observe_podxt(
        Fact::Retry {
            read: Read::Identity,
            reason: RetryReason::OrphanTail,
            next_attempt: 2,
        },
        Outcome::Started,
    );
    session.note(
        "PODxt identity reply arrived without its start. Sending the identity request once more.",
    );
    observe_attempt(session, Read::Identity, 2, 2);
    session.send(PodxtRequest::Identity)
}

/// Addressed reads for Locker Backup and Sync revert. Line 6 Edit 3.06
/// L6SharcTonePatchManager.RequestPatch waits for both the dump and block end on
/// PODxt Live. Only silence starts another attempt; unrelated SysEx restarts
/// the current one-second wait.
pub fn read_editor_slots<L: Link>(
    session: &mut Session<L>,
    slots: impl IntoIterator<Item = Location>,
    stopping: impl Fn() -> bool,
    outstanding: &mut bool,
    mut publish: impl FnMut(StoredTone),
) -> Result<(), String> {
    if stopping() {
        return Err("PODxt Live operation cancelled.".into());
    }
    identify_podxt_live(session)?;
    for slot in slots {
        if stopping() {
            return Err("PODxt Live operation cancelled.".into());
        }
        *outstanding = true;
        let tone = request_editor_tone(session, &PODXT_LIVE_PROFILE, Some(slot))?;
        *outstanding = false;
        publish(StoredTone {
            location: slot,
            tone,
        });
    }
    if stopping() {
        return Err("PODxt Live operation cancelled.".into());
    }
    Ok(())
}

/// Guitar XT RequestPatch. Only addressed requests wait for a block end.
/// As in Line 6 Edit, a matching dump is usable after the original waits
/// expire even if the block end never arrives.
pub(super) fn request_editor_tone<L: Link>(
    session: &mut Session<L>,
    profile: &SharcProfile,
    slot: Option<Location>,
) -> Result<EditBuffer, String> {
    const WAIT: Duration = Duration::from_secs(1);
    let (request, read) = slot.map_or((PodxtRequest::EditBuffer, Read::CurrentTone), |slot| {
        (PodxtRequest::Stored(slot), Read::StoredTone)
    });
    let mut tone = None;
    let mut marker = slot.is_none();
    for attempt in 1..=3 {
        observe_attempt(session, read, attempt, 3);
        session.send(request)?;
        let mut deadline = session.link.elapsed() + WAIT;
        while let Some(left) = deadline
            .checked_sub(session.link.elapsed())
            .filter(|left| !left.is_zero())
        {
            for event in session.poll(left.min(POLL))?.into_iter().flatten() {
                let Event::Sysex(frame) = event else { continue };
                deadline = session.link.elapsed() + WAIT;
                if super::live_read::is_unsolicited_sysex(&frame) {
                    continue;
                }
                if frame == STORED_READ_END {
                    marker = true;
                } else if profile.matches_tone_dump(&frame) {
                    tone = Some(EditBuffer::parse(frame)?);
                }
                if marker && let Some(tone) = tone.take() {
                    return Ok(tone);
                }
            }
        }
    }
    tone.ok_or_else(|| match slot {
        Some(slot) => format!("No stored reply for {}.", slot.slot_name()),
        None => "No 168-byte edit-buffer dump arrived.".into(),
    })
}

/// Read one addressed tone on the caller's established session.
/// A missing dump returns None after the same settle time as a successful read.
pub fn read_stored_tone<L: Link>(
    session: &mut Session<L>,
    location: Location,
) -> Result<Option<EditBuffer>, String> {
    read_stored_tone_observing(
        session,
        location,
        || Ok(()),
        StoredRead::Once(None),
        &mut false,
        |_, _| (),
    )
}

/// Read one addressed slot while the caller's session observes saved-slot
/// changes. Use the same already-verified session for the refresh and its
/// settle period. A complete save notice is asynchronous to the stored reply.
/// The receive observer sees it even if the reply is malformed or missing.
pub fn read_stored_tone_tracking_saves<L: Link>(
    session: &mut Session<L>,
    location: Location,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
) -> Result<Option<super::StoredTone>, String> {
    read_stored_tone_with_notices(session, location, cancelled, outstanding)
}

/// Read a missing local copy after selection while accepting its Program Change echo.
pub fn read_selected_channel<L: Link>(
    session: &mut Session<L>,
    location: Location,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
) -> Result<Option<StoredTone>, String> {
    read_stored_tone_with_notices(session, location, cancelled, outstanding)
}

fn read_stored_tone_with_notices<L: Link>(
    session: &mut Session<L>,
    location: Location,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
) -> Result<Option<StoredTone>, String> {
    if !session.allows(crate::gate::Operation::PodxtLibraryRead)
        || session.link.path() != crate::session::Path::PodxtMidi
    {
        return Err("The addressed PODxt library read is unavailable on this session.".into());
    }
    if *outstanding {
        session.receive_gap();
        return Err("An earlier PODxt reply is still outstanding.".into());
    }
    let result = read_stored_tone_observing(
        session,
        location,
        || {
            if cancelled() {
                Err("PODxt stored read cancelled.".into())
            } else {
                Ok(())
            }
        },
        StoredRead::Once(None),
        outstanding,
        |_, _| (),
    )
    .and_then(|tone| match tone {
        Some(tone) if tone.raw[6] == PODXT_LIVE_TONE_MEMBER => {
            *outstanding = false;
            Ok(Some(super::StoredTone { location, tone }))
        }
        Some(_) => Err("The stored reply is from an unexpected PODxt family member.".into()),
        None => Ok(None),
    });
    let stopped = cancelled();
    if *outstanding || stopped {
        session.receive_gap();
    }
    if stopped && result.is_ok() {
        return Err("PODxt stored read cancelled.".into());
    }
    result
}

#[derive(Clone, Copy)]
pub(super) enum StoredRead {
    Once(Option<Duration>),
    /// The editor owns the whole library session and may retry one address.
    Library,
}

/// An addressed exchange with cancellation and an observer for unsolicited
/// events. Only library reads may retry after a clean missing reply.
pub(super) fn read_stored_tone_observing<L: Link>(
    session: &mut Session<L>,
    location: Location,
    check_stop: impl Fn() -> Result<(), String>,
    mode: StoredRead,
    outstanding: &mut bool,
    mut observe: impl FnMut(&Event, Duration),
) -> Result<Option<EditBuffer>, String> {
    let (max_attempts, deadline) = match mode {
        StoredRead::Once(deadline) => (1, deadline),
        StoredRead::Library => (3, None),
    };
    for attempt in 1..=max_attempts {
        check_stop()?;
        if attempt > 1 {
            session.observe_stage(Stage::Retry, Outcome::Started);
            session.observe_podxt(
                Fact::Retry {
                    read: Read::StoredTone,
                    reason: RetryReason::Timeout,
                    next_attempt: attempt,
                },
                Outcome::Started,
            );
            session.note(format!(
                "Retrying PODxt stored {} {} (attempt {attempt}/{max_attempts}).",
                location.kind().name(),
                location.label(),
            ));
        }
        observe_attempt(session, Read::StoredTone, attempt, max_attempts);
        let tone = read_stored_attempt(
            session,
            location,
            &check_stop,
            deadline,
            outstanding,
            &mut observe,
            attempt > 1,
        )?;
        if tone.is_some() {
            return Ok(tone);
        }
    }
    Ok(None)
}

fn read_stored_attempt<L: Link>(
    session: &mut Session<L>,
    location: Location,
    check_stop: impl Fn() -> Result<(), String>,
    deadline: Option<Duration>,
    outstanding: &mut bool,
    mut observe: impl FnMut(&Event, Duration),
    retried: bool,
) -> Result<Option<EditBuffer>, String> {
    check_stop()?;
    if session.assembler.partial_sysex().is_some() {
        *outstanding = true;
        observe_stored_failure(session, StoredFailure::UnfinishedFrame);
        return Err("An earlier SysEx is incomplete before the stored PODxt read.".into());
    }
    if deadline.is_some_and(|end| session.link.elapsed() + STORED_GAP >= end) {
        return Err("The stored PODxt read reached its time limit.".into());
    }
    *outstanding = true;
    session
        .send(PodxtRequest::Stored(location))
        .inspect_err(|_| {
            observe_stored_failure(session, StoredFailure::Transport);
        })?;
    observe_optional_reply(session, ReplyKind::PodxtTone, |session| {
        wait_for_stored(session, check_stop, deadline, &mut observe, retried)
    })
}

fn wait_for_stored<L: Link>(
    session: &mut Session<L>,
    check_stop: impl Fn() -> Result<(), String>,
    deadline: Option<Duration>,
    mut observe: impl FnMut(&Event, Duration),
    retried: bool,
) -> Result<Option<EditBuffer>, String> {
    let reply_end = (session.link.elapsed() + STORED_WINDOW)
        .min(deadline.unwrap_or(Duration::MAX).saturating_sub(STORED_GAP));
    let mut end = reply_end + STORED_GAP;
    // Keep the dump and its settle period in one exchange. The packet
    // containing the dump's F7 can also contain the block-end frame.
    let mut tone = None;
    let mut saw_marker = false;
    let mut in_sysex = false;
    let orphans = session.assembler.orphans;
    loop {
        check_stop()?;
        let now = session.link.elapsed();
        if now >= end {
            break;
        }
        let next_deadline = if tone.is_none() && now < reply_end {
            reply_end
        } else {
            end
        };
        let mut interrupted = false;
        let Some(events) = session
            .poll_with((next_deadline - now).min(POLL), |packet| {
                // The assembler keeps partial SysEx across packets. Detect a frame
                // that is abandoned or still unfinished when this read ends.
                for status in packet.iter().copied().filter(|b| (0x80..0xf8).contains(b)) {
                    interrupted |= in_sysex && status != 0xf7;
                    in_sysex = status == 0xf0;
                }
                Ok(())
            })
            .inspect_err(|_| observe_stored_failure(session, StoredFailure::Transport))?
        else {
            continue;
        };
        check_stop()?;
        let mut issue = Ok(());
        for event in events {
            if is_unsolicited_notification(&event) {
                observe(&event, session.link.elapsed());
                continue;
            }
            match event {
                Event::Sysex(frame)
                    if tone.is_none()
                        && session.link.elapsed() <= reply_end
                        && is_edit_buffer(&frame) =>
                {
                    match EditBuffer::parse(frame) {
                        Ok(reply) => tone = Some(reply),
                        Err(error) => {
                            session.observe_reply_class(Outcome::Incomplete, ReplyKind::PodxtTone);
                            observe_stored_failure(session, StoredFailure::MalformedTone);
                            issue = Err(error);
                        }
                    }
                    // A retried address can have more than one request in
                    // flight. Remain on that address through the full reply
                    // window so a second dump cannot be accepted at the next
                    // slot. Ordinary reads still get just the settle period.
                    let settle = if retried {
                        STORED_WINDOW + STORED_GAP
                    } else {
                        STORED_GAP
                    };
                    end = session.link.elapsed() + settle;
                }
                Event::Sysex(frame)
                    if tone.is_some() && !saw_marker && frame == STORED_READ_END =>
                {
                    saw_marker = true;
                }
                Event::Sysex(frame) => {
                    let kind = ReplyKind::sysex(&frame);
                    let outcome = if kind == ReplyKind::PodxtTone && !is_edit_buffer(&frame) {
                        Outcome::Incomplete
                    } else {
                        Outcome::Rejected
                    };
                    session.observe_podxt(
                        Fact::UnexpectedMessage {
                            kind,
                            length: frame.len(),
                        },
                        outcome,
                    );
                    observe_stored_failure(session, StoredFailure::UnexpectedReply);
                    session.observe_reply_class(outcome, kind);
                    issue = Err(format!(
                        "Unexpected SysEx reply: {kind:?}, {} bytes.",
                        frame.len()
                    ));
                }
                Event::Short(_) => {}
            }
        }
        if interrupted {
            observe_stored_failure(session, StoredFailure::InterruptedFrame);
            return Err("Interrupted SysEx during a stored PODxt read.".into());
        }
        if session.assembler.orphans != orphans {
            observe_stored_failure(session, StoredFailure::OrphanBytes);
            return Err("Unexpected orphan MIDI bytes during a stored PODxt read.".into());
        }
        issue?;
    }
    if in_sysex {
        observe_stored_failure(session, StoredFailure::UnfinishedFrame);
        return Err("Unfinished SysEx during a stored PODxt read.".into());
    }
    Ok(tone)
}

pub(super) fn read_edit_buffer<L: Link>(session: &mut Session<L>) -> Result<EditBuffer, String> {
    read_edit_buffer_checked(session, || Ok(()))
}

pub(super) fn read_edit_buffer_checked<L: Link>(
    session: &mut Session<L>,
    check: impl Fn() -> Result<(), String>,
) -> Result<EditBuffer, String> {
    request_tone(None, |request, window| {
        wait_tone_checked(session, request, window, check)
    })?
    .ok_or_else(|| "No 168-byte edit-buffer dump arrived.".into())
}

/// Read the same tone frames through a blocking session or an editor
/// listener that also needs cancellation and unsolicited notifications.
pub(super) fn request_tone(
    location: Option<Location>,
    exchange: impl FnOnce(PodxtRequest, Duration) -> Result<Option<Vec<u8>>, String>,
) -> Result<Option<EditBuffer>, String> {
    let (request, window) = location.map_or((PodxtRequest::EditBuffer, WINDOW), |location| {
        (PodxtRequest::Stored(location), STORED_WINDOW)
    });
    exchange(request, window)?
        .map(EditBuffer::parse)
        .transpose()
}

pub(super) fn wait_tone_checked<L: Link>(
    session: &mut Session<L>,
    request: PodxtRequest,
    window: Duration,
    check: impl Fn() -> Result<(), String>,
) -> Result<Option<Vec<u8>>, String> {
    check()?;
    let read = if matches!(request, PodxtRequest::Stored(_)) {
        Read::StoredTone
    } else {
        Read::CurrentTone
    };
    observe_attempt(session, read, 1, 1);
    session.send(request)?;
    match session.wait_for_checked(window, is_edit_buffer, false, check)? {
        Wait::Found(reply) => Ok(Some(reply)),
        _ => Ok(None),
    }
}

/// Send one logical control in encoder order, including the gap between
/// bytes of compound values. Callers choose when to cancel and read back.
pub(super) fn send_control<L: Link>(
    session: &mut Session<L>,
    control: LiveControl,
    target: u16,
    mut sent: impl FnMut(u8, u8),
) -> Result<(), String> {
    for (cc, value, request) in control.messages(target) {
        session.send(request)?;
        sent(cc, value);
        session.link.pause(CC_GAP);
    }
    Ok(())
}

/// Select the previously recorded channel after re-verifying the 3.01
/// identity, then return its playing tone for the caller to compare.
pub fn restore_channel<L: Link>(
    session: &mut Session<L>,
    channel: Location,
) -> Result<CurrentTone, String> {
    if channel.kind() != BankKind::Tones {
        return Err("Only tone channels can be selected.".into());
    }
    identify_podxt_live(session)?;
    session.send(PodxtRequest::Program(channel))?;
    session.link.pause(Duration::from_millis(400));
    read_current(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::podxt::{ReadCommand, read_live};
    use crate::identity::tests::PODXT_LIVE;
    use crate::session::{
        Path, Quiet, Request,
        testing::{AllowAll, Fake, packets},
    };

    fn live_identity() -> Vec<u8> {
        let mut reply = PODXT_LIVE.to_vec();
        reply[12..16].copy_from_slice(&[0, 3, 0, 1]);
        reply
    }

    #[test]
    fn identity_retries_one_orphan_tail_then_permits_current_tone_read() {
        let reply = live_identity();
        let tone = super::super::tests::synthetic();
        for editor in [false, true] {
            let script = vec![
                (PodxtRequest::Identity, vec![reply[16..].to_vec()]),
                (PodxtRequest::Identity, packets(&reply)),
                (PodxtRequest::EditBuffer, packets(&tone)),
            ];
            let mut log = Quiet;
            let mut session = Session::new(Fake::new(Path::PodxtMidi, script), &AllowAll, &mut log);
            let observed = if editor {
                let mut current = None;
                read_live(
                    &mut session,
                    ReadCommand::Current,
                    || false,
                    |update| {
                        if let crate::family::podxt::ReadUpdate::Current(tone) = update {
                            current = Some(tone);
                        }
                    },
                )
                .unwrap();
                current.unwrap()
            } else {
                read_current(&mut session).unwrap().tone
            };
            assert_eq!(observed.raw, tone);
            session.link.assert_finished();
        }
    }

    #[test]
    fn identity_never_retries_silence_or_resends_twice() {
        for (first, second) in [(vec![], None), (vec![vec![0xf7]], Some(vec![vec![0xf7]]))] {
            for editor in [false, true] {
                let mut script = vec![(PodxtRequest::Identity, first.clone())];
                if let Some(second) = &second {
                    script.push((PodxtRequest::Identity, second.clone()));
                }
                let mut log = Quiet;
                let mut session =
                    Session::new(Fake::new(Path::PodxtMidi, script), &AllowAll, &mut log);
                if editor {
                    assert!(
                        read_live(&mut session, ReadCommand::Current, || false, |_| {}).is_err()
                    );
                } else {
                    assert!(read_current(&mut session).is_err());
                }
                let identity = PodxtRequest::Identity.bytes();
                assert_eq!(
                    session.link.writes,
                    vec![identity; 1 + usize::from(second.is_some())]
                );
                session.link.assert_finished();
            }
        }
    }

    #[test]
    fn editor_revert_retries_only_on_silence_and_accepts_marker_before_dump() {
        let target = Location::tone_from_label("1B").unwrap();
        let dump = super::super::tests::synthetic();
        let mut different_member = dump.clone();
        different_member[6] = 2;
        let script = vec![
            (PodxtRequest::Identity, vec![live_identity()]),
            (PodxtRequest::Stored(target), vec![different_member]),
            (
                PodxtRequest::Stored(target),
                vec![STORED_READ_END.to_vec(), dump.clone()],
            ),
        ];
        let mut log = Quiet;
        let mut session = Session::new(Fake::new(Path::PodxtMidi, script), &AllowAll, &mut log);
        let mut entries = Vec::new();
        let mut pending = false;
        read_editor_slots(
            &mut session,
            [target],
            || false,
            &mut pending,
            |entry| entries.push(entry),
        )
        .unwrap();
        assert!(!pending);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].location, target);
        assert_eq!(entries[0].tone.raw, dump);
        session.link.assert_finished();
    }

    #[test]
    fn editor_revert_stops_at_silent_slot_and_retains_completed_prefix() {
        let first = Location::tone_from_label("1A").unwrap();
        let second = Location::tone_from_label("1B").unwrap();
        let third = Location::tone_from_label("1C").unwrap();
        let dump = super::super::tests::synthetic();
        let mut script = vec![
            (PodxtRequest::Identity, vec![live_identity()]),
            (
                PodxtRequest::Stored(first),
                vec![dump, STORED_READ_END.to_vec()],
            ),
        ];
        script.extend((0..3).map(|_| (PodxtRequest::Stored(second), vec![])));
        let mut log = Quiet;
        let mut session = Session::new(Fake::new(Path::PodxtMidi, script), &AllowAll, &mut log);
        let mut entries = Vec::new();
        let mut pending = false;
        let result = read_editor_slots(
            &mut session,
            [first, second, third],
            || false,
            &mut pending,
            |entry| entries.push(entry),
        );
        assert!(result.unwrap_err().contains("1B"));
        assert!(pending);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].location, first);
        session.link.assert_finished();
    }

    #[test]
    fn addressed_end_marker_is_optional_and_does_not_change_read_budgets() {
        let slot = Location::tone_from_label("1B").unwrap();
        let dump = super::super::tests::synthetic();
        for (reply, expected_elapsed) in [
            (vec![], STORED_WINDOW + STORED_GAP),
            (vec![dump.clone()], Duration::from_millis(4) + STORED_GAP),
            (
                vec![dump.clone(), STORED_READ_END.to_vec()],
                Duration::from_millis(4) + STORED_GAP,
            ),
        ] {
            let has_dump = !reply.is_empty();
            let mut log = Quiet;
            let mut session = Session::new(
                Fake::new(Path::PodxtMidi, vec![(PodxtRequest::Stored(slot), reply)]),
                &AllowAll,
                &mut log,
            );
            let actual = read_stored_tone(&mut session, slot).unwrap();
            assert_eq!(
                actual.as_ref().map(|tone| &tone.raw),
                has_dump.then_some(&dump)
            );
            assert_eq!(session.link.elapsed(), expected_elapsed);
            session.link.assert_finished();
        }
    }

    #[test]
    fn addressed_read_rejects_malformed_or_unrelated_frames() {
        let slot = Location::tone_from_label("1B").unwrap();
        let dump = super::super::tests::synthetic();
        let marker = STORED_READ_END.to_vec();
        let marker_prefix = marker[..marker.len() - 1].to_vec();
        let malformed_marker = [marker_prefix.clone(), vec![0x01, 0xf7]].concat();
        let unrelated = vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7];
        for (reply, error) in [
            (vec![marker.clone()], "Unexpected SysEx"),
            (
                vec![[marker.clone(), dump.clone()].concat()],
                "Unexpected SysEx",
            ),
            (
                vec![[dump.clone(), malformed_marker.clone()].concat()],
                "Unexpected SysEx",
            ),
            (vec![dump.clone(), malformed_marker], "Unexpected SysEx"),
            (vec![dump.clone(), unrelated], "Unexpected SysEx"),
            (
                vec![dump.clone(), marker.clone(), marker],
                "Unexpected SysEx",
            ),
            (
                vec![dump.clone(), marker_prefix.clone()],
                "Unfinished SysEx",
            ),
            (
                vec![[dump.clone(), marker_prefix].concat(), dump.clone()],
                "Interrupted SysEx",
            ),
            (
                vec![[dump.clone(), vec![0xf7]].concat()],
                "Unexpected orphan",
            ),
        ] {
            let mut log = Quiet;
            let mut session = Session::new(
                Fake::new(Path::PodxtMidi, vec![(PodxtRequest::Stored(slot), reply)]),
                &AllowAll,
                &mut log,
            );
            let observed = read_stored_tone(&mut session, slot).unwrap_err();
            assert!(observed.contains(error), "{observed}");
            session.link.assert_finished();
        }
    }

    #[test]
    fn strict_current_tone_read_does_not_accept_the_addressed_end_marker() {
        let dump = [super::super::tests::synthetic(), STORED_READ_END.to_vec()].concat();
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::new(
                Path::PodxtMidi,
                vec![(PodxtRequest::EditBuffer, vec![dump])],
            ),
            &AllowAll,
            &mut log,
        );
        session.require_expected_sysex();
        assert!(
            read_edit_buffer(&mut session)
                .unwrap_err()
                .contains("Unexpected SysEx")
        );
        session.link.assert_finished();
    }
}
