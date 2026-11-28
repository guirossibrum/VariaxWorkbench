//! Serialize interface 1 work under the exact ordered receiver's rig lease.
use super::{AttachmentKey, DeviceKey, notice::Notice};
use line6_devices::device_lock::DeviceLock;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::editor) enum Operation {
    Identity,
    Follow,
    Sweep,
}

/// An operation reports checked-release failure separately from its result.
pub(in crate::editor) struct Completed<T> {
    pub result: T,
    pub cleanup_failed: bool,
}

type Run = Box<dyn FnOnce(&DeviceLock, &AtomicBool, &dyn Fn() -> bool) -> bool + Send>;

struct Job {
    operation: Operation,
    guitar: Option<DeviceKey>,
    stop: Arc<AtomicBool>,
    run: Run,
}

struct Active {
    operation: Operation,
    guitar: Option<DeviceKey>,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    parent: Option<AttachmentKey>,
    guitar: Option<DeviceKey>,
    invalidated: Option<DeviceKey>,
    stopping: bool,
    failed: bool,
    active: Option<Active>,
    queue: VecDeque<Job>,
}

#[derive(Debug, Default)]
pub(in crate::editor) struct Dispatch {
    state: Mutex<State>,
    changed: Condvar,
    #[cfg(test)]
    fixture_input: Mutex<VecDeque<Vec<u8>>>,
    #[cfg(test)]
    fixture_output: Mutex<Vec<Vec<u8>>>,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VariaxCompanion")
            .field("parent", &self.parent)
            .field("guitar", &self.guitar)
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

impl Dispatch {
    /// Register only the detector's current, verified linked generation.
    pub(super) fn register(&self, guitar: Option<DeviceKey>) {
        let mut state = self.state.lock().expect("Variax companion");
        if state.guitar == guitar || guitar.is_some() && state.invalidated == guitar {
            return;
        }
        Self::replace_guitar(&mut state, guitar);
        self.changed.notify_all();
    }

    fn replace_guitar(state: &mut State, guitar: Option<DeviceKey>) {
        state.guitar = guitar.clone();
        state
            .queue
            .retain(|job| job.guitar.is_none() || job.guitar == guitar);
        if let Some(active) = &state.active
            && active.guitar.is_some()
            && active.guitar != guitar
        {
            active.stop.store(true, Ordering::Release);
        }
    }

    /// Revoke the interface-1 generation before the GUI sees the notice.
    pub(in crate::editor) fn observe_presence(&self, notice: Notice) {
        let mut state = self.state.lock().expect("Variax companion");
        match notice {
            Notice::Disconnected => {
                if state.guitar.is_some() {
                    state.invalidated = state.guitar.clone();
                    Self::replace_guitar(&mut state, None);
                }
                Self::cancel_identity_inner(&mut state);
            }
            Notice::Connected if state.guitar.is_none() => Self::cancel_identity_inner(&mut state),
            _ => {}
        }
        self.changed.notify_all();
    }

    pub(in crate::editor) fn is_current(&self, guitar: &DeviceKey) -> bool {
        let state = self.state.lock().expect("Variax companion");
        !state.failed && state.guitar.as_ref() == Some(guitar)
    }

    pub(super) fn cancel_identity(&self) {
        let mut state = self.state.lock().expect("Variax companion");
        Self::cancel_identity_inner(&mut state);
    }

    fn cancel_identity_inner(state: &mut State) {
        state
            .queue
            .retain(|job| job.operation != Operation::Identity);
        if let Some(active) = &state.active
            && active.operation == Operation::Identity
        {
            active.stop.store(true, Ordering::Release);
        }
    }

    pub(in crate::editor) fn stop(&self) {
        let mut state = self.state.lock().expect("Variax companion");
        state.stopping = true;
        state.queue.clear();
        if let Some(active) = &state.active {
            active.stop.store(true, Ordering::Release);
        }
        self.changed.notify_all();
    }

    pub(in crate::editor) fn owns(&self, parent: &AttachmentKey) -> bool {
        self.state.lock().expect("Variax companion").parent.as_ref() == Some(parent)
    }

