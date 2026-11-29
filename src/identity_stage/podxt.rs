//! The Linux editor's bounded PODxt identity exchange on a selected port.
use line6_devices::{
    family::podxt::PodxtRequest,
    identity::Identity,
    midi::Event,
    session::{Link, Outcome as TransportOutcome, POLL, ReplyKind, Session},
};
use std::time::Duration;

const IDENTITY_WINDOW: Duration = Duration::from_secs(3);

/// Drain unsolicited traffic, ask once, and reject duplicate replies.
pub fn identify_linux<L: Link>(
    session: &mut Session<L>,
    check: impl Fn() -> Result<(), String>,
) -> Result<Identity, String> {
    check()?;
    session.listen(Duration::from_millis(200))?;
    check()?;
    session.send(PodxtRequest::Identity)?;
    let sent = session.link.elapsed();
    let until = sent + IDENTITY_WINDOW;
    let mut identity = None;
    while let Some(remaining) = until
        .checked_sub(session.link.elapsed())
        .filter(|time| !time.is_zero())
    {
        check()?;
        if let Some(events) = session.poll(remaining.min(POLL))? {
            for event in events {
                if let Event::Sysex(frame) = event
                    && let Some(reply) = Identity::parse(&frame)
                    && identity.replace(reply).is_some()
                {
                    session.observe_reply(
                        TransportOutcome::Rejected,
                        Some(ReplyKind::Identity),
                        Some(session.link.elapsed() - sent),
                    );
                    return Err("More than one PODxt identity answered.".into());
                }
            }
        }
    }
    check()?;
    let elapsed = Some(session.link.elapsed() - sent);
    let Some(reply) = identity else {
        let outcome = if session.has_partial_sysex() {
            TransportOutcome::Incomplete
        } else {
            TransportOutcome::Timeout
        };
        session.observe_reply(outcome, None, elapsed);
        return Err("No PODxt identity answered.".into());
    };
    session.observe_reply(TransportOutcome::Reply, Some(ReplyKind::Identity), elapsed);
    Ok(reply)
}
