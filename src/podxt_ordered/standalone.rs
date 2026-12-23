//! Attachment-scoped save observation for callers without a desktop panel.

use super::{DispatchFor, ReceiverFor};
use crate::attachment_key::AttachmentKey;
use crate::podxt_save_state::{SaveListener, SaveOwner, SaveState};
use crate::session_log::Operation;
use line6_devices::session::Link;
use std::sync::{Arc, Mutex, atomic::AtomicBool};

/// Native callbacks for one owned retained link and its rig lease.
pub struct RetainedLifecycle<Cancel, Yield, Verify, Finish> {
    pub cancelled: Cancel,
    pub yield_requested: Yield,
    pub revalidate: Verify,
    pub finish: Finish,
}

/// Holds one caller's ordered ingress and the observation window on its route.
pub struct StandaloneIngress {
    state: Mutex<SaveState>,
    trace: Operation,
    pub ordered: DispatchFor<Self>,
    pub pending_reply: AtomicBool,
}

impl StandaloneIngress {
    pub fn new(trace: Operation) -> Self {
        let state = SaveState {
            follow_wake: Some(Arc::new(|| {})),
            ..SaveState::default()
        };
        Self {
            state: Mutex::new(state),
            trace,
            ordered: DispatchFor::default(),
            pending_reply: AtomicBool::new(false),
        }
    }

    /// Drain notices observed by this retained route in arrival order.
    pub fn take_follow(
        &self,
    ) -> std::collections::VecDeque<(
        std::time::Instant,
        line6_devices::family::podxt::FollowNotice,
    )> {
        std::mem::take(&mut self.state.lock().expect("PODxt save ingress").follow)
    }

    pub fn follows_stream(&self) -> bool {
        let state = self.state.lock().expect("PODxt save ingress");
        state.listener.is_some_and(|window| state.observes(window))
    }

    pub fn begin(self: &Arc<Self>) -> SaveListener<Self> {
        SaveListener::begin(Arc::clone(self))
    }

