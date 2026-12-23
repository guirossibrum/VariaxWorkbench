//! Read-only measurement of host-observed Variax identity traffic.

use super::{identify_if_present_cancellable, procedures::check_read_identity};
use crate::{
    gate::GatePolicy,
    identity::Identity,
    session::{Link, Log, POLL, Path, Receive, RouteClass, Session},
};
use std::time::Duration;

pub const QUIET_WINDOW: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceivedByte {
    pub value: u8,
    pub elapsed: Duration,
    pub since_previous: Option<Duration>,
}

#[derive(Default)]
pub struct Observation {
    pub identity: Option<Identity>,
    pub quiet_after_reply: Option<Duration>,
    pub quiet_window_completed: bool,
}

/// Use the app's route-specific identity exchange, then listen without sending.
/// All bytes delivered in one transport read share the host observation time.
pub fn observe(
    link: &mut dyn Link,
    policy: &dyn GatePolicy,
    log: &mut dyn Log,
    stopping: &dyn Fn() -> bool,
    mut received: impl FnMut(ReceivedByte),
    observation: &mut Observation,
) -> Result<(), String> {
    let start = link.elapsed();
    let delay = link.route_caps().variax_identity_silence;
    let link = ObservedLink {
        inner: link,
        start,
        previous: None,
        received: &mut received,
    };
    let mut session = Session::new(link, policy, log);
    session.log_packets = false;
    let Some(answer) = identify_if_present_cancellable(&mut session, delay, stopping)? else {
        return Ok(());
    };
    observation.identity = Some(answer.identity);
    let reply_at = session
        .link
        .previous
        .unwrap_or_else(|| session.link.elapsed());
    let until = session.link.elapsed() + QUIET_WINDOW;
    while session.link.elapsed() < until && !stopping() {
        let wait = until.saturating_sub(session.link.elapsed()).min(POLL);
        match session.link.receive(wait)? {
            Receive::Packet(bytes) if !bytes.is_empty() => {
                observation
                    .quiet_after_reply
                    .get_or_insert_with(|| session.link.elapsed().saturating_sub(reply_at));
            }
            Receive::Gap { reason, .. } => return Err(reason),
            _ => {}
        }
    }
    if stopping() {
        return Err(super::IDENTITY_CANCELLED.into());
    }
    observation.quiet_window_completed = observation.quiet_after_reply.is_none();
    observation
        .quiet_after_reply
        .get_or_insert_with(|| until.saturating_sub(reply_at));
    check_read_identity(observation.identity.as_ref().expect("identity received"))
}

struct ObservedLink<'a> {
    inner: &'a mut dyn Link,
    start: Duration,
    previous: Option<Duration>,
    received: &'a mut dyn FnMut(ReceivedByte),
}

impl Link for ObservedLink<'_> {
    fn path(&self) -> Path {
        self.inner.path()
    }

    fn route_class(&self) -> RouteClass {
        self.inner.route_class()
    }

    fn usb_packet_size(&self) -> Option<usize> {
        self.inner.usb_packet_size()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.inner.write(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        match self.receive(wait)? {
            Receive::Packet(bytes) => Ok(Some(bytes)),
            Receive::Deadline => Ok(None),
            Receive::Gap { reason, .. } => Err(reason),
        }
    }

    fn receive(&mut self, wait: Duration) -> Result<Receive, String> {
        let packet = self.inner.receive(wait)?;
        let bytes = match &packet {
            Receive::Deadline => return Ok(packet),
            Receive::Packet(bytes) => bytes,
            Receive::Gap { prefix, .. } => prefix,
        };
        let now = self.elapsed();
        for &value in bytes {
            (self.received)(ReceivedByte {
                value,
                elapsed: now.saturating_sub(self.start),
                since_previous: self
                    .previous
                    .replace(now)
                    .map(|before| now.saturating_sub(before)),
            });
        }
        Ok(packet)
    }

    fn elapsed(&self) -> Duration {
        self.inner.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        self.inner.pause(duration);
    }
}
