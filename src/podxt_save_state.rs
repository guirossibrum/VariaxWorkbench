//! Shared PODxt save-observation state and UI-independent wake callback.

use line6_devices::family::podxt::FollowNotice;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::Instant,
};

#[derive(Default)]
pub struct SaveState {
    pub revision: u64,
    pub last_gap: u64,
    pub listener: Option<u64>,
    pub slots: BTreeMap<u16, u64>,
    pub follow: VecDeque<(Instant, FollowNotice)>,
    pub follow_wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl SaveState {
    pub fn observes(&self, window: u64) -> bool {
        self.listener == Some(window) && self.last_gap == window
    }

    pub fn gap(&mut self, window: u64) {
        if window == self.last_gap {
            self.revision += 1;
            self.last_gap = self.revision;
        }
    }
}
