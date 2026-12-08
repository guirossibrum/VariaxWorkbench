//! Ordered interrupt IN on the exact macOS PODxt Live claim. A scheduler
//! deadline never ends a native read. Only a terminal callback returns the
//! buffer and discharges transfer ownership.

use super::super::podxt::{SPEC, normalize_received};
use crate::session::{Boundary, Outcome, RouteClass, Stage, observe_boundary, record_boundary};
use std::time::Duration;

const ROUTE: RouteClass = RouteClass::MacPodxtInterrupt;

fn interrupt_fact(boundary: Boundary, outcome: Outcome) {
    record_boundary(ROUTE, Stage::Boundary(boundary), outcome, None);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Completed,
    TimedOut,
    Cancelled,
    Detached,
    Failed,
}

struct Completion {
    ticket: u64,
    status: Status,
    // The backend supplies a count only for bytes it can vouch for. The
    // buffer may still contain unused capacity or untrustworthy bytes.
    actual: Option<usize>,
    buffer: Vec<u8>,
}

trait InterruptBackend {
    // Failed submission leaves no transfer outstanding. The backend owns its
    // claim and rig lease until the transfer is quiescent, including on drop.
    fn submit(&mut self, ticket: u64, endpoint: u8, capacity: usize) -> Result<(), String>;
    // None is a scheduler wait expiry. An error loses coverage but provides
    // no evidence of quiescence. A completion hands back the terminal buffer
    // only after backend access to that transfer and buffer has ended.
    fn wait(&mut self, wait: Duration) -> Result<Option<Completion>, String>;
    // A queued cancellation or libusb NOT_FOUND race is Ok. Neither retires
    // the ticket. Terminal status and count still come through wait.
    fn cancel(&mut self) -> Result<(), String>;
    fn checked_release(&mut self) -> Result<(), String>;
    fn quarantine_pending(&mut self);
}

const QUARANTINED: &str = "PODxt USB interrupt IN did not quiesce. The USB claim and rig lease are quarantined until process exit.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gap {
    Submit(String),
    Wait(String),
    Cancel(String),
    UnexpectedCompletion,
    InvalidCount,
    Interrupted(Status),
    Detached,
    Failed,
}

#[cfg(any(test, target_os = "macos"))]
impl std::fmt::Display for Gap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Submit(error) | Self::Wait(error) | Self::Cancel(error) => f.write_str(error),
            Self::UnexpectedCompletion => f.write_str("Unexpected PODxt USB interrupt completion."),
            Self::InvalidCount => f.write_str("Invalid PODxt USB interrupt byte count."),
            Self::Interrupted(status) => {
                write!(f, "PODxt USB interrupt receive ended ({status:?}).")
            }
            Self::Detached => f.write_str("PODxt USB attachment disconnected during receive."),
            Self::Failed => f.write_str("PODxt USB interrupt receive failed."),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ingress {
    Deadline,
    Packet(Vec<u8>),
    // Process the authoritative prefix, then invalidate coverage and discard
    // partial framing before handling any freshness-dependent work.
    Gap { prefix: Vec<u8>, reason: Gap },
    Stopped,
}

struct Receiver<B> {
    backend: B,
    next_ticket: u64,
    pending: Option<u64>,
    stop: Option<Result<(), Gap>>,
    gap: bool,
    drain_wait_failed: bool,
    release: Option<Result<(), String>>,
}

impl<B: InterruptBackend> Receiver<B> {
    fn new(backend: B) -> Self {
        Self {
            backend,
            next_ticket: 0,
            pending: None,
            stop: None,
            gap: false,
            drain_wait_failed: false,
            release: None,
        }
    }

    fn arm(&mut self) -> Result<bool, Gap> {
        if self.stop.is_some() || self.gap || self.release.is_some() {
            return Ok(false);
        }
        if self.pending.is_none() {
            let ticket = self.next_ticket;
            self.next_ticket = ticket.checked_add(1).expect("interrupt ticket exhausted");
            let boundary = if ticket == 0 {
                Boundary::InterruptSubmit
            } else {
                Boundary::InterruptRearm
            };
            let result = self.backend.submit(ticket, SPEC.endpoint_in, SPEC.packet);
            let outcome = if result.is_ok() {
                Outcome::Succeeded
            } else {
                Outcome::Failed
            };
            interrupt_fact(boundary, outcome);
            if let Err(error) = result {
                self.gap = true;
                return Err(Gap::Submit(error));
            }
            self.pending = Some(ticket);
        }
        Ok(true)
    }

