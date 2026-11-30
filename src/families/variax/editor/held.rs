//! Commands borrow the same interface and MIDI stream as guitar Follow.
use super::live_edit::submit_event;
use line6_devices::{
    family::variax::{self, FollowUpdate},
    gate::GatePolicy,
    session::{Link, Quiet, Session},
};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, SyncSender},
};
use std::time::Duration;

use variax_workbench::session_log::{
    ConnectionOutcome, ConnectionRoute, ConnectionStage, Disposition, LiveSubmitEvent, Operation,
};

// An idle receive on the shared link must yield promptly to editor sends.
const EDITOR_RECEIVE_WAIT: Duration = Duration::from_millis(8);

pub(super) const RECONNECTING: &str = "Reconnecting…";

type Command = Box<dyn FnOnce(&mut Session<'_, &mut dyn Link>, &dyn Fn() -> bool) + Send>;

#[cfg_attr(test, derive(Default))]
pub(super) struct Held {
    offer: Mutex<Option<SyncSender<Command>>>,
    trace: Option<(Operation, ConnectionRoute)>,
}

impl Held {
    pub(super) fn new(trace: Operation, route: ConnectionRoute) -> Self {
        Self {
            offer: Mutex::default(),
            trace: Some((trace, route)),
        }
    }

    fn record_session(&self, outcome: ConnectionOutcome) {
        if let Some((trace, route)) = &self.trace {
            trace.connection(*route, ConnectionStage::VariaxEditorSession, outcome);
        }
    }

    pub(super) fn ready(&self) -> bool {
        self.offer
            .lock()
            .expect("guitar connection offer")
            .is_some()
    }

    pub(super) fn exchange<T: Send + 'static>(
        &self,
        policy: impl GatePolicy + Send + 'static,
        cancel: &std::sync::Arc<AtomicBool>,
        trace: Option<Operation>,
        run: impl FnOnce(&mut Session<'_, &mut dyn Link>, &dyn Fn() -> bool) -> Result<T, String>
        + Send
        + 'static,
    ) -> Result<T, String> {
        let (reply, result) = mpsc::channel();
        let cancel = cancel.clone();
        let command_trace = trace.clone();
        let command = Box::new(
            move |session: &mut Session<'_, &mut dyn Link>, stopped: &dyn Fn() -> bool| {
                let record = |event, disposition| {
                    if let Some(trace) = &command_trace {
                        submit_event(trace, event, disposition);
                    }
                };
                let cancelled = || stopped() || cancel.load(Ordering::Acquire);
                let value = if stopped() {
                    record(LiveSubmitEvent::HolderEnded, Disposition::Blocked);
                    Err(RECONNECTING.into())
                } else if cancel.load(Ordering::Acquire) {
                    record(LiveSubmitEvent::Cancelled, Disposition::Cancelled);
                    Err("Guitar operation cancelled.".into())
                } else {
                    record(LiveSubmitEvent::Executing, Disposition::Accepted);
                    let exchange = || {
                        session.exchange(&policy, &mut Quiet, |session| run(session, &cancelled))
                    };
                    match &command_trace {
                        Some(trace) => trace.observe_device(exchange),
                        None => exchange(),
                    }
                    .inspect_err(|_| record(LiveSubmitEvent::ExchangeFailed, Disposition::Failed))
                };
                let _ = reply.send(value);
            },
        );
        let record = |event, disposition| {
            if let Some(trace) = &trace {
                submit_event(trace, event, disposition);
            }
        };
        {
            let offer = self.offer.lock().expect("guitar connection offer");
            let sender = offer.as_ref().ok_or_else(|| {
                record(LiveSubmitEvent::HolderNotReady, Disposition::Blocked);
                RECONNECTING
            })?;
            sender.try_send(command).map_err(|error| {
                let (reason, message) = match error {
                    mpsc::TrySendError::Full(_) => (
                        LiveSubmitEvent::HolderBusy,
                        "Device unavailable: guitar command pending.",
                    ),
                    mpsc::TrySendError::Disconnected(_) => {
                        (LiveSubmitEvent::HolderEnded, RECONNECTING)
                    }
                };
                record(reason, Disposition::Blocked);
                message
            })?;
        }
        record(LiveSubmitEvent::Submitted, Disposition::Queued);
        result.recv().map_err(|_| {
            record(LiveSubmitEvent::HolderEnded, Disposition::Blocked);
            RECONNECTING
        })?
    }

    pub(super) fn serve(
        &self,
        session: &mut Session<'_, &mut dyn Link>,
        cancelled: &dyn Fn() -> bool,
        mut publish: impl FnMut(FollowUpdate),
    ) -> Result<(), String> {
        let (send, receive) = mpsc::sync_channel::<Command>(1);
        *self.offer.lock().expect("guitar connection offer") = Some(send);
        self.record_session(ConnectionOutcome::Verified);
        let _armed = Armed(self);
        let mut reported_connected = false;
        let mut next_presence = session.link.elapsed() + std::time::Duration::from_millis(500);
        while !cancelled() {
            if session.link.route_class().is_variax_usb_interface()
                && session.link.elapsed() >= next_presence
            {
                if session.link.physical_variax_presence()? == Some(false) {
                    publish(FollowUpdate::Disconnected);
                    break;
                }
                next_presence = session.link.elapsed() + std::time::Duration::from_millis(500);
            }
            if let Ok(command) = receive.try_recv() {
                command(session, cancelled);
                session.sent.clear();
            }
            if !cancelled()
                && !variax::poll_follow_updates(
                    session,
                    EDITOR_RECEIVE_WAIT,
                    cancelled,
                    &mut publish,
                    &mut reported_connected,
                )?
            {
                break;
            }
        }
        Ok(())
    }
}

