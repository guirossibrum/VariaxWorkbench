//! Commands borrow the same interface and MIDI stream as guitar Follow.
use super::live_edit::submit_event;
use line6_devices::{
    family::variax::{self, FollowUpdate},
    gate::GatePolicy,
    session::{Link, Quiet, Session},
};
use std::cell::Cell;
use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, SyncSender},
};
use std::time::{Duration, Instant};

use variax_workbench::session_log::{
    ConnectionOutcome, ConnectionReason, ConnectionRoute, ConnectionStage, Disposition, Endpoint,
    LiveSubmitEvent, Operation, TimedCheckOutcome, TimedCheckPurpose,
};

// An idle receive on the shared link must yield promptly to editor sends.
pub(super) const EDITOR_RECEIVE_WAIT: Duration = Duration::from_millis(8);
const USB_INTERFACE_PRESENCE_INTERVAL: Duration = Duration::from_millis(500);

pub(super) const RECONNECTING: &str = "Reconnecting…";

type Command = Box<dyn FnOnce(&mut Session<'_, &mut dyn Link>, &dyn Fn() -> bool) + Send>;

#[cfg_attr(test, derive(Default))]
pub(super) struct Held {
    offer: Mutex<Option<SyncSender<Command>>>,
    trace: Option<(Operation, ConnectionRoute)>,
    presence_gate: Option<Arc<RwLock<()>>>,
}

impl Held {
    pub(super) fn new(
        trace: Operation,
        route: ConnectionRoute,
        presence_gate: Option<Arc<RwLock<()>>>,
    ) -> Self {
        Self {
            offer: Mutex::default(),
            trace: Some((trace, route)),
            presence_gate,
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
        let mut silent_checks = 0u8;
        let standalone = session.link.route_class().is_variax_usb_interface();
        let interval = if standalone {
            USB_INTERFACE_PRESENCE_INTERVAL
        } else {
            variax::FOLLOW_PRESENCE_INTERVAL
        };
        let mut next_presence = session.link.elapsed() + interval;
        while !cancelled() {
            if session.link.elapsed() >= next_presence {
                if standalone {
                    if session.link.physical_variax_presence()? == Some(false) {
                        publish(FollowUpdate::Disconnected);
                        break;
                    }
                    next_presence = session.link.elapsed() + interval;
                } else {
                    next_presence = session.link.elapsed() + interval;
                    let guard = self.presence_gate.as_ref().map(|gate| gate.try_read());
                    if !matches!(guard, Some(Err(_)))
                        && !self.check_presence(
                            session,
                            cancelled,
                            &mut publish,
                            &mut reported_connected,
                            &mut silent_checks,
                        )?
                    {
                        break;
                    }
                }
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
    fn check_presence(
        &self,
        session: &mut Session<'_, &mut dyn Link>,
        cancelled: &dyn Fn() -> bool,
        publish: &mut impl FnMut(FollowUpdate),
        reported_connected: &mut bool,
        silent_checks: &mut u8,
    ) -> Result<bool, String> {
        let missing = Cell::new(false);
        let mut run = || {
            variax::check_follow_presence(
                session,
                cancelled,
                |update| {
                    if update == FollowUpdate::Disconnected {
                        missing.set(true);
                    } else {
                        publish(update);
                    }
                },
                reported_connected,
            )
        };
        let result = if let Some((parent, route)) = &self.trace {
            let trace = parent.child(Endpoint::Variax);
            let purpose = TimedCheckPurpose::AttachmentPresence;
            let start = Instant::now();
            trace.timed_check(*route, purpose, TimedCheckOutcome::Started, None);
            let result = trace.observe_device(run);
            let outcome = match &result {
                Ok(true) => TimedCheckOutcome::Verified,
                Ok(false) if missing.get() => TimedCheckOutcome::Unverified {
                    reason: ConnectionReason::VerificationLost,
                },
                Ok(false) => TimedCheckOutcome::Cancelled {
                    reason: ConnectionReason::LeaseLost,
                },
                Err(_) => TimedCheckOutcome::Unverified {
                    reason: ConnectionReason::TransportFailed,
                },
            };
            trace.timed_check(*route, purpose, outcome, Some(start.elapsed()));
            result
        } else {
            run()
        };
        if missing.get() && matches!(result, Ok(false)) {
            *silent_checks = silent_checks.saturating_add(1);
            if *silent_checks < 2 {
                return Ok(true);
            }
            publish(FollowUpdate::Disconnected);
        } else if matches!(result, Ok(true)) {
            *silent_checks = 0;
        }
        result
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
    mod recall_window;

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

    struct PresenceWire {
        route: line6_devices::session::RouteClass,
        elapsed: Duration,
        requests: Vec<Duration>,
        checks: Cell<Vec<Duration>>,
        reply: Option<Vec<u8>>,
    }

    impl Link for PresenceWire {
        fn path(&self) -> Path {
            Path::VariaxViaPodxt
        }

        fn route_class(&self) -> line6_devices::session::RouteClass {
            self.route
        }

        fn elapsed(&self) -> Duration {
            self.elapsed
        }

        fn pause(&mut self, duration: Duration) {
            self.elapsed += duration;
        }

        fn physical_variax_presence(&self) -> Result<Option<bool>, String> {
            let mut checks = self.checks.take();
            checks.push(self.elapsed);
            let present = checks.len() == 1;
            self.checks.set(checks);
            Ok(Some(present))
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            assert_eq!(bytes, line6_devices::identity::REQUEST);
            self.requests.push(self.elapsed);
            if self.requests.len() == 1 {
                let mut input = variax_workbench::identity_stage::guitar_reply();
                input.extend([0xb0, 7, 64]);
                self.reply = Some(input);
            }
            Ok(())
        }

        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            self.elapsed += wait;
            Ok(self.reply.take())
        }
    }

    #[test]
    fn held_podxt_follow_checks_presence_and_withdraws_the_command_offer_after_silence() {
        use line6_devices::session::RouteClass;

        for route in [
            RouteClass::LinuxVariaxViaPodxtUsb,
            RouteClass::MacVariaxViaPodxtUsb,
        ] {
            let held = Held::default();
            let mut wire = PresenceWire {
                route,
                elapsed: Duration::ZERO,
                requests: Vec::new(),
                checks: Cell::default(),
                reply: None,
            };
            let mut quiet = Quiet;
            let mut session = Session::new(&mut wire as &mut dyn Link, &AllowAll, &mut quiet);
            let mut updates = Vec::new();
            held.serve(&mut session, &|| false, |update| updates.push(update))
                .unwrap();

            let interval = variax::FOLLOW_PRESENCE_INTERVAL;
            assert_eq!(wire.requests.len(), 3, "{route:?}");
            assert_eq!(wire.requests[0], interval);
            assert!(
                (interval..interval + EDITOR_RECEIVE_WAIT * 2)
                    .contains(&(wire.requests[1] - wire.requests[0]))
            );
            assert!(
                (interval..interval + EDITOR_RECEIVE_WAIT * 2)
                    .contains(&(wire.requests[2] - wire.requests[1]))
            );
            assert_eq!(wire.elapsed - wire.requests[2], Duration::from_secs(3));
            assert!(wire.checks.take().is_empty());
            assert_eq!(
                updates,
                [FollowUpdate::Volume(64), FollowUpdate::Disconnected]
            );
            assert!(!held.ready());
            assert_eq!(
                held.exchange(
                    AllowAll,
                    &Arc::default(),
                    None,
                    |_, _| -> Result<(), String> { panic!("live send was admitted after loss") }
                ),
                Err(RECONNECTING.into())
            );
        }
    }

    #[test]
    fn held_presence_does_not_send_during_host_work() {
        use line6_devices::session::RouteClass;
        for route in [
            RouteClass::LinuxVariaxViaPodxtUsb,
            RouteClass::MacVariaxViaPodxtUsb,
        ] {
            let gate = Arc::new(RwLock::new(()));
            let _host = gate.write().unwrap();
            let held = Held {
                presence_gate: Some(Arc::clone(&gate)),
                ..Held::default()
            };
            let mut wire = PresenceWire {
                route,
                elapsed: Duration::ZERO,
                requests: Vec::new(),
                checks: Cell::default(),
                reply: None,
            };
            let mut quiet = Quiet;
            let mut session = Session::new(&mut wire as &mut dyn Link, &AllowAll, &mut quiet);
            let calls = Cell::new(0usize);
            held.serve(
                &mut session,
                &|| {
                    calls.set(calls.get() + 1);
                    calls.get() > 5000
                },
                |_| panic!("no presence result while host is busy"),
            )
            .unwrap();
            assert!(wire.elapsed >= variax::FOLLOW_PRESENCE_INTERVAL);
            assert!(wire.requests.is_empty(), "{route:?}");
        }
    }

    #[test]
    fn held_usb_interface_keeps_the_half_second_physical_poll() {
        use line6_devices::session::RouteClass;

        for route in [
            RouteClass::LinuxVariaxUsbInterface,
            RouteClass::MacVariaxUsbInterface,
        ] {
            let mut wire = PresenceWire {
                route,
                elapsed: Duration::ZERO,
                requests: Vec::new(),
                checks: Cell::default(),
                reply: None,
            };
            let mut quiet = Quiet;
            let mut session = Session::new(&mut wire as &mut dyn Link, &AllowAll, &mut quiet);
            let mut updates = Vec::new();
            Held::default()
                .serve(&mut session, &|| false, |update| updates.push(update))
                .unwrap();

            assert_eq!(
                wire.checks.take(),
                [Duration::from_millis(504), Duration::from_millis(1008)]
            );
            assert!(wire.requests.is_empty());
            assert_eq!(updates, [FollowUpdate::Disconnected]);
        }
    }
}
