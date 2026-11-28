//! Ownership bookkeeping shared by the native callbacks and offline tests.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::*};

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const RETURNED: u8 = 2;

pub(super) const INPUT_BUFFERS: usize = 4;

pub(super) struct Completions<const N: usize> {
    headers: [usize; N],
    handle: AtomicUsize,
    states: [AtomicU8; N],
    next: AtomicUsize,
    accepting: AtomicBool,
    gap: AtomicBool,
    closed: AtomicBool,
    active: AtomicUsize,
}

impl<const N: usize> Completions<N> {
    pub(super) fn new(headers: [usize; N]) -> Self {
        Self {
            headers,
            handle: AtomicUsize::new(0),
            states: std::array::from_fn(|_| AtomicU8::new(IDLE)),
            next: AtomicUsize::new(0),
            accepting: AtomicBool::new(false),
            gap: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            active: AtomicUsize::new(0),
        }
    }

    pub(super) fn bind(&self, handle: usize) {
        self.handle.store(handle, Release);
    }

    /// Publish ownership before handing the pointer to a call which may
    /// synchronously invoke the callback. Even a failed submission needs drain.
    pub(super) fn queue(&self, slot: usize) -> Result<(), String> {
        self.states[slot]
            .compare_exchange(IDLE, PENDING, AcqRel, Acquire)
            .map(|_| ())
            .map_err(|_| "WinMM header has already been submitted".into())
    }

    pub(super) fn arm(&self) {
        self.accepting.store(true, Release);
    }

    pub(super) fn callback(&self, handle: usize, event: Callback) {
        self.active.fetch_add(1, AcqRel);
        if handle == 0 || handle != self.handle.load(Acquire) {
            self.gap.store(true, Release);
        } else {
            self.handle_event(event);
        }
        self.active.fetch_sub(1, AcqRel);
    }

    fn handle_event(&self, event: Callback) {
        match event {
            Callback::Close => self.closed.store(true, Release),
            Callback::Gap => self.gap.store(true, Release),
            Callback::Return { header, invalid } => {
                if let Some(slot) = self.headers.iter().position(|&known| known == header) {
                    if invalid
                        || !self.accepting.load(Acquire)
                        || self.next.fetch_add(1, AcqRel) != slot
                    {
                        self.gap.store(true, Release);
                    }
                    // Publish the return last, after all validation. The
                    // consumer acquires this state before reading driver memory.
                    if self.states[slot]
                        .compare_exchange(PENDING, RETURNED, AcqRel, Acquire)
                        .is_err()
                    {
                        self.gap.store(true, Release);
                    }
                } else {
                    self.gap.store(true, Release);
                }
            }
        }
    }

    pub(super) fn gap(&self) -> bool {
        self.gap.load(Acquire)
    }

    pub(super) fn returned(&self, slot: usize) -> bool {
        self.states[slot].load(Acquire) == RETURNED
    }

    pub(super) fn drained(&self) -> bool {
        self.states
            .iter()
            .all(|state| state.load(Acquire) != PENDING)
            && self.active.load(Acquire) == 0
    }

    pub(super) fn close_seen(&self) -> bool {
        self.closed.load(Acquire) && self.active.load(Acquire) == 0
    }
}

pub(super) enum Callback {
    Close,
    Gap,
    Return { header: usize, invalid: bool },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound<const N: usize>(headers: [usize; N]) -> Completions<N> {
        let completions = Completions::new(headers);
        completions.bind(1);
        completions
    }

    fn done(header: usize) -> Callback {
        Callback::Return {
            header,
            invalid: false,
        }
    }

    #[test]
    fn synchronous_returns_are_owned_once_and_drain_before_close() {
        let completion = bound([11, 12]);
        completion.queue(0).unwrap();
        completion.queue(1).unwrap();
        completion.arm();
        assert!(!completion.drained());
        completion.callback(1, done(11));
        assert!(completion.returned(0));
        assert!(!completion.returned(1));
        assert!(!completion.drained());
        completion.callback(1, done(12));
        assert!(completion.drained());
        assert!(!completion.gap());
        assert!(completion.queue(0).is_err());
        assert!(!completion.close_seen());
        completion.callback(1, Callback::Close);
        assert!(completion.close_seen());
    }

    #[test]
    fn retired_context_cannot_return_current_header() {
        let old = bound([11]);
        let current = bound([22]);
        old.queue(0).unwrap();
        current.queue(0).unwrap();
        old.arm();
        current.arm();
        old.callback(1, done(11));
        assert!(!current.drained());
        current.callback(1, done(11));
        assert!(current.gap());
        assert!(!current.drained());
        current.callback(1, done(22));
        assert!(current.drained());
    }

    #[test]
    fn pre_submit_and_long_error_fail_ingress_but_return_ownership() {
        for invalid in [false, true] {
            let completion = bound([11]);
            completion.queue(0).unwrap();
            if invalid {
                completion.arm();
            }
            completion.callback(
                1,
                Callback::Return {
                    header: 11,
                    invalid,
                },
            );
            assert!(completion.gap());
            assert!(completion.drained());
        }
    }

    #[test]
    fn out_of_order_duplicate_and_unsolicited_callbacks_poison_ingress() {
        for headers in [[12, 11], [11, 11], [0, 11]] {
            let completion = bound([11, 12]);
            completion.queue(0).unwrap();
            completion.queue(1).unwrap();
            completion.arm();
            for header in headers {
                completion.callback(1, done(header));
            }
            assert!(completion.gap());
            assert_eq!(completion.drained(), headers.contains(&12));
        }
    }

    #[test]
    fn wrong_handle_cannot_return_or_close_the_current_context() {
        let completion = bound([11]);
        completion.queue(0).unwrap();
        completion.arm();
        completion.callback(2, done(11));
        completion.callback(2, Callback::Close);
        assert!(completion.gap());
        assert!(!completion.drained());
        assert!(!completion.close_seen());
    }

    #[test]
    fn callback_without_a_buffer_never_returns_one() {
        let completion = bound([11; INPUT_BUFFERS]);
        completion.queue(0).unwrap();
        completion.callback(1, Callback::Gap);
        assert!(completion.gap());
        assert!(!completion.drained());
    }
}
