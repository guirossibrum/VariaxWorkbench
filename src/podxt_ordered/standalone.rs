//! Attachment-scoped save observation for callers without a desktop panel.

use super::DispatchFor;
use crate::podxt_save_state::{SaveListener, SaveOwner, SaveState};
use crate::session_log::Operation;
use std::sync::{Arc, Mutex, atomic::AtomicBool};

/// Holds one caller's ordered ingress and the observation window on its route.
pub struct StandaloneIngress {
    state: Mutex<SaveState>,
    trace: Operation,
    pub ordered: DispatchFor<Self>,
    pub pending_reply: AtomicBool,
}

impl StandaloneIngress {
    pub fn new(trace: Operation) -> Self {
        Self {
            state: Mutex::default(),
            trace,
            ordered: DispatchFor::default(),
            pending_reply: AtomicBool::new(false),
        }
    }

    pub fn begin(self: &Arc<Self>) -> SaveListener<Self> {
        SaveListener::begin(Arc::clone(self))
    }

    /// Revoke observation and all outstanding channel-generation offers.
    pub fn interrupt(&self) {
        {
            let mut state = self.state.lock().expect("PODxt save ingress");
            state.follow.clear();
            if let Some(window) = state.listener.take() {
                state.gap(window);
            }
        }
        self.ordered.clear();
    }
}

impl SaveOwner for StandaloneIngress {
    fn save_state(&self) -> &Mutex<SaveState> {
        &self.state
    }
    fn save_trace(&self) -> Operation {
        self.trace.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::Endpoint;

    #[test]
    fn replacement_and_interrupt_revoke_only_their_observation_window() {
        let ingress = Arc::new(StandaloneIngress::new(Operation::begin(Endpoint::Podxt)));
        let old = ingress.begin();
        assert!(old.is_current());
        let current = ingress.begin();
        assert!(!old.is_current());
        drop(old);
        assert!(current.covers_stream());
        ingress.interrupt();
        assert!(!current.covers_stream());
        assert!(!current.is_current());
    }
}
