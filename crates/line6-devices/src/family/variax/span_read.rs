//! Bounded reads of the 1,092-word active buffer on Variax firmware 3.10.

use super::{
    HEADER, Preset, decode_word,
    diagnostic::{Observation, Operation as Trace, Reason, Reply},
    is_reply, select_preset, with_bridged_read_session,
};
use crate::{
    gate::Operation,
    midi::{Event, hex},
    session::{Link, Outcome, POLL, Path, Request, Session},
};
use std::time::Duration;

pub const BUFFER_WORDS: u16 = 1092;
// Monkey enables the same PODxt Live large-buffer relay, then waits 1 s (#232).
pub(super) const BRIDGE_SETTLE: Duration = Duration::from_secs(1);
const REPLY_WINDOW: Duration = Duration::from_secs(10);
const RETRY_PAUSE: Duration = Duration::from_millis(100);
const MAX_ATTEMPTS: u8 = 3;

/// An in-bounds, nonempty range in the active preset buffer, in words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PresetSpan {
    start: u16,
    count: u16,
}

impl PresetSpan {
    pub const fn new(start: u16, count: u16) -> Option<Self> {
        if start < BUFFER_WORDS && count != 0 && count <= BUFFER_WORDS - start {
            Some(Self { start, count })
        } else {
            None
        }
    }

    pub const fn start(self) -> u16 {
        self.start
    }

    pub const fn count(self) -> u16 {
        self.count
    }

    pub const fn reply_bytes(self) -> usize {
        8 + 6 * self.count as usize
    }

    /// Decode complete SysEx into the requested number of 24-bit words.
    /// A 0x3C reply carries neither the start address nor a sequence number.
    pub fn decode_reply(self, reply: &[u8]) -> Result<Vec<u32>, String> {
        if !is_reply(reply, 0x3c) {
            return Err("Invalid Variax 0x3C reply envelope or missing F7.".into());
        }
        if reply.len() != self.reply_bytes() {
            return Err(format!(
                "Variax 0x3C reply has {} bytes, expected {}.",
                reply.len(),
                self.reply_bytes()
            ));
        }
        reply[7..reply.len() - 1]
            .as_chunks::<6>()
            .0
            .iter()
            .map(|nibbles| decode_word(nibbles))
            .collect()
    }
}

impl Request for PresetSpan {
    fn bytes(self) -> Vec<u8> {
        let nibbles = |word: u16| (0..6).map(move |i| ((u32::from(word) >> (4 * i)) & 15) as u8);
        HEADER
            .into_iter()
            .chain([0, 0x3c])
            .chain(nibbles(self.count))
            .chain(nibbles(self.start))
            .chain([0xf7])
            .collect()
    }

    fn path(self) -> Path {
        Path::VariaxViaPodxt
    }

    fn operation(self) -> Operation {
        Operation::VariaxRead
    }
}

#[derive(Debug)]
pub struct SpanReply {
    pub span: PresetSpan,
    pub raw: Vec<u8>,
    pub words: Vec<u32>,
}

/// Read spans in order in one G3 session. Hand off each complete reply before
/// sending the next request. Cancellation stops the current reply wait. A
/// damaged reply can be retried twice, with cancellation checked before resending.
pub fn read_spans<L: Link>(
    session: &mut Session<L>,
    spans: &[PresetSpan],
    stopping: impl FnMut() -> bool,
    received: impl FnMut(SpanReply) -> Result<(), String>,
) -> Result<(), String> {
    read_spans_with_selection(session, None, spans, stopping, received)
}

/// Select a stored preset using the same command as the library sweep, then
/// read its active buffer before closing the bridge.
pub fn read_selected_spans<L: Link>(
    session: &mut Session<L>,
    preset: Preset,
    spans: &[PresetSpan],
    stopping: impl FnMut() -> bool,
    received: impl FnMut(SpanReply) -> Result<(), String>,
) -> Result<(), String> {
    if !session.allows(Operation::VariaxPresetSwitch) {
        return Err("Buffer selection requires VariaxPresetSwitch.".into());
    }
    read_spans_with_selection(session, Some(preset), spans, stopping, received)
}

