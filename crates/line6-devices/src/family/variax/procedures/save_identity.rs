//! Strict identity exchanges for the 5.1 save preflight.

use super::{IDENTITY_RETRY_DELAY, Identity, Link, Session};
use crate::family::variax::{
    VariaxRequest, WINDOW,
    diagnostic::{Operation as Trace, Reason, Reply as TraceReply},
};
use crate::session::{Outcome, POLL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveIdentity {
    Verified,
    /// No packet on request one, then exactly one orphan F7 on request two.
    SilenceThenOrphan,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reply {
    Identity,
    Silent,
    Orphan,
}

/// This exchange permits at most two requests on the original link. Only the
/// observed silence-then-F7 sequence can authorize a new read-only exchange
/// after the caller has verified USB cleanup.
pub fn identify_for_save_preflight<L: Link>(
    session: &mut Session<L>,
    stopping: &dyn Fn() -> bool,
    check: impl Fn(&Identity) -> Result<(), String>,
) -> Result<SaveIdentity, String> {
    let first = exchange(session, stopping, 1, None, &check)?;
    let retry = match first {
        Reply::Identity => return Ok(SaveIdentity::Verified),
        Reply::Silent => {
            session.note(format!(
                "No Variax identity traffic. Waiting {} ms before another request.",
                IDENTITY_RETRY_DELAY.as_millis()
            ));
            session.link.pause(IDENTITY_RETRY_DELAY);
            "Retrying the Variax identity request after silence."
        }
        Reply::Orphan => "Retrying the Variax identity request after an orphan F7.",
    };
    let reason = if first == Reply::Silent {
        Reason::Silence
    } else {
        Reason::OrphanTail
    };
    Trace::Preflight
        .event()
        .reply(TraceReply::Identity)
        .attempt(2)
        .reason(reason)
        .retry(session);
    match exchange(session, stopping, 2, Some(retry), &check)? {
        Reply::Identity => Ok(SaveIdentity::Verified),
        Reply::Orphan if first == Reply::Silent => Ok(SaveIdentity::SilenceThenOrphan),
        _ => Err(SAVE_PREFLIGHT_NO_IDENTITY.into()),
    }
}

pub const SAVE_PREFLIGHT_NO_IDENTITY: &str =
    "No complete Variax identity reply after two requests.";
pub const SAVE_PREFLIGHT_REOPEN_EXHAUSTED: &str =
    "Variax save preflight identity recovery exhausted after reopening USB.";

/// Exactly one request after a verified release and reclaim. No resend.
pub fn identify_after_save_preflight_reopen<L: Link>(
    session: &mut Session<L>,
    stopping: &dyn Fn() -> bool,
    check: impl Fn(&Identity) -> Result<(), String>,
) -> Result<(), String> {
    match exchange(
        session,
        stopping,
        1,
        Some("Retrying the Variax identity request once after verified USB release."),
        &check,
    )? {
        Reply::Identity => Ok(()),
        _ => Err(SAVE_PREFLIGHT_REOPEN_EXHAUSTED.into()),
    }
}

fn exchange<L: Link>(
    session: &mut Session<L>,
    stopping: &dyn Fn() -> bool,
    attempt: u8,
    retry: Option<&str>,
    check: &dyn Fn(&Identity) -> Result<(), String>,
) -> Result<Reply, String> {
    const PREFIX: [u8; 5] = [0xf0, 0x7e, 0x7f, 0x06, 0x02];
    const REPLY_LEN: usize = 17;
    const UNEXPECTED: &str = "Unrelated or malformed MIDI reply during Variax save preflight.";
    let check_stop = || -> Result<(), String> {
        if stopping() {
            Err("Stopped before verifying the Variax save identity.".into())
        } else {
            Ok(())
        }
    };
    let event = Trace::Preflight
        .event()
        .reply(TraceReply::Identity)
        .attempt(attempt);
    check_stop().inspect_err(|_| {
        event
            .reason(Reason::Cancelled)
            .record(session, Outcome::Failed)
    })?;
    if let Some(retry) = retry {
        session.note(retry);
    }
    event.record(session, Outcome::Started);
    let sent = session.send(VariaxRequest::Identity);
    event.sent(session, sent, Reason::SendFailed)?;
    let end = session.link.elapsed() + WINDOW;
    let mut frame = Vec::with_capacity(REPLY_LEN);
    let mut orphan = false;
    while let Some(left) = end
        .checked_sub(session.link.elapsed())
        .filter(|d| !d.is_zero())
    {
        check_stop().inspect_err(|_| {
            event
                .reason(Reason::Cancelled)
                .record(session, Outcome::Failed)
        })?;
        let mut malformed = false;
        let polled = session.poll_with(left.min(POLL), |packet| {
            if frame.is_empty() && !orphan && packet == [0xf7] {
                orphan = true;
                return Ok(());
            }
            if orphan || packet.is_empty() || packet.len() > REPLY_LEN - frame.len() {
                malformed = true;
                return Err(UNEXPECTED.into());
            }
            for &byte in packet {
                let index = frame.len();
                let good = match index {
                    0..=4 => byte == PREFIX[index],
                    5..=15 => byte < 0x80,
                    _ => byte == 0xf7,
                };
                if !good {
                    malformed = true;
                    return Err(UNEXPECTED.into());
                }
                frame.push(byte);
            }
            Ok(())
        });
        if polled.is_err() {
            let reason = if malformed {
                Reason::MalformedReply
            } else {
                Reason::TransportOrFraming
            };
            event.reason(reason).record(session, Outcome::Failed);
        }
        polled?;
        if frame.len() == REPLY_LEN {
            let identity = Identity::parse(&frame).ok_or(UNEXPECTED).inspect_err(|_| {
                event
                    .reason(Reason::MalformedReply)
                    .record(session, Outcome::Rejected);
            })?;
            event.result(session, check(&identity), Reason::UnsupportedIdentity)?;
            return Ok(Reply::Identity);
        }
    }
    if orphan {
        // An F7 only qualifies if nothing else arrived in the reply window.
        session.assembler = Default::default();
        event
            .reason(Reason::OrphanTail)
            .record(session, Outcome::OrphanQuiet);
        Ok(Reply::Orphan)
    } else if frame.is_empty() {
        event
            .reason(Reason::Silence)
            .record(session, Outcome::Timeout);
        Ok(Reply::Silent)
    } else {
        event
            .reason(Reason::Incomplete)
            .record(session, Outcome::Timeout);
        Err("Incomplete Variax identity reply during save preflight.".into())
    }
}
