use super::*;
use crate::{attachment_key::AttachmentKey, cli_device::workflow::podxt_live};
use line6_devices::{
    family::podxt::{Control, PodxtRequest, Value},
    session::{Request, RouteClass},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

type Hold = (
    std::sync::mpsc::Receiver<()>,
    Option<std::sync::mpsc::Sender<()>>,
);

struct Wire {
    steps: VecDeque<Exchange>,
    reply: Option<Vec<u8>>,
    now: Duration,
    held: Option<Hold>,
    inject_notice: bool,
    incoming: Arc<Mutex<VecDeque<Vec<u8>>>>,
}

impl Link for Wire {
    fn path(&self) -> Path {
        Path::PodxtMidi
    }
    fn route_class(&self) -> RouteClass {
        RouteClass::WindowsPodxtUsb
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if (bytes.first() == Some(&0xb0) || bytes.get(5) == Some(&0x73))
            && let Some((held, started)) = self.held.take()
        {
            if let Some(started) = started {
                let _ = started.send(());
            }
            held.recv().map_err(|error| error.to_string())?;
        }
        let (expected, reply) = self.steps.pop_front().expect("unexpected request");
        assert_eq!(bytes, expected);
        self.reply = reply;
        Ok(())
    }
    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.now += wait;
        if self.inject_notice && self.steps.len() == 3 && self.reply.is_some() {
            self.inject_notice = false;
            return Ok(Some(vec![0xb0, 7, 64]));
        }
        if self.reply.is_none()
            && let Some(packet) = self.incoming.lock().unwrap().pop_front()
        {
            return Ok(Some(packet));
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

struct RetainedFake {
    steps: Mutex<Option<Vec<Exchange>>>,
    opens: AtomicUsize,
    closes: Arc<AtomicUsize>,
    held: Mutex<Option<Hold>>,
    inject_notice: bool,
    allow_unconsumed: bool,
    incoming: Arc<Mutex<VecDeque<Vec<u8>>>>,
}

impl Backend for RetainedFake {
    type Lease = ();
    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }
    fn stopping(&self) -> bool {
        false
    }
    fn with_link<T>(
        &self,
        _: &(),
        _: &Location,
        _: ProductProfile,
        _: &Trace,
        _: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        panic!("Live route must not reopen a one-shot link")
    }
    fn with_podxt_live<T>(
        &self,
        _: &(),
        location: &Location,
        trace: &Trace,
        session: impl FnOnce(&podxt_live::LiveHandle) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let wire = Wire {
            steps: self.steps.lock().unwrap().take().unwrap().into(),
            reply: None,
            now: Duration::ZERO,
            held: self.held.lock().unwrap().take(),
            inject_notice: self.inject_notice,
            incoming: Arc::clone(&self.incoming),
        };
        let closes = Arc::clone(&self.closes);
        let allow_unconsumed = self.allow_unconsumed;
        let route = wire.route_class();
        podxt_live::with_link_factory(
            AttachmentKey {
                path: location.path.clone(),
                address: Some(location.address),
                generation: 1,
                registry_id: Some((1 << 63) | 1),
                standalone_variax: false,
                routes: line6_devices::attachment_key::AttachmentRoutes {
                    podxt_identity: route,
                    podxt_listener: route,
                    ..Default::default()
                },
            },
            move || Ok(wire),
            trace,
            || false,
            || Ok(()),
            move |wire| {
                assert!(allow_unconsumed || wire.steps.is_empty());
                closes.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            session,
        )
    }
}

#[test]
fn receiver_factory_reports_failed_open_cleanup_without_offering_live() {
    let attachment = AttachmentKey {
        path: "fake".into(),
        address: Some(1),
        generation: 1,
        registry_id: Some(42),
        standalone_variax: false,
        routes: Default::default(),
    };
    let result = podxt_live::with_link_factory::<Wire, ()>(
        attachment,
        || {
            Err(Failure {
                state: State::CleanupFailed,
                detail: "open cleanup failed".into(),
            })
        },
        &Trace::begin(Endpoint::Podxt),
        || false,
        || Ok(()),
        |_| panic!("an unopened receiver must not be released"),
        |_| panic!("an unopened receiver must not be offered"),
    );
    let error = result.unwrap_err();
    assert_eq!(error.state, State::CleanupFailed);
    assert!(error.detail.contains("open cleanup failed"));
}

#[test]
fn cli_live_selection_reuses_one_verified_link_and_closes_once() {
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
        None,
    ));
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            assert_eq!(handle.initial.channel.index(), 17);
            let mut editor = crate::cli_device::podxt_session::Session::default();
            podxt_session::accept_live_initial(&mut editor, location.clone(), handle);
            podxt_session::verify_live_reattachment(&mut editor, &location, handle)?;
            let mut replaced = location.clone();
            replaced.address += 1;
            assert!(
                podxt_session::verify_live_reattachment(&mut editor, &replaced, handle).is_err()
            );
            let send = crate::cli_device::podxt_session::Send::Direct(
                crate::cli_device::podxt_session::DirectInput::ResetEq,
            );
            let _ = podxt_session::prepare_live_direct(&editor, send);
            podxt_session::accept_live_direct(
                &mut editor,
                send,
                handle.initial.clone(),
                handle.initial.clone(),
            );
            let generation = handle.generation.clone().expect("fresh buffer binding");
            handle.submit(generation, |session| {
                session.send(PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()))
            })?;
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn cli_live_refuses_unknown_unit_before_opening() {
    let fake = RetainedFake {
        steps: Mutex::new(None),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    let result = podxt_session::with_live_session(
        Some("not-a-unit"),
        &trace,
        || Ok(fixture()),
        &fake,
        |_, _| Ok(()),
    );
    assert!(result.is_err());
    assert_eq!(fake.opens.load(Ordering::SeqCst), 0);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 0);
}

#[test]
fn stale_live_read_uses_synchronous_direct_path_without_extra_messages() {
    use crate::cli_device::podxt_session::{
        DirectInput, NativeLiveState, Send, Session as EditSession,
    };
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
        None,
    ));
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: true,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            assert!(handle.generation.is_none());
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                pending: None,
                ..NativeLiveState::default()
            };
            let (_, event) = state.service(&mut editor, None, &trace);
            assert!(event.unwrap().unwrap().contains("control 7 changed to 64"));
            let (current, _) = podxt_session::prepare_live_direct(
                &editor,
                Send::Direct(DirectInput::Set("DRIVE", 50.0)),
            )?;
            assert_eq!(current.tone.raw[39 + 7], 64);
            let result = state
                .start_direct(
                    &mut editor,
                    Send::Direct(DirectInput::Set("DRIVE", 50.0)),
                    &trace,
                )
                .map_err(|(_, error)| Failure::refused(error))?;
            assert!(result.contains("direct edit sent"));
            assert!(state.pending.is_none());
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn follow_notice_between_commands_updates_the_next_direct_edit() {
    use crate::cli_device::podxt_session::{
        DirectInput, NativeLiveState, Send, Session as EditSession,
    };
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
        None,
    ));
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            incoming.lock().unwrap().push_back(vec![0xb0, 13, 50]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                if let Some(event) = event {
                    assert!(event.unwrap().contains("control 13 changed to 50"));
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            let send = Send::Direct(DirectInput::Set("DRIVE", 50.0));
            let (current, _) = podxt_session::prepare_live_direct(&editor, send)?;
            assert_eq!(current.tone.raw[39 + 13], 50);
            assert!(
                state
                    .start_direct(&mut editor, send, &trace)
                    .map_err(|(_, error)| Failure::refused(error))?
                    .contains("direct edit sent")
            );
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn physical_channel_notice_without_a_session_library_invalidates_the_playing_buffer() {
    use crate::cli_device::podxt_session::{
        DirectInput, NativeLiveState, Send, Session as EditSession,
    };
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let fake = RetainedFake {
        steps: Mutex::new(Some(podxt_edits::snapshot(0))),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            incoming.lock().unwrap().push_back(vec![0xc0, 18]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                if let Some(event) = event {
                    assert!(event.unwrap().contains("channel changed"));
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert!(
                podxt_session::prepare_live_direct(
                    &editor,
                    Send::Direct(DirectInput::Set("DRIVE", 50.0))
                )
                .is_err()
            );
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn follow_merge_notice_uses_the_shared_read_before_the_next_edit() {
    use crate::cli_device::podxt_session::{
        DirectInput, NativeLiveState, Send, Session as EditSession,
    };
    let mut steps = podxt_edits::snapshot(0);
    steps.push(podxt_edits::dump(75, 0));
    steps.push((
        PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
        None,
    ));
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            incoming.lock().unwrap().push_back(vec![0xb0, 2, 1]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                if let Some(event) = event {
                    let message = event.map_err(|(_, error)| Failure::refused(error))?;
                    if message.contains("playing tone refreshed") {
                        break;
                    }
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            let send = Send::Direct(DirectInput::Set("DRIVE", 50.0));
            let (current, _) = podxt_session::prepare_live_direct(&editor, send)?;
            assert_eq!(current.tone.raw[39 + 13], 75);
            assert!(
                state
                    .start_direct(&mut editor, send, &trace)
                    .map_err(|(_, error)| Failure::refused(error))?
                    .contains("direct edit sent")
            );
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn physical_save_follow_uses_the_shared_addressed_read_and_window() {
    use crate::cli_device::podxt_session::{NativeLiveState, Session as EditSession};
    use line6_devices::family::podxt::{BankKind, Location};
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Stored(slot).bytes(),
        podxt_edits::dump(40, 0).1,
    ));
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            editor.drafts.mark_unsynchronized(
                slot,
                podxt::TonePayload::from_dump(&handle.initial.tone).unwrap(),
            );
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            incoming
                .lock()
                .unwrap()
                .push_back(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 17, 0xf7]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                if let Some((at, _)) = state.follow_pending.front_mut() {
                    *at = std::time::Instant::now() - Duration::from_secs(3);
                }
                if let Some(event) = event {
                    let message = event.map_err(|(_, error)| Failure::refused(error))?;
                    if message.contains("saved tone") {
                        break;
                    }
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert!(!editor.drafts.attached.contains_key(&slot.address()));
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn physical_save_can_restore_a_selection_invalidated_by_channel_change() {
    use crate::cli_device::podxt_session::{
        DirectInput, NativeLiveState, Send, Session as EditSession,
    };
    use line6_devices::family::podxt::{BankKind, Location};
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Stored(slot).bytes(),
        podxt_edits::dump(40, 0).1,
    ));
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            incoming.lock().unwrap().push_back(vec![0xc0, 18]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                if event.is_some() {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert!(
                podxt_session::prepare_live_direct(
                    &editor,
                    Send::Direct(DirectInput::Set("DRIVE", 50.0))
                )
                .is_err()
            );
            incoming
                .lock()
                .unwrap()
                .push_back(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 17, 0xf7]);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                if let Some((at, _)) = state.follow_pending.front_mut() {
                    *at = std::time::Instant::now() - Duration::from_secs(3);
                }
                if let Some(event) = event {
                    let message = event.map_err(|(_, error)| Failure::refused(error))?;
                    if message.contains("saved tone") {
                        break;
                    }
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert!(
                podxt_session::prepare_live_direct(
                    &editor,
                    Send::Direct(DirectInput::Set("DRIVE", 50.0))
                )
                .is_ok()
            );
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn second_save_during_follow_read_prevents_stale_slot_publication() {
    use crate::cli_device::podxt_session::{NativeLiveState, Session as EditSession};
    use line6_devices::family::podxt::{BankKind, Location};
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Stored(slot).bytes(),
        podxt_edits::dump(40, 0).1,
    ));
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let (release, held) = std::sync::mpsc::channel();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(Some((held, None))),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            let notice = vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 17, 0xf7];
            incoming.lock().unwrap().push_back(notice.clone());
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                assert!(event.is_none());
                if let Some((at, _)) = state.follow_pending.front_mut() {
                    *at = std::time::Instant::now() - Duration::from_secs(3);
                }
                if state.follow_read.is_some() {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            incoming.lock().unwrap().push_back(notice);
            release.send(()).unwrap();
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                assert!(event.is_none(), "stale slot must not be published");
                if state.follow_read.is_none() && !state.follow_pending.is_empty() {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn quit_cancels_a_held_follow_read_before_checked_release() {
    use crate::cli_device::podxt_session::{NativeLiveState, Session as EditSession};
    use line6_devices::family::podxt::{BankKind, Location};
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Stored(slot).bytes(),
        podxt_edits::dump(40, 0).1,
    ));
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let (release, held) = std::sync::mpsc::channel();
    let (started, wait_started) = std::sync::mpsc::channel();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(Some((held, Some(started)))),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                ..NativeLiveState::default()
            };
            incoming
                .lock()
                .unwrap()
                .push_back(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, 17, 0xf7]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (_, event) = state.service(&mut editor, None, &trace);
                assert!(event.is_none());
                if let Some((at, _)) = state.follow_pending.front_mut() {
                    *at = std::time::Instant::now() - Duration::from_secs(3);
                }
                if state.follow_read.is_some() {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            wait_started.recv_timeout(Duration::from_secs(5)).unwrap();
            let (active, event) = state.service(&mut editor, Some(&["quit"]), &trace);
            assert!(active && event.is_none());
            release.send(()).unwrap();
            loop {
                let (active, event) = state.service(&mut editor, None, &trace);
                assert!(event.is_none());
                if !active {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn live_handoff_releases_runs_and_reattaches_in_order() {
    let events = std::cell::RefCell::new(Vec::new());
    let result = podxt_live::handoff(
        &mut (),
        || {
            events.borrow_mut().push("release");
            Ok::<_, &str>(())
        },
        |_| {
            events.borrow_mut().push("one-shot");
            "done"
        },
        |_| {
            events.borrow_mut().push("reattach");
            Ok("verified")
        },
    )
    .unwrap();
    assert_eq!(result, ("done", Ok("verified")));
    assert_eq!(*events.borrow(), ["release", "one-shot", "reattach"]);
}

#[test]
fn failed_checked_release_stops_live_handoff_before_one_shot() {
    let result = podxt_live::handoff(
        &mut (),
        || Err::<(), _>("release failed"),
        |_| -> () { panic!("one-shot must not start") },
        |_| -> Result<(), &str> { panic!("reattachment must not start") },
    );
    assert_eq!(result, Err("release failed"));
}

#[test]
fn pending_undo_can_be_requested_and_cancelled_while_fake_send_is_held() {
    pending_undo_while_held(true);
}

#[test]
fn pending_undo_is_sent_after_a_held_fake_send() {
    pending_undo_while_held(false);
}

fn pending_undo_while_held(cancel: bool) {
    use crate::cli_device::podxt_session::{
        LiveKind, NativeLiveState, PendingLive, Session as EditSession,
    };
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
        None,
    ));
    if !cancel {
        steps.push((
            PodxtRequest::Set(Control::Drive, Value::new(40).unwrap()).bytes(),
            None,
        ));
    }
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = EditSession::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let before = handle.initial.clone();
            let mut completed = before.clone();
            if !cancel {
                completed.tone.raw[39 + 13] = 64;
            }
            let generation = handle.generation.clone().unwrap();
            let (release, held) = std::sync::mpsc::channel();
            let ticket = handle.start(generation.clone(), move |session| {
                held.recv().map_err(|error| error.to_string())?;
                session.send(PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()))?;
                Ok(completed)
            })?;
            let mut state = NativeLiveState {
                handle: Some(handle.clone()),
                pending: Some(PendingLive {
                    ticket,
                    before,
                    generation,
                    kind: LiveKind::Edit { volume: false },
                    undo: None,
                    operation: trace.clone(),
                    action: None,
                }),
                ..NativeLiveState::default()
            };
            let (_, queued) = state.service(
                &mut editor,
                Some(&["history", "undo", "--yes", "--confirm"]),
                &trace,
            );
            assert!(queued.unwrap().is_ok());
            assert!(state.pending.as_ref().unwrap().undo.is_some());
            if cancel {
                let (_, cancelled) =
                    state.service(&mut editor, Some(&["history", "undo", "--cancel"]), &trace);
                assert!(cancelled.unwrap().is_ok());
                assert!(state.pending.as_ref().unwrap().undo.is_none());
            }
            release.send(()).unwrap();
            let end = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let (active, result) = state.service(&mut editor, None, &trace);
                if !active {
                    assert!(result.unwrap().is_ok());
                    break;
                }
                assert!(std::time::Instant::now() < end);
                std::thread::yield_now();
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn cli_lines_can_request_and_cancel_undo_during_a_held_send() {
    use crate::cli_device::podxt_session::{
        LineSource, NativeLiveState, Send, Session as EditSession,
    };
    use std::{cell::RefCell, rc::Rc};
    let mut steps = podxt_edits::snapshot(0);
    steps.push((
        PodxtRequest::Set(Control::Drive, Value::new(64).unwrap()).bytes(),
        None,
    ));
    let (release, held) = std::sync::mpsc::channel();
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(Some((held, None))),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let state = Rc::new(RefCell::new(NativeLiveState::default()));
            state.borrow_mut().handle = Some(handle.clone());
            let execute_state = Rc::clone(&state);
            let mut execute =
                |editor: &mut EditSession, send: Send<'_>, operation: &Trace| match send {
                    Send::EnterLive => Ok(podxt_session::accept_live_initial(
                        editor,
                        location.clone(),
                        handle,
                    )),
                    Send::Direct(_) => execute_state
                        .borrow_mut()
                        .start_direct(editor, send, operation),
                    _ => panic!("unexpected device command"),
                };
            let mut service =
                |editor: &mut EditSession, words: Option<&[&str]>, operation: &Trace| {
                    let result = state.borrow_mut().service(editor, words, operation);
                    if matches!(words, Some(["history", "undo", "--cancel"])) {
                        release.send(()).unwrap();
                    }
                    result
                };
            let (send, receive) = std::sync::mpsc::channel();
            for line in [
                "enter-live --yes",
                "direct set DRIVE 50 --yes --confirm",
                "history undo --yes --confirm",
                "history undo --cancel",
                "discard drafts --confirm",
                "quit",
            ] {
                send.send(Ok(line.to_string())).unwrap();
            }
            drop(send);
            let mut output = Vec::new();
            let mut errors = Vec::new();
            EditSession::default()
                .run(
                    LineSource::Script(receive),
                    &mut output,
                    &mut errors,
                    &trace,
                    (&mut execute, &mut service),
                )
                .map_err(|error| Failure::refused(error.to_string()))?;
            let output = String::from_utf8(output).unwrap();
            assert!(output.contains("Undo queued"), "{output}");
            assert!(output.contains("Undo cancelled"), "{output}");
            assert!(errors.is_empty());
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn retained_live_apply_and_recover_use_one_receiver_and_gui_wire_order() {
    let mut steps = super::podxt_sessions::apply_script(64, 55);
    let mut recovery = podxt_edits::snapshot(0);
    recovery[2] = podxt_edits::dump(64, 0);
    recovery[2].1.as_mut().unwrap()[39 + 14] = 55;
    steps.extend(recovery);
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = crate::cli_device::podxt_session::Session::default();
            editor
                .command(&["enter-live", "--yes"], &trace, |editor, _, _| {
                    Ok(podxt_session::accept_live_initial(editor, location, handle))
                })
                .map_err(|(_, message)| Failure::refused(message))?;
            editor
                .command(&["enter-edit"], &trace, |_, _, _| panic!("edit is local"))
                .map_err(|(_, message)| Failure::refused(message))?;
            editor
                .command(
                    &["stage", "drive", "64", "bass", "55"],
                    &trace,
                    |_, _, _| panic!("stage is local"),
                )
                .map_err(|(_, message)| Failure::refused(message))?;
            editor
                .command(
                    &["apply", "--yes", "--confirm"],
                    &trace,
                    |editor, send, trace| podxt_session::live::send(editor, send, handle, trace),
                )
                .map_err(|(_, message)| Failure::refused(message))?;
            assert!(editor.targets.is_empty());
            editor
                .command(&["recover", "--yes"], &trace, |editor, send, trace| {
                    podxt_session::live::send(editor, send, handle, trace)
                })
                .map_err(|(_, message)| Failure::refused(message))?;
            assert!(editor.playing.is_some());
            assert_eq!(fake.closes.load(Ordering::SeqCst), 0);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn retained_patch_send_and_get_use_gui_exchange_order_on_one_receiver() {
    use crate::podxt_edit_buffer as patch;
    let manual = crate::pod_preset::PodTone::new_podxt_tone("Manual").unwrap();
    let sent = patch::encode(&manual).unwrap();
    let input = podxt_edits::dump(40, 0).1.unwrap();
    let buffer = podxt::EditBuffer::parse(input.clone()).unwrap();
    let payload = podxt::TonePayload::from_dump(&buffer).unwrap();
    let (incoming, _) = patch::decode_get(&payload, Some(podxt::Packs(4))).unwrap();
    let followup = patch::get_followup(&incoming, Some(&manual), true).unwrap();
    let mut steps = podxt_edits::snapshot(0);
    steps.extend([
        podxt_edits::identity(),
        (sent.edit_dump().raw, None),
        podxt_edits::identity(),
        (PodxtRequest::EditBuffer.bytes(), Some(input)),
        podxt_edits::identity(),
        (followup.edit_dump().raw, None),
    ]);
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = crate::cli_device::podxt_session::Session::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            editor.manual = Some(manual);
            for command in ["send-edit-buffer", "get-edit-buffer"] {
                editor
                    .command(
                        &[command, "--yes", "--confirm"],
                        &trace,
                        |editor, send, trace| {
                            podxt_session::live::send(editor, send, handle, trace)
                        },
                    )
                    .map_err(|(_, message)| Failure::refused(message))?;
            }
            assert_eq!(fake.closes.load(Ordering::SeqCst), 0);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn retained_whole_tone_uses_gui_sequence_and_keeps_the_link() {
    let folder = tempfile::tempdir().unwrap();
    let backup = super::store::backup(folder.path());
    let slot = crate::families::podxt::parse_channel("5B").unwrap();
    let mut steps = podxt_edits::snapshot(0);
    let packs = steps[3].clone();
    let current = podxt_edits::dump(40, 0).1.unwrap();
    steps.extend([
        podxt_edits::identity(),
        podxt_edits::channel(),
        podxt_edits::dump(40, 0),
        packs,
        (
            PodxtRequest::Stored(slot).bytes(),
            Some(super::store::tone()),
        ),
        podxt_edits::channel(),
        (current, None),
        podxt_edits::dump(40, 0),
        podxt_edits::channel(),
    ]);
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = crate::cli_device::podxt_session::Session::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            // The public command remains switch-closed. Exercise its transport with
            // the same injected verified backup used by the existing offline test.
            podxt_session::live::send(
                &mut editor,
                crate::cli_device::podxt_session::Send::WholeTone {
                    backup: backup.to_str().unwrap(),
                    replay: false,
                },
                handle,
                &trace,
            )
            .map_err(|(_, message)| Failure::refused(message))?;
            assert_eq!(fake.closes.load(Ordering::SeqCst), 0);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn retained_draft_replay_sends_the_gui_single_frame() {
    use crate::{cli_device::podxt_session::Send, podxt_live_drafts::SessionDraft};
    let folder = tempfile::tempdir().unwrap();
    let backup = super::store::backup(folder.path());
    let slot = crate::families::podxt::parse_channel("5B").unwrap();
    let draft = podxt::EditBuffer::parse(podxt_edits::dump(64, 0).1.unwrap()).unwrap();
    let payload = podxt::TonePayload::from_dump(&draft).unwrap();
    let mut steps = podxt_edits::snapshot(0);
    steps.push((payload.edit_dump().raw, None));
    let fake = RetainedFake {
        steps: Mutex::new(Some(steps)),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(None),
        inject_notice: false,
        allow_unconsumed: false,
        incoming: Arc::default(),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = crate::cli_device::podxt_session::Session::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            editor.drafts.attached.insert(
                slot.address(),
                SessionDraft {
                    payload,
                    imported: false,
                },
            );
            podxt_session::live::send(
                &mut editor,
                Send::WholeTone {
                    backup: backup.to_str().unwrap(),
                    replay: true,
                },
                handle,
                &trace,
            )
            .map_err(|(_, message)| Failure::refused(message))?;
            assert_eq!(fake.closes.load(Ordering::SeqCst), 0);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}

#[test]
fn retained_control_does_not_publish_a_stale_result_after_a_channel_notice() {
    use crate::cli_device::podxt_session::Send;
    use podxt::{LiveTarget, Target};
    let (release, held) = std::sync::mpsc::channel();
    let (started, started_rx) = std::sync::mpsc::channel();
    let incoming = Arc::<Mutex<VecDeque<Vec<u8>>>>::default();
    let fake = RetainedFake {
        steps: Mutex::new(Some(podxt_edits::write_script(64))),
        opens: AtomicUsize::new(0),
        closes: Arc::new(AtomicUsize::new(0)),
        held: Mutex::new(Some((held, Some(started)))),
        inject_notice: false,
        allow_unconsumed: true,
        incoming: Arc::clone(&incoming),
    };
    let trace = Trace::begin(Endpoint::Podxt);
    podxt_session::with_live_session(
        None,
        &trace,
        || Ok(fixture()),
        &fake,
        |handle, location| {
            let mut editor = crate::cli_device::podxt_session::Session::default();
            podxt_session::accept_live_initial(&mut editor, location, handle);
            let inject = std::thread::spawn(move || {
                started_rx.recv().unwrap();
                incoming.lock().unwrap().push_back(vec![0xc0, 18]);
                release.send(()).unwrap();
            });
            let result = podxt_session::live::send(
                &mut editor,
                Send::Control {
                    target: LiveTarget::Basic(
                        Control::Drive,
                        Target::Value(Value::new(64).unwrap()),
                    ),
                    tap: false,
                },
                handle,
                &trace,
            );
            inject.join().unwrap();
            assert!(result.is_err(), "{result:?}");
            assert!(editor.playing.is_none(), "{result:?}");
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(fake.opens.load(Ordering::SeqCst), 1);
    assert_eq!(fake.closes.load(Ordering::SeqCst), 1);
}
