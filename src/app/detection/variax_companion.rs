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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use line6_devices::device_lock::FollowDeviceLock;

    struct StopOnDrop<'a>(&'a Dispatch);

    impl Drop for StopOnDrop<'_> {
        fn drop(&mut self) {
            self.0.stop();
        }
    }

    #[test]
    fn companion_serializes_modes_and_rejects_revoked_generations_and_failed_release() {
        const CHILD: &str = "VARIAX_TEST_COMPANION_CHILD";
        const WAIT: Duration = Duration::from_secs(5);
        if std::env::var_os(CHILD).is_none() {
            let runtime = tempfile::tempdir().unwrap();
            let (_, module) = module_path!().split_once("::").unwrap();
            let exact = format!(
                "{module}::companion_serializes_modes_and_rejects_revoked_generations_and_failed_release"
            );
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &exact])
                .env(CHILD, runtime.path())
                .env("XDG_RUNTIME_DIR", runtime.path())
                .output()
                .unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
            return;
        }
        assert_eq!(std::env::var_os(CHILD), std::env::var_os("XDG_RUNTIME_DIR"));

        let lease = FollowDeviceLock::acquire_passive().unwrap();
        let parent = AttachmentKey {
            path: "fake-port".into(),
            address: Some(10),
            generation: 1,
            registry_id: None,
        };
        let guitar = DeviceKey {
            attachment: parent.clone(),
            family_id: "variax",
            linked_generation: Some(2),
        };
        let companion = Dispatch::default();
        companion.register(Some(guitar.clone()));
        std::thread::scope(|scope| {
            let _stop = StopOnDrop(&companion);
            let runner = scope.spawn(|| companion.serve(&parent, lease.rig(), &|| false));
            let deadline = std::time::Instant::now() + WAIT;
            while !companion.owns(&parent) {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            let (ready, started) = mpsc::channel();
            let follow_released = Arc::new(AtomicBool::new(false));
            let mark_released = Arc::clone(&follow_released);
            let follow = companion
                .submit(
                    &parent,
                    Some(&guitar),
                    Operation::Follow,
                    Arc::default(),
                    move |_, _, stop| {
                        ready.send(()).unwrap();
                        while !stop() {
                            std::thread::yield_now();
                        }
                        mark_released.store(true, Ordering::Release);
                        Completed {
                            result: (),
                            cleanup_failed: false,
                        }
                    },
                )
                .unwrap()
                .unwrap();
            started.recv_timeout(WAIT).unwrap();

            let identity = companion
                .submit(
                    &parent,
                    None,
                    Operation::Identity,
                    Arc::default(),
                    |_, _, _| -> Completed<()> {
                        panic!("identity must leave active Follow alone")
                    },
                )
                .unwrap();
            assert!(identity.is_none());

            let sweep = companion
                .submit(
                    &parent,
                    Some(&guitar),
                    Operation::Sweep,
                    Arc::default(),
                    move |_, _, _| {
                        assert!(follow_released.load(Ordering::Acquire));
                        Completed {
                            result: (),
                            cleanup_failed: false,
                        }
                    },
                )
                .unwrap()
                .unwrap();
            follow.recv_timeout(WAIT).unwrap();
            sweep.recv_timeout(WAIT).unwrap();

            companion.observe_presence(Notice::Disconnected);
            companion.register(Some(guitar.clone()));
            assert!(!companion.is_current(&guitar));
            assert!(
                companion
                    .submit(
                        &parent,
                        Some(&guitar),
                        Operation::Follow,
                        Arc::default(),
                        |_, _, _| -> Completed<()> { panic!("revoked key is inadmissible") }
                    )
                    .is_err()
            );

            let returning = DeviceKey {
                linked_generation: Some(3),
                ..guitar
            };
            companion.register(Some(returning.clone()));
            let failure = companion
                .submit(
                    &parent,
                    Some(&returning),
                    Operation::Sweep,
                    Arc::default(),
                    |_, _, _| Completed {
                        result: (),
                        cleanup_failed: true,
                    },
                )
                .unwrap()
                .unwrap();
            failure.recv_timeout(WAIT).unwrap();
            assert!(runner.join().unwrap().is_err());
            assert!(
                companion
                    .submit(
                        &parent,
                        Some(&returning),
                        Operation::Follow,
                        Arc::default(),
                        |_, _, _| -> Completed<()> {
                            panic!("failed cleanup quarantines this attachment")
                        }
                    )
                    .is_err()
            );
        });
    }
}