    /// None means no operation was accepted. A disconnected reply means an
    /// accepted request was revoked before starting and must not be replayed.
    pub(in crate::editor) fn submit<T: Send + 'static>(
        &self,
        parent: &AttachmentKey,
        guitar: Option<&DeviceKey>,
        operation: Operation,
        stop: Arc<AtomicBool>,
        run: impl FnOnce(&DeviceLock, &AtomicBool, &dyn Fn() -> bool) -> Completed<T> + Send + 'static,
    ) -> Result<Option<Receiver<T>>, String> {
        let mut state = self.state.lock().expect("Variax companion");
        if state.failed {
            return Err("Variax interface release failed. Reconnect PODxt Live USB.".into());
        }
        if let Some(guitar) = guitar
            && (state.guitar.as_ref() != Some(guitar) || &guitar.attachment != parent)
        {
            return Err("The verified guitar attachment changed.".into());
        }
        if state.parent.as_ref() != Some(parent) || state.stopping {
            return Ok(None);
        }
        let active = state.active.as_ref();
        if operation == Operation::Identity && (active.is_some() || !state.queue.is_empty())
            || active.is_some_and(|job| job.operation == operation)
            || state.queue.iter().any(|job| job.operation == operation)
        {
            return Ok(None);
        }
        if operation == Operation::Sweep
            && let Some(active) = active
            && active.operation == Operation::Follow
        {
            active.stop.store(true, Ordering::Release);
        }
        let (send, receive) = mpsc::channel();
        let job = Job {
            operation,
            guitar: guitar.cloned(),
            stop,
            run: Box::new(move |rig, stop, cancelled| {
                let completed = run(rig, stop, cancelled);
                let _ = send.send(completed.result);
                completed.cleanup_failed
            }),
        };
        if operation == Operation::Sweep {
            state.queue.push_front(job);
        } else {
            state.queue.push_back(job);
        }
        self.changed.notify_all();
        Ok(Some(receive))
    }

    #[cfg(test)]
    pub(in crate::editor) fn fixture_packet(&self, packet: Vec<u8>) {
        self.fixture_input.lock().unwrap().push_back(packet);
    }

    #[cfg(test)]
    pub(in crate::editor) fn fixture_read(&self) -> Option<Vec<u8>> {
        self.fixture_input.lock().unwrap().pop_front()
    }

    #[cfg(test)]
    pub(in crate::editor) fn fixture_write(&self, packet: &[u8]) {
        self.fixture_output.lock().unwrap().push(packet.to_vec());
    }

    #[cfg(test)]
    pub(in crate::editor) fn fixture_writes(&self) -> Vec<Vec<u8>> {
        self.fixture_output.lock().unwrap().clone()
    }

    pub(in crate::editor) fn serve(
        &self,
        parent: &AttachmentKey,
        rig: &DeviceLock,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut state = self.state.lock().expect("Variax companion");
        if cancelled() {
            return Ok(());
        }
        if state.failed || state.parent.is_some() {
            return Err("Variax companion is unavailable on this attachment.".into());
        }
        state.parent = Some(parent.clone());
        state.stopping = false;
        self.changed.notify_all();
        while !state.stopping && !cancelled() {
            let Some(job) = state.queue.pop_front() else {
                state = self
                    .changed
                    .wait_timeout(state, Duration::from_millis(20))
                    .expect("Variax companion")
                    .0;
                continue;
            };
            if job.stop.load(Ordering::Acquire)
                || job
                    .guitar
                    .as_ref()
                    .is_some_and(|key| state.guitar.as_ref() != Some(key))
            {
                continue;
            }
            state.active = Some(Active {
                operation: job.operation,
                guitar: job.guitar,
                stop: Arc::clone(&job.stop),
            });
            drop(state);
            let should_stop = || job.stop.load(Ordering::Acquire) || cancelled();
            let failed = (job.run)(rig, &job.stop, &should_stop);
            state = self.state.lock().expect("Variax companion");
            state.active = None;
            if failed {
                state.failed = true;
                break;
            }
        }
        state.queue.clear();
        state.parent = None;
        state.stopping = true;
        if state.failed {
            Err("Variax interface checked release failed.".into())
        } else {
            Ok(())
        }
    }
}
