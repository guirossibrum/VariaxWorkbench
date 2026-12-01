//! Windows PODxt Live identity candidate. Production device actions do not use it.

mod completion;
mod epoch;
mod pairing;
pub use pairing::{Ancestor, Binding, Direction, InterfacePath, Inventory, Pair, Port, Unit};

#[cfg(all(
    target_os = "windows",
    feature = "winmm-candidate",
    not(any(test, feature = "test-support"))
))]
pub mod native;

use crate::family::podxt::{IDENTITY_FAMILY, PODXT_LIVE_MEMBER};
use crate::gate::{GatePolicy, Operation};
use crate::identity::{Identity, REQUEST};
use crate::midi::{Assembler, Event, ReceiveObserver};
use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

const EXCHANGE_WINDOW: Duration = Duration::from_secs(2);
const RELEASE_WINDOW: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    UnitCount(usize),
    InvalidInstanceId,
    UnitNotReady,
    UnsupportedDriver,
    UnresolvedPort(Direction, u32),
    InvalidPortId(Direction, u32),
    PortCount(Direction, usize),
    ChangedBinding,
    GateClosed,
    Cancelled,
    TimedOut,
    PartialReply,
    ReceiveGap,
    WrongIdentity,
    Backend(String),
    ReleaseUnverified(Vec<ReleaseFailure>),
    Quarantined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseStep {
    StopInput,
    Reset,
    ReturnBuffers,
    Unprepare,
    Close,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReleaseFailure {
    pub direction: Direction,
    pub step: ReleaseStep,
    pub detail: String,
}

/// A fresh receive window for one open, even when the attachment is unchanged.
/// Tag completions with the window that queued their buffers.
#[derive(Clone, Debug)]
pub struct ReceiveWindow(Arc<()>);

#[derive(Debug)]
pub enum Input {
    LongData(ReceiveWindow, Vec<u8>),
    Gap,
    Deadline,
    Cancelled,
}

/// A candidate backend owns all handles and buffers, including acquisitions
/// made by a call which subsequently fails. An attempted direction must accept
/// teardown, with no-op success for steps whose resources were never acquired.
pub trait Backend {
    /// The epoch is supplied by a continuously monitored topology source. Advance
    /// it on changes, including removal followed by return of identical IDs.
    /// On notification loss or an unstable scan return an error until resynced
    /// at a fresh epoch. Never reuse an epoch within this backend.
    fn snapshot(&mut self) -> Result<(u64, Inventory), String>;
    fn open(&mut self, direction: Direction, id: u32, deadline: Instant) -> Result<(), String>;
    /// Prepare, queue and start fresh input buffers for this open.
    fn start_input(&mut self, window: &ReceiveWindow, deadline: Instant) -> Result<(), String>;
    /// Submit exactly one long message. Exclude input from before submission
    /// and callbacks from any previous open from the following receive window.
    fn submit_identity(&mut self, request: &[u8; 6], deadline: Instant) -> Result<(), String>;
    /// Deliver only bytes recorded for this open. Report lost, invalid or
    /// overflowed input as Gap. Honor the deadline and poll for cancellation.
    fn receive(&mut self, deadline: Instant, cancelled: &dyn Fn() -> bool)
    -> Result<Input, String>;
    /// Check each native result. ReturnBuffers proves driver ownership ended
    /// and its consumers have drained the returned buffers. Close also proves
    /// callbacks are quiescent. Retain memory/handles if release is uncertain.
    fn release(
        &mut self,
        direction: Direction,
        step: ReleaseStep,
        deadline: Instant,
    ) -> Result<(), String>;
}

#[derive(Debug, PartialEq, Eq)]
struct ObservedBinding {
    epoch: u64,
    inventory: Inventory,
    pair: Pair,
}

/// An opaque generation issued by one route for an observed binding.
#[derive(Clone, Debug)]
pub struct Selection(Arc<ObservedBinding>);

impl Selection {
    pub fn pair(&self) -> &Pair {
        &self.0.pair
    }
}

/// Binds selections and teardown quarantine to one backend.
pub struct Route<B> {
    backend: B,
    current: Option<Selection>,
    quarantined: bool,
}

impl<B: Backend> Route<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            current: None,
            quarantined: false,
        }
    }

    pub fn observe(&mut self) -> Result<Selection, Refusal> {
        if self.quarantined {
            return Err(Refusal::Quarantined);
        }
        let previous = self.current.take();
        let (epoch, mut inventory) = self.backend.snapshot().map_err(Refusal::Backend)?;
        // Enumeration order itself does not determine a WinMM binding.
        inventory.inputs.sort_by_key(|port| port.id);
        inventory.outputs.sort_by_key(|port| port.id);
        let pair = inventory.select()?;
        let snapshot = ObservedBinding {
            epoch,
            inventory,
            pair,
        };
        let selection = previous
            .filter(|old| *old.0 == snapshot)
            .unwrap_or_else(|| Selection(Arc::new(snapshot)));
        self.current = Some(selection.clone());
        Ok(selection)
    }

    fn recheck(&mut self, selected: &Selection) -> Result<(), Refusal> {
        let current = self.observe()?;
        if !Arc::ptr_eq(&current.0, &selected.0) {
            return Err(Refusal::ChangedBinding);
        }
        Ok(())
    }

    /// Candidate contract for a single bounded identity request with checked
    /// release.
    pub fn probe_identity(
        &mut self,
        selected: &Selection,
        policy: &dyn GatePolicy,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Identity, Refusal> {
        if !policy.allows(Operation::PodxtIdentity) {
            return Err(Refusal::GateClosed);
        }
        let deadline = Instant::now() + EXCHANGE_WINDOW;
        active(deadline, cancelled)?;
        self.recheck(selected)?;
        active(deadline, cancelled)?;
        let (mut input_attempted, mut output_attempted) = (false, false);
        let result = (|| {
            input_attempted = true;
            self.backend
                .open(Direction::Input, selected.pair().input_id, deadline)
                .map_err(Refusal::Backend)?;
            active(deadline, cancelled)?;
            self.recheck(selected)?;
            active(deadline, cancelled)?;
            output_attempted = true;
            self.backend
                .open(Direction::Output, selected.pair().output_id, deadline)
                .map_err(Refusal::Backend)?;
            active(deadline, cancelled)?;
            let window = ReceiveWindow(Arc::new(()));
            self.backend
                .start_input(&window, deadline)
                .map_err(Refusal::Backend)?;
            self.recheck(selected)?;
            active(deadline, cancelled)?;
            self.backend
                .submit_identity(&REQUEST, deadline)
                .map_err(Refusal::Backend)?;
            self.receive_identity(&window, deadline, cancelled)
        })();

        let failures = self.release(input_attempted, output_attempted);
        if !failures.is_empty() {
            self.current = None;
            self.quarantined = true;
            return Err(Refusal::ReleaseUnverified(failures));
        }
        // Revoke stale selections even when a timeout or cancellation had
        // already prevented the exchange from producing a reply.
        let binding = self.recheck(selected);
        let identity = result?;
        binding?;
        if cancelled() {
            return Err(Refusal::Cancelled);
        }
        Ok(identity)
    }

    fn receive_identity(
        &mut self,
        window: &ReceiveWindow,
        deadline: Instant,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Identity, Refusal> {
        let mut assembler = Assembler::default();
        let gap = Gap::default();
        loop {
            let input = match active(deadline, cancelled) {
                Ok(()) => self
                    .backend
                    .receive(deadline, cancelled)
                    .map_err(Refusal::Backend)?,
                Err(Refusal::TimedOut) => Input::Deadline,
                Err(other) => return Err(other),
            };
            if cancelled() {
                return Err(Refusal::Cancelled);
            }
            let bytes = match input {
                Input::Deadline => {
                    return Err(if assembler.partial_sysex().is_some() {
                        Refusal::PartialReply
                    } else {
                        Refusal::TimedOut
                    });
                }
                Input::Gap => return Err(Refusal::ReceiveGap),
                Input::LongData(source, bytes) if Arc::ptr_eq(&source.0, &window.0) => bytes,
                Input::LongData(..) => return Err(Refusal::ReceiveGap),
                Input::Cancelled => return Err(Refusal::Cancelled),
            };
            if Instant::now() >= deadline {
                return Err(Refusal::TimedOut);
            }
            let events = assembler
                .feed_observed(&bytes, Some(&gap))
                .map_err(|_| Refusal::ReceiveGap)?;
            if gap.0.get() {
                return Err(Refusal::ReceiveGap);
            }
            match events.as_slice() {
                [] => continue,
                [Event::Sysex(frame)] if assembler.partial_sysex().is_none() => {
                    return Identity::parse(frame)
                        .filter(|identity| {
                            identity.is_line6()
                                && identity.family == IDENTITY_FAMILY
                                && identity.member == PODXT_LIVE_MEMBER
                                && identity.version.iter().all(|digit| *digit <= 9)
                        })
                        .ok_or(Refusal::WrongIdentity);
                }
                _ => return Err(Refusal::WrongIdentity),
            }
        }
    }

    fn release(&mut self, input: bool, output: bool) -> Vec<ReleaseFailure> {
        use ReleaseStep::*;
        let mut failures = Vec::new();
        for (attempted, direction, steps) in [
            (
                input,
                Direction::Input,
                &[StopInput, Reset, ReturnBuffers, Unprepare, Close][..],
            ),
            (
                output,
                Direction::Output,
                &[Reset, ReturnBuffers, Unprepare, Close][..],
            ),
        ] {
            if !attempted {
                continue;
            }
            let deadline = Instant::now() + RELEASE_WINDOW;
            for &step in steps {
                let result = self.backend.release(direction, step, deadline);
                if let Err(detail) = result {
                    failures.push(ReleaseFailure {
                        direction,
                        step,
                        detail,
                    });
                    if step != StopInput {
                        break;
                    }
                    // Reset can still stop input and return ownership if
                    // the explicit stop failed.
                }
            }
        }
        failures
    }
}

fn active(deadline: Instant, cancelled: &dyn Fn() -> bool) -> Result<(), Refusal> {
    if cancelled() {
        Err(Refusal::Cancelled)
    } else if Instant::now() >= deadline {
        Err(Refusal::TimedOut)
    } else {
        Ok(())
    }
}

#[derive(Default)]
struct Gap(Cell<bool>);

impl ReceiveObserver for Gap {
    fn event(&self, _: &Event) {}

    fn gap(&self) {
        self.0.set(true);
    }
}

#[cfg(test)]
mod tests;