struct Armed<'a>(&'a Held);

impl Drop for Armed<'_> {
    fn drop(&mut self) {
        self.0.offer.lock().expect("guitar connection offer").take();
        self.0.record_session(ConnectionOutcome::Yielded);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use line6_devices::session::Path;
    use std::{
        collections::VecDeque,
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use variax_workbench::variax_live_buffer::send_tone_connected;

    struct AllowAll;

    impl GatePolicy for AllowAll {
        fn allows(&self, _: line6_devices::gate::Operation) -> bool {
            true
        }
    }

    struct Wire {
        sent: Vec<Vec<u8>>,
        incoming: VecDeque<Vec<u8>>,
        elapsed: Duration,
    }

    impl Link for Wire {
        fn path(&self) -> Path {
            Path::VariaxViaPodxt
        }

        fn elapsed(&self) -> Duration {
            self.elapsed
        }

        fn pause(&mut self, duration: Duration) {
            self.elapsed += duration;
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.sent.push(bytes.to_vec());
            if bytes == line6_devices::identity::REQUEST {
                self.incoming
                    .push_back(variax_workbench::identity_stage::guitar_reply().to_vec());
            }
            Ok(())
        }

        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            let packet = self.incoming.pop_front();
            if packet.is_none() {
                self.elapsed += wait;
                thread::sleep(Duration::from_millis(1));
            }
            Ok(packet)
        }
    }

    #[test]
    fn one_claim_and_identity_per_connection_and_automatic_rearm() {
        let held = Held::default();
        let cancel = Arc::new(AtomicBool::new(false));
        let command = || {
            held.exchange(AllowAll, &cancel, None, |session, stopping| {
                send_tone_connected(session, 0.5, stopping)?;
                variax::select_preset(session, variax::Preset::new(0, 1).unwrap())
            })
        };
        let mut claims = 0;
        let mut releases = 0;
        for _ in 0..2 {
            assert_eq!(command(), Err("Reconnecting…".into()));
            let stop = AtomicBool::new(false);
            let mut wire = Wire {
                sent: Vec::new(),
                incoming: VecDeque::new(),
                elapsed: Duration::ZERO,
            };
            thread::scope(|scope| {
                scope.spawn(|| {
                    claims += 1;
                    let mut quiet = Quiet;
                    let mut session =
                        Session::new(&mut wire as &mut dyn Link, &AllowAll, &mut quiet);
                    let stopped = || stop.load(Ordering::Acquire);
                    variax::with_editor_connection(
                        &mut session,
                        stopped,
                        || panic!("release failed"),
                        |miss| panic!("identity missed: {miss:?}"),
                        |session| held.serve(session, &stopped, |_| {}),
                    )
                    .unwrap();
                    releases += 1;
                });
                let deadline = Instant::now() + Duration::from_secs(2);
                while !held.ready() {
                    assert!(Instant::now() < deadline);
                    thread::yield_now();
                }
                command().unwrap();
                command().unwrap();
                stop.store(true, Ordering::Release);
            });

            assert_eq!(wire.sent.len(), 9);
            assert_eq!(wire.sent[0], line6_devices::identity::REQUEST);
            assert_eq!(wire.sent[1], [0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7]);
            assert_eq!(wire.sent[3], [0xb0, 79, 63]);
            assert_eq!(wire.sent[4], [0xc0, 3]);
            assert_eq!(&wire.sent[3..5], &wire.sent[5..7]);
            assert_eq!(wire.sent[8], [0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7]);
            assert!(wire.elapsed >= Duration::from_millis(1100));
        }
        assert_eq!((claims, releases), (2, 2));
        assert_eq!(command(), Err("Reconnecting…".into()));
    }
}
