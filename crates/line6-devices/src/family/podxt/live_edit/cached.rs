use super::*;
use crate::session::{Outcome, ReplyKind, Stage};

/// A same-attachment recall candidate with exact addressed bytes and
/// uninterrupted observation through the transaction. The checked path
/// also requires a route where global 28 reliably reports device edits.
pub struct CachedRecall<'a> {
    pub current: &'a EditorBuffer,
    pub source: &'a EditBuffer,
    pub destination: &'a StoredTone,
    pub still_observed: &'a dyn Fn() -> bool,
}

/// The editor may select a clean saved copy on a continuously observed route.
/// Send one Program Change. The receiver may observe the echo independently.
pub fn send_cached_recall<L: Link>(
    session: &mut Session<L>,
    target: Location,
    cache: CachedRecall<'_>,
    cancelled: impl Fn() -> bool,
) -> Result<Option<EditorBuffer>, String> {
    if target.kind() != BankKind::Tones || !session.allows(Operation::PodxtChannelSwitch) {
        return Err("PODxt tone-channel recall is unavailable.".into());
    }
    check_observed_stop(session, &cancelled)?;
    if cache.destination.location != target
        || !(cache.still_observed)()
        || !same_recall_source(&cache.current.tone, cache.source)
    {
        return Ok(None);
    }
    validate_editor_tone(cache.source)?;
    validate_editor_tone(&cache.destination.tone)?;
    let phase = super::diagnostic::Observation::RecallPhase {
        phase: super::diagnostic::RecallPhase::Send,
    };
    session.observe_podxt(phase, Outcome::Started);
    let sent = session.send(PodxtRequest::Program(target));
    session.observe_podxt(
        phase,
        if sent.is_ok() {
            Outcome::Sent
        } else {
            Outcome::Failed
        },
    );
    sent.map_err(|error| format!("Could not send the channel switch. {error}"))?;
    Ok(Some(EditorBuffer {
        channel: target,
        tone: cache.destination.tone.clone(),
        packs: cache.current.packs,
    }))
}

/// Try a clean recall. A miss is returned only before a Program Change and
/// with no global reply outstanding. An error after selection requires a
/// checked refresh instead of retrying the write.
pub fn try_cached_recall<L: Link>(
    session: &mut Session<L>,
    target: Location,
    cache: CachedRecall<'_>,
    cancelled: impl Fn() -> bool,
    outstanding: &mut bool,
) -> Result<Option<EditorBuffer>, String> {
    if target.kind() != BankKind::Tones || !session.allows(Operation::PodxtChannelSwitch) {
        return Err("PODxt tone-channel recall is unavailable.".into());
    }
    check_observed_stop(session, &cancelled)?;
    let source = cache.current.channel;
    if source == target
        || cache.destination.location != target
        || !(cache.still_observed)()
        || !same_recall_source(&cache.current.tone, cache.source)
    {
        return Ok(None);
    }
    validate_editor_tone(cache.source)?;
    validate_editor_tone(&cache.destination.tone)?;
    if let Err(error) = open_editor(session, &cancelled) {
        session.receive_gap();
        return Err(error);
    }
    if !check_clean(session, source, &cancelled, outstanding)? || !(cache.still_observed)() {
        return Ok(None);
    }

    check_observed_stop(session, &cancelled)?;
    session.send(PodxtRequest::Program(target))?;
    let verified = (|| {
        let until = session.link.elapsed() + CHANNEL_LOAD;
        let orphans = session.assembler.orphans;
        let mut quiet = true;
        while session.link.elapsed() < until {
            check_observed_stop(session, &cancelled)?;
            let wait = (until - session.link.elapsed()).min(POLL);
            if let Some(events) = session.poll(wait)? {
                quiet &= events.iter().all(|event| benign(event, Some(target)));
            }
        }
        let framed =
            session.assembler.orphans == orphans && session.assembler.partial_sysex().is_none();
        if !framed {
            session.receive_gap();
        }
        Ok::<_, String>(
            quiet
                && framed
                && check_clean(session, target, &cancelled, outstanding)?
                && (cache.still_observed)(),
        )
    })()
    .map_err(|error| format!("The channel switch could not be verified. {error}"))?;
    if !verified {
        return Err(
            "The channel switch could not be verified. Read the playing tone again.".into(),
        );
    }
    Ok(Some(EditorBuffer {
        channel: target,
        tone: cache.destination.tone.clone(),
        packs: cache.current.packs,
    }))
}

