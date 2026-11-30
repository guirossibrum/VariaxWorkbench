//! Bounded PODxt identity exchanges on the opened route.
use line6_devices::{
    family::podxt::{IDENTITY_FAMILY, PODXT_LIVE_MEMBER, PodxtRequest},
    identity::Identity,
    midi::Event,
    session::{IdentityInput, Link, Outcome, POLL, ReplyKind, Session, Stage},
};
use std::time::Duration;

const IDENTITY_WINDOW: Duration = Duration::from_secs(3);

/// Startup can finish on the first supported ALSA identity. Checked CLI
/// operations survey the full window before proceeding.
#[derive(Clone, Copy)]
pub enum IdentityRead {
    Startup,
    Survey,
}

pub fn identify_on_route<L: Link>(
    session: &mut Session<L>,
    read: IdentityRead,
    check: impl Fn() -> Result<(), String>,
) -> Result<Option<Identity>, String> {
    if session.link.route_caps().podxt_identity_orphan_resend {
        line6_devices::family::podxt::discover_unique_identity(session, check)
    } else {
        exchange(session, check, matches!(read, IdentityRead::Startup)).map(Some)
    }
}

fn exchange<L: Link>(
    session: &mut Session<L>,
    check: impl Fn() -> Result<(), String>,
    finish_on_match: bool,
) -> Result<Identity, String> {
    let until = session.link.elapsed() + Duration::from_millis(200);
    let mut counts = IdentityInput::default();
    while let Some(remaining) = remaining(session, until) {
        check()?;
        for event in session.poll(remaining.min(POLL))?.into_iter().flatten() {
            record_input(&mut counts, &event);
        }
    }
    session.discard_identity_input(&mut counts);
    session.observe_stage(
        Stage::IdentityInput {
            before_request: true,
            counts,
        },
        Outcome::Succeeded,
    );
    check()?;
    session.send(PodxtRequest::Identity)?;

    let sent = session.link.elapsed();
    let until = sent + IDENTITY_WINDOW;
    let mut counts = IdentityInput::default();
    let mut identity = None;
    while let Some(remaining) = remaining(session, until) {
        check()?;
        for event in session.poll(remaining.min(POLL))?.into_iter().flatten() {
            record_input(&mut counts, &event);
            if let Event::Sysex(frame) = event
                && let Some(reply) = Identity::parse(&frame)
            {
                match &identity {
                    None => identity = Some(reply),
                    Some(previous) => {
                        if *previous == reply {
                            counts.duplicates += 1;
                            if finish_on_match {
                                continue;
                            }
                        }
                        observe_result(
                            session,
                            sent,
                            counts,
                            Outcome::Rejected,
                            Some(ReplyKind::Identity),
                        );
                        return Err("More than one PODxt identity answered.".into());
                    }
                }
            }
        }
        if finish_on_match
            && identity.as_ref().is_some_and(|reply| {
                reply.is_line6()
                    && reply.family == IDENTITY_FAMILY
                    && reply.member == PODXT_LIVE_MEMBER
            })
        {
            break;
        }
    }
    check()?;
    let Some(reply) = identity else {
        let outcome = if session.has_partial_sysex() {
            Outcome::Incomplete
        } else {
            Outcome::Timeout
        };
        observe_result(session, sent, counts, outcome, None);
        return Err("No PODxt identity answered.".into());
    };
    observe_result(
        session,
        sent,
        counts,
        Outcome::Reply,
        Some(ReplyKind::Identity),
    );
    Ok(reply)
}

fn remaining<L: Link>(session: &Session<L>, until: Duration) -> Option<Duration> {
    until
        .checked_sub(session.link.elapsed())
        .filter(|time| !time.is_zero())
}

fn record_input(counts: &mut IdentityInput, event: &Event) {
    match event {
        Event::Sysex(frame) => counts.record_sysex(frame),
        Event::Short(_) => counts.other_messages += 1,
    }
}

fn observe_result<L: Link>(
    session: &mut Session<L>,
    sent: Duration,
    counts: IdentityInput,
    outcome: Outcome,
    kind: Option<ReplyKind>,
) {
    session.observe_stage(
        Stage::IdentityInput {
            before_request: false,
            counts,
        },
        outcome,
    );
    session.observe_reply(outcome, kind, Some(session.link.elapsed() - sent));
}
