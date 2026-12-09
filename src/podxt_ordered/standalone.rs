//! Attachment-scoped save observation for callers without a desktop panel.

use super::{DispatchFor, ReceiverFor};
use crate::attachment_key::AttachmentKey;
use crate::podxt_save_state::{SaveListener, SaveOwner, SaveState};
use crate::session_log::Operation;
use line6_devices::session::Link;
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