fn read_spans_with_selection<L: Link>(
    session: &mut Session<L>,
    preset: Option<Preset>,
    spans: &[PresetSpan],
    mut stopping: impl FnMut() -> bool,
    received: impl FnMut(SpanReply) -> Result<(), String>,
) -> Result<(), String> {
    if session.link.path() != Path::VariaxViaPodxt || !session.allows(Operation::VariaxRead) {
        return Err("Buffer read requires the PODxt Live bridge and VariaxRead.".into());
    }
    if spans.is_empty() {
        return Ok(());
    }
    if stopping() {
        return Err("Variax buffer read cancelled or log unavailable.".into());
    }
    with_bridged_read_session(session, BRIDGE_SETTLE, |session| {
        if let Some(preset) = preset {
            if stopping() {
                return Err("Variax buffer read cancelled before selection.".into());
            }
            select_preset(session, preset)?;
        }
        read_active_spans(session, spans, stopping, received)
    })
}

/// Read on an already enabled bridge and MIDI session, as in a library sweep.
pub(super) fn read_active_spans<L: Link>(
    session: &mut Session<L>,
    spans: &[PresetSpan],
    mut stopping: impl FnMut() -> bool,
    mut received: impl FnMut(SpanReply) -> Result<(), String>,
) -> Result<(), String> {
    for &span in spans {
        if stopping() {
            Trace::BufferSpan
                .event()
                .reason(Reason::Cancelled)
                .record(session, Outcome::Failed);
            return Err("Variax buffer read cancelled or log unavailable.".into());
        }
        let reply = read_span(session, span, REPLY_WINDOW, ReadKind::Buffer, &mut stopping)
            .map_err(|error| format!("Start {}, count {}: {error}", span.start(), span.count()))?;
        received(reply)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadKind {
    Buffer,
    Metadata,
    CheckedMetadata,
}

pub(super) fn read_span<L: Link>(
    session: &mut Session<L>,
    span: PresetSpan,
    window: Duration,
    kind: ReadKind,
    mut stopping: impl FnMut() -> bool,
) -> Result<SpanReply, String> {
    let operation = match (kind, span.start()) {
        (ReadKind::Buffer, _) => Trace::BufferSpan,
        (_, 851) => Trace::MetadataFirst,
        _ => Trace::MetadataSecond,
    };
    for attempt in 1..=MAX_ATTEMPTS {
        let event = operation.event().reply(Reply::Span).attempt(attempt);
        event.record(session, Outcome::Started);
        let sent = session.send(span);
        if sent.is_err() {
            event
                .reason(Reason::SendFailed)
                .record(session, Outcome::Failed);
        }
        sent?;
        let error = match receive_span(session, span, window, kind, event, &mut stopping) {
            Ok(reply) => {
                event.record(session, Outcome::Reply);
                return Ok(reply);
            }
            Err(error) => error,
        };
        // A failed receive can leave the assembler inside a partial frame.
        session.assembler = Default::default();
        match error {
            ReceiveError::Stop(reason, error) => {
                let outcome = match reason {
                    Reason::Silence | Reason::UnrelatedTraffic => Outcome::Timeout,
                    _ => Outcome::Failed,
                };
                event.reason(reason).record(session, outcome);
                return Err(error);
            }
            ReceiveError::BadReply(reason, error) if attempt == MAX_ATTEMPTS => {
                event.reason(reason).record(session, Outcome::Failed);
                return Err(format!("{error} Failed after {MAX_ATTEMPTS} attempts."));
            }
            ReceiveError::BadReply(reason, error) => {
                event.reason(reason).record(session, Outcome::Rejected);
                session.link.pause(RETRY_PAUSE);
                if stopping() {
                    event
                        .reason(Reason::Cancelled)
                        .record(session, Outcome::Failed);
                    return Err("Variax buffer read cancelled or log unavailable.".into());
                }
                event.reason(reason).attempt(attempt + 1).retry(session);
                session.note(format!(
                    "Retrying Variax 0x3C start {}, count {} (attempt {}/{}): {error}",
                    span.start(),
                    span.count(),
                    attempt + 1,
                    MAX_ATTEMPTS,
                ));
            }
        }
    }
    unreachable!("the final attempt always returns")
}

enum ReceiveError {
    BadReply(Reason, String),
    Stop(Reason, String),
}

fn receive_span<L: Link>(
    session: &mut Session<L>,
    span: PresetSpan,
    window: Duration,
    kind: ReadKind,
    event: Observation,
    mut stopping: impl FnMut() -> bool,
) -> Result<SpanReply, ReceiveError> {
    let mut check = || {
        if stopping() {
            Err(ReceiveError::Stop(
                Reason::Cancelled,
                "Variax buffer read cancelled or log unavailable.".into(),
            ))
        } else {
            Ok(())
        }
    };
    check()?;
    let deadline = session.link.elapsed() + window;
    let orphans_before = session.assembler.orphans;
    let packets_at_start = session.packets_in;
    let mut in_sysex = false;
    let mut bad_reply = None;
    let mut reply = None;
    loop {
        let remaining = deadline.saturating_sub(session.link.elapsed());
        if remaining.is_zero() {
            let timeout = format!(
                "Timed out waiting for a complete {}-byte 0x3C reply ending in F7.",
                span.reply_bytes()
            );
            return Err(if in_sysex || bad_reply.is_some() {
                let (reason, error) = bad_reply.unwrap_or((Reason::Incomplete, timeout));
                ReceiveError::BadReply(reason, error)
            } else {
                let reason = if session.packets_in == packets_at_start {
                    Reason::Silence
                } else {
                    Reason::UnrelatedTraffic
                };
                ReceiveError::Stop(reason, timeout)
            });
        }

        let mut ended = false;
        let packets_before = session.packets_in;
        let polled = session.poll_with(remaining.min(POLL), |packet| {
            for &byte in packet {
                match byte {
                    0xf0 if in_sysex => {
                        bad_reply.get_or_insert_with(|| {
                            (
                                Reason::MalformedReply,
                                "New SysEx before the previous F7.".into(),
                            )
                        });
                    }
                    0xf0 => in_sysex = true,
                    0xf7 => {
                        ended = true;
                        in_sysex = false;
                    }
                    0xf1..=0xf6 => {
                        bad_reply.get_or_insert_with(|| {
                            (
                                Reason::UnexpectedReply,
                                "Unexpected system-common byte during 0x3C read.".into(),
                            )
                        });
                    }
                    _ => {}
                }
            }
            Ok(())
        });
        check()?;
        let events = match polled {
            Ok(events) => events,
            // poll_with counts input before feeding the assembler, so an error
            // here means a frame exceeded the assembler limit. Drain its tail.
            Err(error) if session.packets_in != packets_before => {
                bad_reply.get_or_insert((Reason::MalformedReply, error));
                session.assembler = Default::default();
                continue;
            }
            Err(error) => return Err(ReceiveError::Stop(Reason::TransportOrFraming, error)),
        };
        if session.assembler.orphans > orphans_before {
            bad_reply.get_or_insert_with(|| {
                (
                    Reason::OrphanTail,
                    "Unexpected orphan MIDI bytes during 0x3C read.".into(),
                )
            });
        }
        let Some(events) = events else { continue };
        for received in events {
            match received {
                Event::Sysex(message)
                    if [0x28, 0x4d, 0x74].iter().any(|&op| is_reply(&message, op)) =>
                {
                    event
                        .reply(Reply::notice(message[6]).expect("known notice"))
                        .reason(Reason::UnexpectedReply)
                        .record(session, Outcome::Rejected);
                    if kind == ReadKind::CheckedMetadata {
                        return Err(ReceiveError::Stop(
                            Reason::UnexpectedReply,
                            format!("Unexpected SysEx reply: {}", hex(&message)),
                        ));
                    }
                    session.note(format!("Skipped Variax notice 0x{:02X}.", message[6]));
                }
                Event::Sysex(raw) if reply.is_none() => match span.decode_reply(&raw) {
                    Ok(words) => reply = Some(SpanReply { span, raw, words }),
                    Err(error) => {
                        bad_reply.get_or_insert((Reason::MalformedReply, error));
                    }
                },
                Event::Short(message) => {
                    let status = message[0] & 0xf0;
                    let unexpected = match kind {
                        ReadKind::Buffer => status != 0xb0,
                        ReadKind::Metadata => false,
                        ReadKind::CheckedMetadata => status == 0xc0,
                    };
                    if unexpected {
                        event
                            .reply(if status == 0xc0 {
                                Reply::ProgramChange
                            } else {
                                Reply::OtherMidi
                            })
                            .reason(Reason::UnexpectedReply)
                            .record(session, Outcome::Rejected);
                        return Err(ReceiveError::Stop(
                            Reason::UnexpectedReply,
                            format!(
                                "Unexpected MIDI message during Variax 0x3C read: {}",
                                hex(&message),
                            ),
                        ));
                    }
                }
                Event::Sysex(_) => {
                    bad_reply.get_or_insert_with(|| {
                        (
                            Reason::UnexpectedReply,
                            "Extra SysEx during Variax 0x3C read.".into(),
                        )
                    });
                }
            }
        }
        if session.link.elapsed() <= deadline && !in_sysex {
            if ended && let Some((reason, error)) = bad_reply.take() {
                return Err(ReceiveError::BadReply(reason, error));
            }
            if bad_reply.is_none()
                && let Some(reply) = reply
            {
                return Ok(reply);
            }
        }
    }
}

#[cfg(test)]
mod tests;
