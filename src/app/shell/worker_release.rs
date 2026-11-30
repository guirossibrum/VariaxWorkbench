//! Keep ownership of stopped device workers after their editor is gone.

use std::{cell::RefCell, thread::JoinHandle};

pub(super) trait ClosingWorker {
    fn is_finished(&self) -> bool;
    fn join(self: Box<Self>);
}

impl<T: 'static> ClosingWorker for JoinHandle<T> {
    fn is_finished(&self) -> bool {
        JoinHandle::is_finished(self)
    }

    fn join(self: Box<Self>) {
        let _ = JoinHandle::join(*self);
    }
}

// The editors, shell and native event loop all run on the same thread.
thread_local! {
    static CLOSING: RefCell<Vec<Box<dyn ClosingWorker>>> = const { RefCell::new(Vec::new()) };
}

// Call after signalling stop. The worker still owns its transport and lease
// until its existing release path has run.
pub(super) fn defer(worker: impl ClosingWorker + 'static) {
    CLOSING.with_borrow_mut(|closing| closing.push(Box::new(worker)));
}

pub(super) fn collect_finished() {
    CLOSING.with_borrow_mut(|closing| {
        let mut index = 0;
        while index < closing.len() {
            if closing[index].is_finished() {
                closing.swap_remove(index).join();
            } else {
                index += 1;
            }
        }
    });
}

// The native UI is gone by this point. Wait for release before returning to
// the launcher, while its session log is still alive.
pub(super) fn wait_after_event_loop() {
    for worker in CLOSING.take() {
        worker.join();
    }
}