    /// Verify and read on the owned link before offering it to any other work.
    /// The native caller retains its rig lease and supplies its checked close.
    pub fn run_verified_live<L, Cancel, Yield, Verify, Finish>(
        self: &Arc<Self>,
        attachment: &AttachmentKey,
        link: L,
        lifecycle: RetainedLifecycle<Cancel, Yield, Verify, Finish>,
        ready: impl FnOnce(
            line6_devices::family::podxt::EditorBuffer,
            Option<super::ChannelGeneration>,
        ) -> Result<(), String>,
    ) -> Result<(), String>
    where
        L: Link,
        Cancel: Fn() -> bool,
        Yield: Fn() -> bool,
        Verify: Fn() -> Result<(), String>,
        Finish: FnOnce(L) -> Result<(), String>,
    {
        use crate::hardware_gates::{Gate, PodxtEditorRead, run_if_unlocked};
        use line6_devices::{family::podxt, session::Quiet};
        use std::sync::atomic::Ordering;

        let RetainedLifecycle {
            cancelled,
            yield_requested,
            revalidate,
            finish,
        } = lifecycle;
        let saves = self.begin();
        let receiver = ReceiverFor {
            attachment,
            dispatch: &self.ordered,
            saves: &saves,
            pending_reply: &self.pending_reply,
        };
        let initial_buffer = std::cell::RefCell::new(None);
        let mut ready = Some(ready);
        let mut initial = |session: &mut line6_devices::session::Session<'_, &mut dyn Link>| {
            if self.pending_reply.load(Ordering::Acquire) {
                return Err(
                    "An earlier PODxt reply may still be pending. Reconnect the PODxt Live.".into(),
                );
            }
            run_if_unlocked(Gate::CurrentSettingsRead, || {
                revalidate()?;
                let mut trace = self.trace.clone();
                let proof = session.exchange(&super::ReceiverIdentity, &mut Quiet, |session| {
                    podxt::verify_editor_identity(session, attachment.clone(), || {
                        cancelled() || yield_requested()
                    })
                })?;
                let generation = self.ordered.capture_owner_generation(attachment);
                let mut outstanding = false;
                let buffer = session.exchange(&PodxtEditorRead, &mut trace, |session| {
                    podxt::get_editor_buffer_after_identity(
                        session,
                        attachment,
                        &proof,
                        || cancelled() || yield_requested(),
                        &mut outstanding,
                    )
                });
                if outstanding {
                    self.pending_reply.store(true, Ordering::Release);
                }
                let buffer = buffer?;
                revalidate()?;
                *initial_buffer.borrow_mut() = Some((buffer, generation));
                Ok(())
            })
        };
        let mut publish = || {
            let (buffer, generation) = initial_buffer
                .borrow_mut()
                .take()
                .expect("successful initial hook supplies a buffer");
            let generation = (generation == self.ordered.capture_owner_generation(attachment))
                .then_some(generation);
            ready.take().expect("initial readiness runs once")(buffer, generation)
        };
        receiver.run_unaccompanied_with_ready(
            link,
            &cancelled,
            &yield_requested,
            &revalidate,
            |link| {
                let start = std::time::Instant::now();
                let release = finish(link);
                self.trace.checked_release(release.is_ok(), start.elapsed());
                if release.is_err() {
                    self.pending_reply.store(true, Ordering::Release);
                }
                release
            },
            Some((&mut initial, Some(&mut publish))),
        )
    }

    /// Drive an already-open exact link under its caller-owned rig lease.
    /// The supplied finalizer is the native adapter's checked close; receiver
    /// completion is published only after that finalizer returns.
    pub fn run_retained<L: Link>(
        self: &Arc<Self>,
        identity: (
            &AttachmentKey,
            &line6_devices::family::podxt::VerifiedEditorIdentity,
        ),
        link: L,
        cancelled: impl Fn() -> bool,
        yield_requested: impl Fn() -> bool,
        revalidate: impl Fn() -> Result<(), String>,
        finish: impl FnOnce(L) -> Result<(), String>,
    ) -> Result<(), String> {
        let (attachment, proof) = identity;
        if !proof.is_for(attachment) {
            let start = std::time::Instant::now();
            let result = finish(link);
            self.trace.checked_release(result.is_ok(), start.elapsed());
            if let Err(error) = result {
                self.pending_reply
                    .store(true, std::sync::atomic::Ordering::Release);
                return Err(format!(
                    "The PODxt attachment changed after identity verification. Checked release failed: {error}"
                ));
            }
            return Err("The PODxt attachment changed after identity verification.".into());
        }
        let saves = self.begin();
        let receiver = ReceiverFor {
            attachment,
            dispatch: &self.ordered,
            saves: &saves,
            pending_reply: &self.pending_reply,
        };
        receiver.run_unaccompanied(link, cancelled, yield_requested, revalidate, |link| {
            let start = std::time::Instant::now();
            let result = finish(link);
            self.trace.checked_release(result.is_ok(), start.elapsed());
            result
        })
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

    fn verified(
        attachment: &AttachmentKey,
    ) -> line6_devices::family::podxt::VerifiedEditorIdentity {
        use line6_devices::{
            gate::{GatePolicy, Operation as GateOperation},
            session::{Link, Path, Quiet, Session},
        };
        use std::time::Duration;
        struct Policy;
        impl GatePolicy for Policy {
            fn allows(&self, _: GateOperation) -> bool {
                true
            }
        }
        struct IdentityWire {
            pending: bool,
            now: Duration,
        }
        impl Link for IdentityWire {
            fn path(&self) -> Path {
                Path::PodxtMidi
            }
            fn write(&mut self, _: &[u8]) -> Result<(), String> {
                self.pending = true;
                Ok(())
            }
            fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
                self.now += wait;
                Ok(std::mem::take(&mut self.pending).then(crate::identity_stage::bridge_reply))
            }
            fn elapsed(&self) -> Duration {
                self.now
            }
            fn pause(&mut self, wait: Duration) {
                self.now += wait;
            }
        }
        let mut quiet = Quiet;
        let mut session = Session::new(
            IdentityWire {
                pending: false,
                now: Duration::ZERO,
            },
            &Policy,
            &mut quiet,
        );
        line6_devices::family::podxt::verify_editor_identity(
            &mut session,
            attachment.clone(),
            || false,
        )
        .unwrap()
    }

    #[test]
    fn live_start_reads_once_before_offering_and_uses_one_checked_link() {
        live_start(false);
    }

    #[test]
    fn live_start_drops_direct_binding_when_control_changes_during_read() {
        live_start(true);
    }

    fn live_start(inject_notice: bool) {
        use crate::hardware_gates::PodxtEditorWrite;
        use crate::podxt_ordered::AfterExchange;
        use line6_devices::{
            family::podxt::{Control, Global, PodxtRequest, Value},
            session::{Link, Path, Request},
        };
        use std::collections::VecDeque;
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc,
        };
        use std::time::{Duration, Instant};

        struct Scripted {
            steps: VecDeque<(Vec<u8>, Option<Vec<u8>>)>,
            reply: Option<Vec<u8>>,
            writes: Vec<Vec<u8>>,
            now: Duration,
            inject_notice: bool,
        }
        impl Link for Scripted {
            fn path(&self) -> Path {
                Path::PodxtMidi
            }
            fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
                let (expected, reply) = self.steps.pop_front().expect("unexpected message");
                assert_eq!(bytes, expected);
                self.writes.push(bytes.to_vec());
                self.reply = reply;
                Ok(())
            }
            fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
                self.now += wait;
                if self.inject_notice && self.steps.len() == 3 && self.reply.is_some() {
                    self.inject_notice = false;
                    return Ok(Some(vec![0xb0, 7, 64]));
                }
                if self.reply.is_none() {
                    std::thread::sleep(wait.min(Duration::from_millis(1)));
                }
                Ok(self.reply.take())
            }
            fn check_receive_continuity(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn elapsed(&self) -> Duration {
                self.now
            }
            fn pause(&mut self, wait: Duration) {
                self.now += wait;
            }
        }
        let channel = vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7];
        let mut dump = vec![0; 168];
        dump[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
        dump[167] = 0xf7;
        let expected = vec![
            (
                PodxtRequest::Identity.bytes(),
                Some(crate::identity_stage::bridge_reply()),
            ),
            (
                PodxtRequest::QueryGlobal(Global::CurrentChannel).bytes(),
                Some(channel.clone()),
            ),
            (PodxtRequest::EditBuffer.bytes(), Some(dump)),
            (
                PodxtRequest::InstalledPacks.bytes(),
                Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 4, 0xf7]),
            ),
            (
                PodxtRequest::QueryGlobal(Global::CurrentChannel).bytes(),
                Some(channel),
            ),
            (
                PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
                None,
            ),
        ];
        let expected_writes: Vec<_> = expected
            .iter()
            .map(|(request, _)| request.clone())
            .collect();
        let ingress = Arc::new(StandaloneIngress::new(Operation::begin(Endpoint::Podxt)));
        let attachment = AttachmentKey {
            path: "fake".into(),
            address: Some(1),
            generation: 1,
            registry_id: None,
            standalone_variax: false,
            routes: Default::default(),
        };
        let closed = Arc::new(AtomicBool::new(false));
        let (ready, wait_ready) = mpsc::channel();
        let (finished, wait_finished) = mpsc::channel();
        let worker = std::thread::spawn({
            let ingress = Arc::clone(&ingress);
            let attachment = attachment.clone();
            let closed = Arc::clone(&closed);
            move || {
                let ready_ingress = Arc::clone(&ingress);
                let ready_key = attachment.clone();
                ingress.run_verified_live(
                    &attachment,
                    Scripted {
                        steps: expected.into(),
                        reply: None,
                        writes: Vec::new(),
                        now: Duration::ZERO,
                        inject_notice,
                    },
                    RetainedLifecycle {
                        cancelled: || false,
                        yield_requested: || false,
                        revalidate: || Ok(()),
                        finish: move |link: Scripted| {
                            assert!(link.steps.is_empty());
                            closed.store(true, Ordering::Release);
                            finished.send(link.writes).unwrap();
                            Ok(())
                        },
                    },
                    move |buffer, generation| {
                        assert!(ready_ingress.ordered.ready(&ready_key));
                        assert_eq!(buffer.channel.index(), 17);
                        assert_eq!(generation.is_none(), inject_notice);
                        let notices = ready_ingress.take_follow();
                        if inject_notice {
                            assert!(notices.iter().any(|(_, notice)| matches!(
                                notice,
                                line6_devices::family::podxt::FollowNotice::Controller(7, 64)
                            )));
                        } else {
                            assert!(notices.is_empty());
                        }
                        ready.send(generation).unwrap();
                        Ok(())
                    },
                )
            }
        });
        let generation = wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ingress.ordered.ready(&attachment) {
            assert!(Instant::now() < deadline, "receiver was not offered");
            std::thread::yield_now();
        }
        let operation = |session: &mut line6_devices::session::Session<'_, &mut dyn Link>,
                         _: &SaveListener<StandaloneIngress>| {
            session.send(PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()))?;
            Ok(AfterExchange::Release(()))
        };
        let ticket = if let Some(generation) = generation {
            ingress
                .ordered
                .submit_guarded_retained(generation, PodxtEditorWrite, None, operation)
        } else {
            ingress.ordered.submit_retained_nonblocking(
                &attachment,
                PodxtEditorWrite,
                None,
                operation,
            )
        }
        .expect("receiver offered");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match ticket.try_result() {
                Err(mpsc::TryRecvError::Empty) => {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
                result => {
                    assert_eq!(result.unwrap(), Some(Ok(())));
                    break;
                }
            }
        }
        assert!(closed.load(Ordering::Acquire));
        assert_eq!(
            wait_finished.recv_timeout(Duration::from_secs(5)).unwrap(),
            expected_writes
        );
        assert_eq!(worker.join().unwrap(), Ok(()));
    }

    #[test]
    fn stale_identity_never_offers_a_receiver() {
        use line6_devices::session::{Link, Path};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;
        struct NoIo;
        impl Link for NoIo {
            fn path(&self) -> Path {
                Path::PodxtMidi
            }
            fn write(&mut self, _: &[u8]) -> Result<(), String> {
                panic!("stale proof must not write")
            }
            fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                panic!("stale proof must not read")
            }
            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }
            fn pause(&mut self, _: Duration) {
                panic!("stale proof must not wait")
            }
        }
        let ingress = Arc::new(StandaloneIngress::new(Operation::begin(Endpoint::Podxt)));
        let original = AttachmentKey {
            path: "fake".into(),
            address: Some(1),
            generation: 1,
            registry_id: None,
            standalone_variax: false,
            routes: Default::default(),
        };
        assert!(!ingress.ordered.ready(&original));
        let proof = verified(&original);
        assert!(!ingress.ordered.ready(&original));
        let replacement = AttachmentKey {
            generation: 2,
            ..original.clone()
        };
        let closes = AtomicUsize::new(0);
        let error = ingress
            .run_retained(
                (&replacement, &proof),
                NoIo,
                || false,
                || false,
                || Ok(()),
                |_| {
                    closes.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                },
            )
            .unwrap_err();
        assert!(error.contains("attachment changed"));
        assert_eq!(closes.load(Ordering::SeqCst), 1);
        assert!(!ingress.ordered.ready(&replacement));
    }

    #[test]
    fn pre_cancelled_retained_route_reports_failed_close() {
        use line6_devices::session::{Link, Path};
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        struct NoIo;
        impl Link for NoIo {
            fn path(&self) -> Path {
                Path::PodxtMidi
            }
            fn write(&mut self, _: &[u8]) -> Result<(), String> {
                panic!("no device writes")
            }
            fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
                panic!("cancelled before reads")
            }
            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }
            fn pause(&mut self, _: Duration) {
                panic!("no device waits")
            }
        }
        let ingress = Arc::new(StandaloneIngress::new(Operation::begin(Endpoint::Podxt)));
        let attachment = AttachmentKey {
            path: "fake".into(),
            address: Some(1),
            generation: 1,
            registry_id: None,
            standalone_variax: false,
            routes: Default::default(),
        };
        let proof = verified(&attachment);
        let closes = AtomicUsize::new(0);
        let result = ingress.run_retained(
            (&attachment, &proof),
            NoIo,
            || true,
            || false,
            || Ok(()),
            |_| {
                closes.fetch_add(1, Ordering::SeqCst);
                Err("checked release failed".into())
            },
        );
        assert_eq!(result, Err("checked release failed".into()));
        assert_eq!(closes.load(Ordering::SeqCst), 1);
        assert!(ingress.pending_reply.load(Ordering::Acquire));
        assert!(!ingress.ordered.ready(&attachment));
    }

    #[test]
    fn retained_work_completes_only_after_the_checked_close() {
        use crate::podxt_ordered::AfterExchange;
        use line6_devices::{
            gate::{GatePolicy, Operation as GateOperation},
            session::{Link, Path},
        };
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        struct Policy;
        impl GatePolicy for Policy {
            fn allows(&self, _: GateOperation) -> bool {
                true
            }
        }
        struct Idle(Option<mpsc::Sender<()>>);
        impl Link for Idle {
            fn path(&self) -> Path {
                Path::PodxtMidi
            }
            fn write(&mut self, _: &[u8]) -> Result<(), String> {
                panic!("no device writes")
            }
            fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
                if let Some(ready) = self.0.take() {
                    ready.send(()).unwrap();
                }
                std::thread::sleep(wait);
                Ok(None)
            }
            fn check_receive_continuity(&mut self) -> Result<(), String> {
                Ok(())
            }
            fn elapsed(&self) -> Duration {
                Duration::ZERO
            }
            fn pause(&mut self, _: Duration) {
                panic!("no device waits")
            }
        }
        let ingress = Arc::new(StandaloneIngress::new(Operation::begin(Endpoint::Podxt)));
        let attachment = AttachmentKey {
            path: "fake".into(),
            address: Some(1),
            generation: 1,
            registry_id: None,
            standalone_variax: false,
            routes: Default::default(),
        };
        let proof = verified(&attachment);
        let (ready, wait_ready) = mpsc::channel();
        let (closing, wait_closing) = mpsc::channel();
        let (allow_close, wait_close) = mpsc::channel();
        let worker = std::thread::spawn({
            let ingress = Arc::clone(&ingress);
            let attachment = attachment.clone();
            move || {
                ingress.run_retained(
                    (&attachment, &proof),
                    Idle(Some(ready)),
                    || false,
                    || false,
                    || Ok(()),
                    |_| {
                        closing.send(()).unwrap();
                        wait_close.recv_timeout(Duration::from_secs(5)).unwrap();
                        Ok(())
                    },
                )
            }
        });
        wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let ticket = ingress
            .ordered
            .submit_retained_nonblocking(&attachment, Policy, None, |_, _| {
                Ok(AfterExchange::Release(17))
            })
            .expect("receiver offered");
        wait_closing.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(
            ticket.try_result(),
            Err(mpsc::TryRecvError::Empty)
        ));
        allow_close.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match ticket.try_result() {
                Err(mpsc::TryRecvError::Empty) => {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
                result => {
                    assert_eq!(result.unwrap(), Some(Ok(17)));
                    break;
                }
            }
        }
        assert_eq!(worker.join().unwrap(), Ok(()));
    }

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