    fn poll(&mut self, wait: Duration) -> Ingress {
        if self.pending.is_none() {
            match self.arm() {
                Ok(true) => {}
                Ok(false) => return Ingress::Stopped,
                Err(reason) => return self.mark_gap(Vec::new(), reason),
            }
        }

        match self.backend.wait(wait) {
            Ok(None) => Ingress::Deadline,
            Ok(Some(completion)) => self.complete(completion),
            Err(error) => {
                if self.stop.is_some() && !self.drain_wait_failed {
                    self.drain_wait_failed = true;
                    interrupt_fact(Boundary::InterruptDrain, Outcome::Failed);
                }
                self.mark_gap(Vec::new(), Gap::Wait(error))
            }
        }
    }

    fn complete(&mut self, completion: Completion) -> Ingress {
        if self.pending != Some(completion.ticket) {
            return self.mark_gap(Vec::new(), Gap::UnexpectedCompletion);
        }
        self.pending = None;
        if self.stop.is_some() {
            interrupt_fact(
                Boundary::InterruptDrain,
                match completion.status {
                    Status::Completed => Outcome::Succeeded,
                    Status::Cancelled => Outcome::Cancelled,
                    Status::TimedOut => Outcome::Timeout,
                    Status::Detached | Status::Failed => Outcome::Failed,
                },
            );
        }
        let Completion {
            status,
            actual,
            mut buffer,
            ..
        } = completion;
        match status {
            Status::Detached => return self.mark_gap(Vec::new(), Gap::Detached),
            Status::Failed => return self.mark_gap(Vec::new(), Gap::Failed),
            _ => {}
        }
        let Some(actual) = actual.filter(|&len| len <= SPEC.packet && len <= buffer.len()) else {
            return self.mark_gap(Vec::new(), Gap::InvalidCount);
        };
        if self.gap {
            // A later callback can discharge ownership after a gap, but
            // cannot extend the earlier stream or repair its coverage.
            return Ingress::Stopped;
        }
        buffer.truncate(actual);
        normalize_received(&mut buffer);
        match status {
            Status::Completed => Ingress::Packet(buffer),
            // An interrupt abort may leave an unobserved tail. Preserve the
            // counted prefix and end coverage even when the count is zero.
            status => self.mark_gap(buffer, Gap::Interrupted(status)),
        }
    }

    fn mark_gap(&mut self, prefix: Vec<u8>, reason: Gap) -> Ingress {
        self.gap = true;
        Ingress::Gap { prefix, reason }
    }

    fn has_gap(&self) -> bool {
        self.gap
    }

    fn request_stop(&mut self) -> Result<(), Gap> {
        self.stop
            .get_or_insert_with(|| {
                if self.pending.is_some() {
                    observe_boundary(ROUTE, Stage::Boundary(Boundary::InterruptCancel), || {
                        self.backend.cancel()
                    })
                    .map_err(|error| {
                        self.gap = true;
                        Gap::Cancel(error)
                    })?;
                }
                Ok(())
            })
            .clone()
    }

    /// The single native shutdown sequence: cancel, drain, then release or quarantine.
    #[cfg(any(test, target_os = "macos"))]
    fn finish_checked(mut self) -> Result<(), String> {
        let cancel = self.request_stop().err();
        let deadline = std::time::Instant::now() + Duration::from_millis(400);
        while let Some(wait) = deadline.checked_duration_since(std::time::Instant::now()) {
            match self.poll(wait.min(Duration::from_millis(20))) {
                Ingress::Packet(_) | Ingress::Stopped => break,
                Ingress::Deadline => {}
                // Failed waits are distinct from terminal completions. Continue
                // with a bounded budget until the callback returns ownership.
                Ingress::Gap {
                    reason: Gap::Wait(_),
                    ..
                } => {
                    std::thread::sleep(Duration::from_millis(4));
                }
                Ingress::Gap { .. } => break,
            }
        }
        match (self.finish_or_quarantine(), cancel) {
            (Ok(()), _) => Ok(()),
            (Err(error), None) => Err(error),
            (Err(error), Some(cancel)) => Err(format!("{cancel} {error}")),
        }
    }

    fn finish_or_quarantine(mut self) -> Result<(), String> {
        if self.pending.is_some() {
            self.backend.quarantine_pending();
            interrupt_fact(Boundary::InterruptQuarantine, Outcome::Quarantined);
            return Err(QUARANTINED.into());
        }
        self.finish()
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Interrupt receive is still owned by the backend.".into());
        }
        self.release
            .get_or_insert_with(|| {
                observe_boundary(ROUTE, Stage::Release, || self.backend.checked_release())
            })
            .clone()
    }
}

#[cfg(target_os = "macos")]
mod native;
#[allow(unsafe_code)] // Raw libusb transfer and callback ownership only.
mod transfer;
#[cfg(target_os = "macos")]
pub use native::PodxtInterruptLink;

#[cfg(target_os = "macos")]
mod variax;
#[cfg(target_os = "macos")]
pub(in crate::transport::usb) use variax::VariaxInput;

#[cfg(test)]
mod tests;
