//! Attachment-scoped deadline and result mailbox for the ordered Linux listener.
use super::{Guitar, Outcome};
use std::{sync::Mutex, time::Instant};

#[derive(Default)]
pub(in crate::editor) struct LinuxGuitarWatch(Mutex<State>);

#[derive(Default)]
struct State {
    deadline: Option<Instant>,
    revision: u64,
    #[cfg(any(test, all(feature = "usb", target_os = "linux")))]
    running: bool,
    completed: Option<Outcome>,
}

impl LinuxGuitarWatch {
    pub(super) fn schedule(&self, deadline: Option<Instant>) {
        self.0.lock().expect("Variax watcher").deadline = deadline;
    }

    pub(super) fn advance_deadline(&self, deadline: Instant) {
        let mut state = self.0.lock().expect("Variax watcher");
        if let Some(previous) = &mut state.deadline {
            *previous = (*previous).min(deadline);
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.0.lock().expect("Variax watcher").deadline
    }

    pub(super) fn invalidate(&self) {
        let mut state = self.0.lock().expect("Variax watcher");
        state.revision += 1;
        state.completed = state.completed.take().filter(needs_cleanup);
    }

    pub(super) fn take_completed(&self) -> Option<Outcome> {
        let mut state = self.0.lock().expect("Variax watcher");
        let result = state.completed.take()?;
        state.deadline = None;
        Some(result)
    }

    /// Use the listener's existing rig lease. The caller keeps observing
    /// and validating the ordered MIDI stream around this checked exchange.
    #[cfg(any(test, all(feature = "usb", target_os = "linux")))]
    pub(in crate::editor) fn poll(
        &self,
        now: Instant,
        identify: impl FnOnce() -> Outcome,
    ) -> Result<bool, String> {
        let revision = {
            let mut state = self.0.lock().expect("Variax watcher");
            if state.deadline.is_none_or(|deadline| now < deadline)
                || state.running
                || state.completed.is_some()
            {
                return Ok(false);
            }
            state.running = true;
            state.revision
        };
        let outcome = identify();
        let healthy = matches!(
            &outcome,
            Outcome::Deferred
                | Outcome::OtherProcessBusy
                | Outcome::Finished {
                    guitar: Guitar::Verified(_) | Guitar::Silent,
                    ..
                }
        );
        let mut state = self.0.lock().expect("Variax watcher");
        state.running = false;
        if state.revision == revision || needs_cleanup(&outcome) {
            state.completed = Some(outcome);
        }
        if state.revision != revision || !healthy {
            return Err("Variax watcher could not confirm its attachment and release.".into());
        }
        Ok(true)
    }
}

pub(super) fn needs_cleanup(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Finished {
            guitar: Guitar::CleanupFailed | Guitar::DriverUnbound(_),
            ..
        }
    )
}