fn check_clean<L: Link>(
    session: &mut Session<L>,
    channel: Location,
    cancelled: &impl Fn() -> bool,
    outstanding: &mut bool,
) -> Result<bool, String> {
    Ok(
        probe(session, Global::CurrentChannel, cancelled, outstanding)? == Some(channel.index())
            && probe(session, Global::Edited, cancelled, outstanding)? == Some(0),
    )
}

fn probe<L: Link>(
    session: &mut Session<L>,
    global: Global,
    cancelled: &impl Fn() -> bool,
    outstanding: &mut bool,
) -> Result<Option<u16>, String> {
    check_observed_stop(session, cancelled)?;
    *outstanding = true;
    session.send(PodxtRequest::QueryGlobal(global))?;
    let started = session.link.elapsed();
    session.observe_stage(Stage::WaitForReply, Outcome::Started);
    let deadline = started + GLOBAL_WINDOW;
    let orphans = session.assembler.orphans;
    let mut quiet = true;
    while session.link.elapsed() < deadline {
        check_observed_stop(session, cancelled)?;
        let wait = (deadline - session.link.elapsed()).min(POLL);
        let Some(events) = session.poll(wait)? else {
            continue;
        };
        check_observed_stop(session, cancelled)?;
        let mut value = None;
        for event in events {
            if let Event::Sysex(frame) = &event
                && let Some(decoded) = strict_global_value(frame, global)
            {
                if value.replace(decoded).is_some() {
                    session.receive_gap();
                    session.observe_reply(
                        Outcome::Rejected,
                        Some(ReplyKind::PodxtGlobal),
                        Some(session.link.elapsed().saturating_sub(started)),
                    );
                    return Err("Ambiguous PODxt global reply.".into());
                }
            } else {
                quiet &= benign(&event, None);
            }
        }
        quiet &= session.assembler.orphans == orphans;
        if let Some(value) = value {
            if session.assembler.partial_sysex().is_some() {
                session.receive_gap();
                session.observe_reply(
                    Outcome::Incomplete,
                    Some(ReplyKind::PodxtGlobal),
                    Some(session.link.elapsed().saturating_sub(started)),
                );
                return Err("Incomplete MIDI data after the PODxt global reply.".into());
            }
            session.observe_reply(
                if quiet {
                    Outcome::Reply
                } else {
                    Outcome::Rejected
                },
                Some(ReplyKind::PodxtGlobal),
                Some(session.link.elapsed().saturating_sub(started)),
            );
            *outstanding = false;
            return Ok(quiet.then_some(value));
        }
    }
    session.receive_gap();
    session.observe_reply(
        Outcome::Timeout,
        None,
        Some(session.link.elapsed().saturating_sub(started)),
    );
    Err("No valid PODxt global reply. Reconnect before using device actions.".into())
}

fn check_observed_stop<L: Link>(
    session: &mut Session<L>,
    cancelled: &impl Fn() -> bool,
) -> Result<(), String> {
    let result = check_stop(cancelled);
    if result.is_err() {
        session.receive_gap();
    }
    result
}

fn benign(event: &Event, selection: Option<Location>) -> bool {
    match event {
        Event::Short(bytes) if bytes[0] & 0xf0 == 0xc0 => {
            selection.is_some_and(|slot| bytes.as_slice() == [0xc0, slot.index() as u8])
        }
        Event::Short(bytes) if bytes[0] & 0xf0 == 0xb0 => LIVE_STATE_CCS.contains(&bytes[1]),
        Event::Sysex(frame) if save_notification(frame).is_some() => false,
        Event::Sysex(_) => {
            controller_notification(event).is_some_and(|(cc, _)| LIVE_STATE_CCS.contains(&cc))
        }
        _ => matches!(tone_event(event), ToneReadEvent::Ignore),
    }
}
