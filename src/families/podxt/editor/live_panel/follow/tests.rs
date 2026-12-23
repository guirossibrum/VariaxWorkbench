use super::super::tests::{FakeLink, FakeLock, connected_fixture, stage_frame, valid_dump};
use super::*;
use podxt::PodxtRequest;
use std::{cell::Cell, collections::VecDeque};

fn buffer(name: &str, slot: u16) -> EditorBuffer {
    EditorBuffer {
        channel: Location::new(BankKind::Tones, slot).unwrap(),
        tone: valid_dump(name),
        packs: Packs(4),
    }
}

#[test]
fn only_the_scoped_usb_route_can_start_a_passive_follow_worker() {
    assert!(uses_scoped_usb_follow(RouteClass::MacUsbInterrupt));
    assert!(uses_scoped_usb_follow(RouteClass::WindowsPodxtUsb));
    for route in [
        RouteClass::LinuxPodxtRawMidi,
        RouteClass::LinuxUsbInterrupt,
        RouteClass::MacPodxtInterrupt,
        RouteClass::Unspecified,
    ] {
        assert!(!uses_scoped_usb_follow(route));
    }
}

struct WindowsFollowFixture<'a>(FakeLink<'a>);

impl Link for WindowsFollowFixture<'_> {
    fn path(&self) -> line6_devices::session::Path {
        self.0.path()
    }

    fn route_class(&self) -> RouteClass {
        RouteClass::WindowsPodxtUsb
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0.write(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.0.read(wait)
    }

    fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }

    fn pause(&mut self, wait: Duration) {
        self.0.pause(wait);
    }
}

#[test]
fn scoped_follow_delivers_rapid_programs_and_saves_in_order_without_sending() {
    for checked_release_fails in [false, true] {
        let held = Cell::new(true);
        let rig = FakeLock(&held);
        let writes = Cell::new(0);
        let clock = Cell::new(Duration::ZERO);
        let pending = AtomicBool::new(false);
        let cleanup = Cell::new(false);
        let ingress = Arc::new(detection::PodxtSaveIngress::default());
        ingress.set_follow_repaint(Some(&egui::Context::default()));
        let saves = ingress.begin();
        let baseline = ingress.revision();
        let result = follow_on_link(
            || clock.get() >= POLL_TEST_TIMEOUT,
            &pending,
            false,
            &saves,
            |run| {
                let mut packet = vec![0xc0, 2, 127, 0xb0, 13, 51];
                for (bank, slot) in [(1, 127), (2, 106), (3, 63), (1, 127)] {
                    packet.extend([0xf0, 0, 1, 12, 3, 0x24, bank, slot, 0xf7]);
                }
                let mut link = WindowsFollowFixture(FakeLink {
                    held: &held,
                    writes: &writes,
                    time: &clock,
                    script: VecDeque::new(),
                    reply: Some(packet),
                });
                let outcome = run(&mut link)?;
                assert!(held.get());
                assert!(ingress.saved_since(baseline));
                assert_eq!(ingress.revision(), baseline + 5);
                if checked_release_fails {
                    Err("WinUSB interface release failed".into())
                } else {
                    Ok(outcome)
                }
            },
            || {
                assert!(held.get());
                cleanup.set(true);
            },
        );
        drop(rig);
        assert_eq!(writes.get(), 0);
        assert_eq!(cleanup.get(), checked_release_fails);
        assert_eq!(pending.load(Ordering::Acquire), checked_release_fails);
        if checked_release_fails {
            assert_eq!(
                result.err().as_deref(),
                Some("WinUSB interface release failed")
            );
        } else {
            assert!(matches!(result, Ok(Outcome::Stopped)));
        }
        let notices: Vec<_> = ingress
            .take_follow()
            .into_iter()
            .map(|(_, notice)| notice)
            .collect();
        assert!(matches!(
            notices.as_slice(),
            [podxt::FollowNotice::Channel(a), podxt::FollowNotice::Channel(b),
             podxt::FollowNotice::Controller(13, 51), podxt::FollowNotice::Save(c),
             podxt::FollowNotice::Save(d), podxt::FollowNotice::Save(e), podxt::FollowNotice::Save(f)]
                if a.index() == 2 && b.index() == 127 && c == f
                    && d.kind() == BankKind::AmpSetups && e.kind() == BankKind::FxSetups
        ));
    }
}

#[test]
fn notification_reads_send_only_the_original_requests_through_the_gui_gate() {
    use variax_workbench::device_stream::PodxtEditorReadPolicy;

    let saved = Location::tone_from_label("2A").unwrap();
    let amp = Location::new(BankKind::AmpSetups, 2).unwrap();
    let fx = Location::new(BankKind::FxSetups, 3).unwrap();
    let notices = [
        podxt::FollowNotice::Controller(13, 22),
        podxt::FollowNotice::Channel(saved),
        podxt::FollowNotice::Controller(64, 127),
        podxt::FollowNotice::Controller(69, 127),
        podxt::FollowNotice::Controller(19, 3),
        podxt::FollowNotice::Clip,
        podxt::FollowNotice::Save(saved),
        podxt::FollowNotice::Save(amp),
        podxt::FollowNotice::Save(fx),
    ];
    let expected = [
        (
            Duration::ZERO,
            podxt::FollowRead::MergeCurrent,
            PodxtRequest::EditBuffer,
        ),
        (
            Duration::ZERO,
            podxt::FollowRead::MergeCurrent,
            PodxtRequest::EditBuffer,
        ),
        (
            Duration::from_millis(2500),
            podxt::FollowRead::Saved(saved),
            PodxtRequest::Stored(saved),
        ),
        (
            Duration::from_millis(2500),
            podxt::FollowRead::Saved(fx),
            PodxtRequest::Stored(fx),
        ),
    ];
    let plan: Vec<_> = notices
        .into_iter()
        .filter_map(podxt::FollowNotice::read)
        .collect();
    assert_eq!(plan, expected.map(|(delay, read, _)| (delay, read)));
    for approved in [false, true] {
        let script = expected
            .into_iter()
            .filter(|_| approved)
            .map(|(_, _, request)| (request, valid_dump("Physical").raw))
            .collect();
        let held = Cell::new(true);
        let clock = Cell::new(Duration::ZERO);
        let writes = Cell::new(0);
        let mut link = FakeLink {
            held: &held,
            writes: &writes,
            time: &clock,
            script,
            reply: None,
        };
        let mut quiet = Quiet;
        let mut session = MidiSession::new(
            &mut link,
            &PodxtEditorReadPolicy(ReadCommand::Follow),
            &mut quiet,
        );
        let stop = AtomicBool::new(false);
        let pending = AtomicBool::new(false);
        for (delay, request) in &plan {
            session.link.pause(*delay);
            let result =
                notification_request(approved, &mut session, *request, &stop, &pending, |_| {
                    panic!("no unsolicited MIDI in this fixture")
                });
            match (approved, request, result) {
                (false, _, Err(error)) => assert!(error.contains("first rig test")),
                (true, podxt::FollowRead::MergeCurrent, Ok(ReadUpdate::Current(tone))) => {
                    assert_eq!(tone.name(), "Physical");
                }
                (true, podxt::FollowRead::Saved(location), Ok(ReadUpdate::Stored(stored))) => {
                    assert_eq!(stored.location, *location);
                }
                _ => panic!("unexpected notification read result"),
            }
        }
        assert_eq!(writes.get(), if approved { expected.len() } else { 0 });
        assert!(!pending.load(Ordering::Acquire));
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn ordered_physical_save_waits_and_refreshes_the_addressed_name() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let mut panel = LivePanel::default();
    assert!(panel.set_device(app.tabs.entries[0].device.as_ref()));
    let playing = buffer("Playing", 0);
    panel.editor.accept_follow(playing.clone());
    panel.accept_editor_read(playing, &ctx);
    panel.initial_refresh = false;

    // The wire bank is one more than the index used by OnSysex.
    let amp = Location::new(BankKind::AmpSetups, 2).unwrap();
    let fx = Location::new(BankKind::FxSetups, 3).unwrap();
    for (slot, name) in [(amp, "Old amp"), (fx, "Old FX")] {
        panel
            .snapshot
            .library
            .insert(slot.address(), valid_dump(name));
    }

    let endpoint = panel.device.clone().unwrap();
    let ingress = Arc::clone(&panel.save_ingress);
    panel.editor.ordered_ingress = Some(Arc::clone(&ingress));
    let pending = Arc::clone(&panel.editor.reply_pending);
    let stop = AtomicBool::new(false);
    let writes = std::sync::atomic::AtomicUsize::new(0);
    let (ready, received) = std::sync::mpsc::channel();

    std::thread::scope(|scope| {
        let receiver = scope.spawn(|| {
            let held = Cell::new(true);
            let clock = Cell::new(Duration::ZERO);
            let sent = Cell::new(0);
            let mut input = Vec::new();
            for body in [&[2, 2][..], &[3], &[3, 3, 1, 2], &[3, 3]] {
                input.extend([0xf0, 0, 1, 0x0c, 3, 0x24]);
                input.extend(body);
                input.push(0xf7);
            }
            let mut ready = Some(ready);
            detection::ordered::run_fixture_with_idle(
                &endpoint.attachment,
                &ingress,
                &pending,
                FakeLink {
                    held: &held,
                    time: &clock,
                    writes: &sent,
                    script: [(PodxtRequest::Stored(fx), valid_dump("Saved FX").raw)].into(),
                    reply: Some(input),
                },
                || stop.load(Ordering::Acquire),
                |link| {
                    writes.store(link.writes.get(), Ordering::Release);
                    Ok(())
                },
                || {
                    if let Some(ready) = ready.take() {
                        ready.send(()).unwrap();
                    }
                    std::thread::sleep(Duration::from_millis(1));
                    Ok(false)
                },
            );
        });
        // Always stop the fixture before the scoped thread is joined.
        struct Stop<'a>(&'a AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let stop = Stop(&stop);
        received.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            ingress.revision(),
            3,
            "only the two valid saves advance the window"
        );
        panel.follow_notices = ingress.take_follow();
        assert!(matches!(
            panel.follow_notices.make_contiguous(),
            [(_, podxt::FollowNotice::Save(a)), (_, podxt::FollowNotice::Save(b))] if *a == amp && *b == fx
        ));
        let at = panel.follow_notices.back().unwrap().0;
        let due = at + Duration::from_millis(2500);
        panel.poll_follow_at(&ctx, due - Duration::from_millis(1));
        assert!(panel.follow_read.is_none());
        assert_eq!(
            panel.follow_notices.len(),
            1,
            "Amp Setups does not request a read"
        );
        assert_eq!(panel.snapshot.library[&amp.address()].name(), "Old amp");
        assert_eq!(panel.snapshot.library[&fx.address()].name(), "Old FX");

        panel.poll_follow_at(&ctx, due);
        assert!(panel.follow_read.is_some());
        let deadline = Instant::now() + Duration::from_secs(2);
        while panel.follow_read.is_some() && Instant::now() < deadline {
            panel.poll_follow_at(&ctx, due);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            panel.snapshot.library[&fx.address()].name(),
            "Saved FX",
            "Follow status: {:?}",
            panel.message
        );
        assert!(!pending.load(Ordering::Acquire));
        drop(stop);
        receiver.join().unwrap();
        assert_eq!(writes.load(Ordering::Acquire), 1);
    });
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn ordered_save_during_guitar_foreground_waits_then_clears_matching_draft() {
    use line6_devices::{
        gate::{GatePolicy, Operation},
        session::{Link, Path, Quiet, Session},
    };
    struct AllowEdit;
    impl GatePolicy for AllowEdit {
        fn allows(&self, _: Operation) -> bool {
            true
        }
    }
    struct GuitarWire<'a>(&'a std::sync::Mutex<Vec<Vec<u8>>>);
    impl Link for GuitarWire<'_> {
        fn path(&self) -> Path {
            Path::VariaxViaPodxt
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.0.lock().unwrap().push(bytes.to_vec());
            Ok(())
        }
        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }
        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }
        fn pause(&mut self, _: Duration) {}
    }
    struct Gated<'a> {
        inner: FakeLink<'a>,
        active: &'a AtomicBool,
    }
    impl Link for Gated<'_> {
        fn path(&self) -> Path {
            self.inner.path()
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.inner.write(bytes)
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            if !self.active.load(Ordering::Acquire) {
                std::thread::yield_now();
                return Ok(None);
            }
            self.inner.read(wait)
        }
        fn check_receive_continuity(&mut self) -> Result<(), String> {
            self.inner.check_receive_continuity()
        }
        fn elapsed(&self) -> Duration {
            self.inner.elapsed()
        }
        fn pause(&mut self, duration: Duration) {
            self.inner.pause(duration);
        }
    }
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let mut panel = LivePanel::default();
    assert!(panel.set_device(app.tabs.entries[0].device.as_ref()));
    let original = buffer("Playing", 0);
    panel.editor.accept_follow(original.clone());
    panel.accept_editor_read(original.clone(), &ctx);
    panel.initial_refresh = false;
    let mut edited = original.clone();
    edited.tone.raw[39 + usize::from(podxt::Control::Drive.cc())] ^= 1;
    panel.editor.accept_follow_edit(edited.clone(), true);
    panel.update_playing(edited.clone());
    assert!(panel.channel_draft(edited.channel).is_some());
    let endpoint = panel.device.clone().unwrap();
    let ingress = Arc::clone(&panel.save_ingress);
    panel.editor.ordered_ingress = Some(Arc::clone(&ingress));
    let pending = Arc::clone(&panel.editor.reply_pending);
    let stop = AtomicBool::new(false);
    let active = AtomicBool::new(false);
    let guitar_writes = std::sync::Mutex::new(Vec::new());
    let writes = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let receiver = scope.spawn(|| {
            let held = Cell::new(true);
            let clock = Cell::new(Duration::ZERO);
            let sent = Cell::new(0);
            let slot = edited.channel;
            let link = Gated {
                inner: FakeLink {
                    held: &held,
                    time: &clock,
                    writes: &sent,
                    script: [(PodxtRequest::Stored(slot), edited.tone.raw.clone())].into(),
                    reply: Some(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, slot.index() as u8, 0xf7]),
                },
                active: &active,
            };
            detection::ordered::run_fixture_with_companion(
                &endpoint.attachment,
                &ingress,
                &pending,
                link,
                || stop.load(Ordering::Acquire),
                |link| {
                    writes.store(link.inner.writes.get(), Ordering::Release);
                    Ok(())
                },
                detection::ordered::Companion {
                    serve: |cancelled: &dyn Fn() -> bool| {
                        let mut wire = GuitarWire(&guitar_writes);
                        let mut quiet = Quiet;
                        let mut session = Session::new(&mut wire, &AllowEdit, &mut quiet);
                        variax_workbench::variax_live_buffer::send_tone_connected(
                            &mut session,
                            0.5,
                            cancelled,
                        )?;
                        active.store(true, Ordering::Release);
                        while !cancelled() {
                            std::thread::yield_now();
                        }
                        Ok(())
                    },
                    stop: || {},
                    presence: |_| {},
                },
            )
            .unwrap();
        });
        struct Stop<'a>(&'a AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let guard = Stop(&stop);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            panel.follow_notices.extend(ingress.take_follow());
            if !panel.follow_notices.is_empty() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "save notice did not arrive during guitar check"
            );
            std::thread::yield_now();
        }
        assert!(active.load(Ordering::Acquire));
        assert_eq!(*guitar_writes.lock().unwrap(), [vec![0xb0, 79, 63]]);
        let at = panel.follow_notices.front().unwrap().0;
        let due = at + Duration::from_millis(2500);
        panel.poll_follow_at(&ctx, due - Duration::from_millis(1));
        assert!(panel.follow_read.is_none());
        assert!(panel.channel_draft(edited.channel).is_some());
        panel.poll_follow_at(&ctx, due);
        assert!(panel.follow_read.is_some());
        while panel.follow_read.is_some() && Instant::now() < deadline {
            panel.poll_follow_at(&ctx, due);
            std::thread::yield_now();
        }
        assert!(panel.follow_read.is_none());
        assert!(panel.channel_draft(edited.channel).is_none());
        drop(guard);
        receiver.join().unwrap();
        assert_eq!(writes.load(Ordering::Acquire), 1);
    });
}

#[test]
fn physical_controls_mark_local_drafts_and_a_tone_save_synchronizes_the_destination() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let mut panel = LivePanel::default();
    assert!(panel.set_device(app.tabs.entries[0].device.as_ref()));
    let initial = buffer("Initial", 0);
    let saved = buffer("Saved", 1);
    let amp = Location::new(BankKind::AmpSetups, 0).unwrap();
    panel
        .snapshot
        .library
        .insert(saved.channel.address(), saved.tone.clone());
    panel
        .snapshot
        .library
        .insert(amp.address(), valid_dump("Amp name"));
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial.clone(), &ctx);
    panel.initial_refresh = false;

    let listener = panel.save_ingress.begin();
    listener.observe_follow(podxt::FollowNotice::Controller(7, 66), Instant::now());
    panel.poll_follow(&ctx);
    assert_eq!(panel.snapshot.tone.as_ref().unwrap().cc(7), 66);
    assert!(panel.editor.draft(initial.channel).is_none());

    for notice in [
        podxt::FollowNotice::Controller(13, 50),
        podxt::FollowNotice::Controller(69, 64),
        podxt::FollowNotice::Clip,
        podxt::FollowNotice::Save(amp),
        podxt::FollowNotice::Channel(saved.channel),
    ] {
        listener.observe_follow(notice, Instant::now());
    }
    panel.poll_follow(&ctx);
    assert_eq!(panel.playing_channel(), Some(saved.channel));
    assert!(panel.snapshot.tuner_mode && panel.snapshot.clip.is_some());
    let amp_setup = panel.stored_tone(amp).unwrap();
    assert_eq!(amp_setup.name(), "Amp name");
    assert_eq!(amp_setup.cc(13), 50);
    assert_eq!(panel.device_requests, 0);
    assert!(panel.editor.draft(initial.channel).is_some());
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&saved.tone));

    panel.apply_follow_update(
        ReadUpdate::Controller {
            number: 13,
            value: 15,
        },
        Instant::now(),
    );
    let read = valid_dump("Hardware name");
    panel.apply_follow_update(
        ReadUpdate::Stored(podxt::StoredTone {
            location: initial.channel,
            tone: read,
        }),
        Instant::now(),
    );
    assert_eq!(panel.playing_channel(), Some(initial.channel));
    assert!(panel.editor.draft(initial.channel).is_none());
    assert!(panel.editor.draft(saved.channel).is_some());
    let playing = panel.snapshot.tone.as_ref().unwrap();
    assert_eq!(playing.name(), "Hardware name");
    assert_eq!(playing.cc(13), 15);
}

#[test]
fn rapid_short_programs_discard_superseded_controls_without_dropping_wrapped_notices() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let mut panel = LivePanel::default();
    assert!(panel.set_device(app.tabs.entries[0].device.as_ref()));
    let initial = buffer("Initial", 0);
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial, &ctx);
    panel.initial_refresh = false;
    let slots = [buffer("A", 1), buffer("B", 2), buffer("C", 3)];
    for slot in &slots {
        panel
            .snapshot
            .library
            .insert(slot.channel.address(), slot.tone.clone());
    }
    let listener = panel.save_ingress.begin();
    for notice in [
        podxt::FollowNotice::Channel(slots[0].channel),
        podxt::FollowNotice::Channel(slots[1].channel),
        podxt::FollowNotice::Controller(13, 50),
        podxt::FollowNotice::Channel(slots[2].channel),
        podxt::FollowNotice::WrappedController(13, 17),
    ] {
        listener.observe_follow(notice, Instant::now());
    }
    panel.poll_follow(&ctx);
    assert_eq!(panel.playing_channel(), Some(slots[2].channel));
    assert_eq!(panel.snapshot.tone.as_ref().unwrap().cc(13), 17);
    assert!(panel.editor.draft(slots[1].channel).is_none());
    assert!(panel.editor.draft(slots[2].channel).is_some());
    assert_eq!(panel.device_requests, 0);
}

#[test]
fn the_tweak_pedal_updates_its_selected_parameter_without_requesting_a_dump() {
    let mut tone = valid_dump("Tweak");
    tone.raw[39 + 108] = 4; // Mod speed in the PODxt Live Tweak list
    tone.raw[39 + 51] = 5; // synced to NOTE
    let mut snapshot = Snapshot {
        tone: Some(tone),
        ..Default::default()
    };
    let notice = podxt::FollowNotice::Controller(1, 45);
    assert_eq!(notice.read(), None);
    snapshot.apply(notice.update().unwrap(), Instant::now());
    let tone = snapshot.tone.unwrap();
    assert_eq!((tone.cc(29), tone.cc(61)), (45, 45));
    assert_eq!(tone.cc(51), 5);
    assert_eq!(tone.cc(1), 0);
}

const POLL_TEST_TIMEOUT: Duration = Duration::from_millis(100);

#[test]
fn yielding_while_the_program_is_settling_closes_without_requesting_a_tone() {
    let held = Cell::new(true);
    let rig = FakeLock(&held);
    let writes = Cell::new(0);
    let clock = Cell::new(Duration::ZERO);
    let pending = AtomicBool::new(false);
    let result = follow_on_link(
        || clock.get() >= CHANNEL_SETTLE * 2,
        &pending,
        false,
        &Arc::new(detection::PodxtSaveIngress::default()).begin(),
        |run| {
            run(&mut FakeLink {
                held: &held,
                writes: &writes,
                time: &clock,
                script: VecDeque::new(),
                reply: Some(vec![0xc0, 6]),
            })
        },
        || panic!("normal yield released cleanly"),
    );
    drop(rig);
    assert!(matches!(result, Ok(Outcome::Stopped)));
    assert_eq!(writes.get(), 0);
    assert!(!pending.load(Ordering::Acquire));
}

// Start at the Link boundary. The transport regression covers how an
// interrupt timeout, with or without received bytes, becomes this empty poll.
pub(in crate::editor::podxt_panel::live_panel) fn quiet_poll_then_release(saves: &SaveListener) {
    let held = Cell::new(true);
    let rig = FakeLock(&held);
    let writes = Cell::new(0);
    let clock = Cell::new(Duration::ZERO);
    let pending = AtomicBool::new(false);
    let result = follow_on_link(
        || !clock.get().is_zero(),
        &pending,
        false,
        saves,
        |run| {
            let result = run(&mut FakeLink {
                held: &held,
                writes: &writes,
                time: &clock,
                script: VecDeque::new(),
                reply: None,
            })?;
            assert!(held.get(), "checked close must hold the rig");
            let slot = Location::tone_from_label("2B").unwrap();
            assert!(saves.begin_saved_slot_refresh(slot).is_none());
            Ok(result)
        },
        || panic!("the fake checked release succeeds"),
    );
    drop(rig);
    assert!(matches!(result, Ok(Outcome::Stopped)));
    assert_eq!(writes.get(), 0);
    assert!(!pending.load(Ordering::Acquire));
}

fn program(buffer: EditorBuffer) -> Outcome {
    Outcome::Changed(Update {
        log: None,
        program_target: Some(buffer.channel),
        buffer,
    })
}

fn completion(panel: &mut LivePanel, result: Outcome) {
    let thread = std::thread::spawn(move || Ok(result));
    while !thread.is_finished() {
        std::thread::yield_now();
    }
    panel.follow.worker = Some(Worker {
        log: None,
        device: panel.device.clone().expect("connected fixture"),
        saves: Arc::new(panel.save_ingress.begin()),
        stop: Arc::default(),
        thread: Some(thread),
    });
}

#[test]
fn startup_and_foreground_work_take_priority_and_stale_results_are_discarded() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let device = app.tabs.entries[0].device.as_ref();
    let mut panel = LivePanel::default();
    assert!(panel.set_device(device));
    assert!(panel.resume_live);
    let initial = buffer("Initial", 0);
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial, &ctx);
    assert!(panel.live_editing);
    assert!(!panel.busy());
    panel.initial_refresh = true;
    completion(&mut panel, program(buffer("Stale during startup", 11)));
    assert!(!panel.busy(), "Follow cannot block startup admission");
    panel.poll_follow(&ctx);
    assert_eq!(panel.playing_channel(), Location::tone_from_label("1A"));

    panel.initial_refresh = false;
    completion(&mut panel, Outcome::Yielded);
    panel.poll_follow(&ctx);
    assert!(panel.follow.reconcile);
    assert!(panel.follow.retry_at.is_some());
    assert!(!panel.busy(), "foreground work may acquire the rig");

    completion(&mut panel, program(buffer("Stale after detach", 12)));
    panel.set_device(None);
    panel.set_device(device);
    panel.poll_follow(&ctx);
    assert!(panel.snapshot.tone.is_none());
    assert!(!panel.live_editing);
    assert!(panel.initial_refresh);
}

#[test]
fn revoked_observation_discards_a_checked_follow_result_on_the_same_attachment() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let mut panel = LivePanel::default();
    assert!(panel.set_device(app.tabs.entries[0].device.as_ref()));
    let initial = buffer("Initial", 0);
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial.clone(), &ctx);
    panel.initial_refresh = false;
    completion(&mut panel, program(buffer("Revoked", 127)));
    panel.save_ingress.interrupt();
    assert!(panel.follow.worker.is_some());
    panel.poll_follow(&ctx);
    assert_eq!(panel.playing_channel(), Some(initial.channel));
    assert!(panel.follow.worker.is_none());
}

#[test]
fn save_during_a_download_excludes_only_the_superseded_slot() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let mut panel = LivePanel::default();
    assert!(panel.set_device(app.tabs.entries[0].device.as_ref()));
    panel.initial_refresh = false;
    let slot = Location::tone_from_label("1B").unwrap();
    let original = valid_dump("Previous library");
    panel
        .snapshot
        .library
        .insert(slot.address(), original.clone());

    let listener = panel.save_ingress.begin();
    let captured = Snapshot {
        library: Location::all(&[BankKind::Tones])
            .map(|slot| (slot.address(), valid_dump("Superseded download")))
            .collect(),
        library_count: Some(128),
        library_save_baseline: panel.save_ingress.revision(),
        ..Default::default()
    };
    let thread = std::thread::spawn(|| Ok(()));
    while !thread.is_finished() {
        std::thread::yield_now();
    }
    panel.worker = Some(super::super::Worker {
        log: None,
        command: ReadCommand::ToneBank,
        device: panel.device.clone().unwrap(),
        stop: Arc::default(),
        acquired: Some(Arc::new(AtomicBool::new(true))),
        snapshot: Arc::new(Mutex::new(captured)),
        thread: Some(thread),
    });
    listener.observe(slot);
    panel.poll(&ctx);
    assert!(matches!(
        panel.connection_sync_update(),
        Some(SyncUpdate::Finished(Ok(())))
    ));
    assert_eq!(panel.stored_tone(slot), None);
    assert_eq!(panel.snapshot.library.len(), 127);
}

#[test]
fn edit_mode_preserves_staged_values_and_ignores_a_completed_follow() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    let initial = buffer("Edit base", 17);
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial.clone(), &ctx);
    completion(panel, program(buffer("Stale change", 21)));
    panel.enter_edit();
    panel.editor.stage_test_target(podxt::LiveTarget::Basic(
        Control::Drive,
        podxt::Target::Value(podxt::Value::new(67).unwrap()),
    ));
    panel.poll_follow(&ctx);
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&initial.tone));
    assert_eq!(panel.playing_channel(), Some(initial.channel));
    assert!(panel.has_staged_edits());
    let requests = panel.device_requests;
    panel.enter_live(&ctx, None);
    panel.recall(Location::tone_from_label("6B").unwrap(), &ctx);
    assert!(!panel.resume_live);
    assert_eq!(panel.device_requests, requests + 1); // only the explicit recall attempt
    panel.set_device(None);
    assert!(panel.has_staged_edits());
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&initial.tone));
    panel.discard_staged();
    assert!(!panel.has_staged_edits());
}

#[test]
fn physical_follow_moves_the_library_view_to_the_verified_playing_channel() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    panel.resume_live = true;
    panel.initial_refresh = false;
    let initial = buffer("Initial 1A", 0);
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial, &ctx);
    for slot in Location::all(&[BankKind::Tones]) {
        panel
            .snapshot
            .library
            .insert(slot.address(), valid_dump("Saved"));
    }
    panel.snapshot.library.insert(
        Location::tone_from_label("32D").unwrap().address(),
        valid_dump("Last Saved Row"),
    );
    let saved = panel.save_ingress.begin();
    saved.observe_follow(
        podxt::FollowNotice::Channel(Location::tone_from_label("32D").unwrap()),
        Instant::now(),
    );
    let writes = panel.device_requests;
    let mut visible = String::new();
    for _ in 0..10 {
        visible = stage_frame(&ctx, &mut app);
    }
    assert!(visible.contains("Playing · 32D"), "{visible}");
    assert_eq!(app.podxt().live.device_requests, writes);
    assert!(visible.contains("Last Saved Row"), "{visible}");
    assert_eq!(
        app.podxt().live.playing_channel(),
        Location::tone_from_label("32D")
    );
}

#[test]
fn library_click_routes_to_checked_recall_in_live_and_scroll_never_recalls() {
    use super::super::tests::render_stage;

    fn center(shape: &egui::Shape, label: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| center(shape, label)),
            _ => None,
        }
    }

    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    panel.resume_live = true;
    panel.initial_refresh = false;
    let playing = buffer("Initial", 0);
    panel.editor.accept_follow(playing.clone());
    panel.accept_editor_read(playing, &ctx);
    let slot = Location::tone_from_label("1B").unwrap();
    panel
        .snapshot
        .library
        .insert(slot.address(), valid_dump("Recall Target"));
    let requests = panel.device_requests;
    stage_frame(&ctx, &mut app);
    let frame = render_stage(&ctx, &mut app, vec![]);
    let point = frame
        .shapes
        .iter()
        .find_map(|shape| {
            center(&shape.shape, "1B  Recall Target")
                .filter(|point| shape.clip_rect.contains(*point))
        })
        .expect("visible stored tone row");
    render_stage(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerMoved(point),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -30.0),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(app.podxt().live.device_requests, requests);
    for pressed in [true, false] {
        render_stage(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    assert_eq!(app.podxt().live.device_requests, requests + 1);
    // The checked recall's result, rather than the click, changes the channel.
    assert_eq!(
        app.podxt().live.playing_channel(),
        Location::tone_from_label("1A")
    );
}

#[test]
fn linux_program_reuses_detection_and_waits_for_the_managed_startup_download() {
    let ctx = egui::Context::default();
    let (mut app, presence) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    panel.resume_live = true;
    let initial = buffer("Initial 1A", 0);
    panel.editor.accept_follow(initial.clone());
    panel.accept_editor_read(initial, &ctx);
    let observed_at = Instant::now();
    panel.live_since = Some(observed_at - Duration::from_secs(1));
    panel.initial_refresh = true;
    let previous_requests = panel.device_requests;
    presence
        .notices
        .borrow_mut()
        .push(detection::SimulatedNotice::PodxtProgram(
            detection::SimulatedPodxtProgram {
                channel: 127,
                observed_at: observed_at - CHANNEL_SETTLE,
            },
        ));
    app.next_detection = Instant::now();
    stage_frame(&ctx, &mut app);

    // The real shell detector delivered the same-attachment notice. The
    // startup placeholder reserves priority without counting Follow as busy.
    let mut panel = std::mem::take(&mut app.podxt_mut().live);
    let device = app.tabs.entries[0].device.as_ref().unwrap();
    assert!(panel.linux_follow_due.is_some());
    assert_eq!(panel.device_requests, previous_requests);
    assert!(!panel.busy());

    let (release, wait_for_release) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        wait_for_release
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        Ok(())
    });
    let acquired = Arc::new(AtomicBool::new(false));
    let mut captured = Snapshot {
        library_count: Some(128),
        ..Default::default()
    };
    for location in Location::all(&[BankKind::Tones]) {
        captured
            .library
            .insert(location.address(), valid_dump("Managed download"));
    }
    panel.initial_refresh = false;
    panel.worker = Some(super::super::Worker {
        log: None,
        command: ReadCommand::ToneBank,
        device: device.device.key.clone(),
        stop: Arc::default(),
        acquired: Some(Arc::clone(&acquired)),
        snapshot: Arc::new(Mutex::new(captured)),
        thread: Some(thread),
    });
    assert!(matches!(
        panel.connection_sync_update(),
        Some(SyncUpdate::WaitingForRig)
    ));
    acquired.store(true, Ordering::Release);
    assert!(matches!(
        panel.connection_sync_update(),
        Some(SyncUpdate::Reading(128))
    ));
    panel.poll(&ctx);
    assert_eq!(panel.device_requests, previous_requests);
    assert!(panel.linux_follow_due.is_some());
    assert_ne!(
        panel
            .stored_tone(Location::tone_from_label("1A").unwrap())
            .map(EditBuffer::name)
            .as_deref(),
        Some("Managed download")
    );

    release.send(()).unwrap();
    while !panel
        .worker
        .as_ref()
        .unwrap()
        .thread
        .as_ref()
        .unwrap()
        .is_finished()
    {
        std::thread::yield_now();
    }
    panel.poll(&ctx);
    assert!(matches!(
        panel.connection_sync_update(),
        Some(SyncUpdate::Finished(Ok(())))
    ));
    assert_eq!(panel.device_requests, previous_requests);
    assert_eq!(panel.snapshot.library.len(), 128);

    panel.editor.stage_test_target(podxt::LiveTarget::Basic(
        Control::Drive,
        podxt::Target::Value(podxt::Value::new(67).unwrap()),
    ));
    panel.poll_follow(&ctx);
    assert!(panel.linux_follow_due.is_some());
    assert_eq!(panel.device_requests, previous_requests);
    panel.editor.discard_staged();

    panel.poll_follow(&ctx);
    assert_eq!(panel.device_requests, previous_requests);
    assert!(panel.linux_follow_due.is_none());
    assert_eq!(panel.playing_channel(), Location::tone_from_label("32D"));
    assert_eq!(
        panel.snapshot.tone.as_ref().unwrap().name(),
        "Managed download"
    );
    assert!(panel.take_playing_reveal());
    panel.enter_edit();
    assert!(!panel.set_device(Some(device)));
    panel.poll_follow(&ctx);
    assert_eq!(panel.device_requests, previous_requests);
    panel.resume_live = true;
    panel.accept_editor_read(buffer("Return to Live", 2), &ctx);
    assert!(!panel.set_device(Some(device)));
    assert!(
        panel.linux_follow_due.is_none(),
        "old notices cannot cross a mode change"
    );
}

#[test]
fn dropping_follow_signals_stop_and_defers_the_join_until_release() {
    let stop = Arc::new(AtomicBool::new(false));
    let released = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let worker_released = Arc::clone(&released);
    let (release, wait_for_release) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        wait_for_release
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        assert!(worker_stop.load(Ordering::Acquire));
        worker_released.store(true, Ordering::Release);
        Ok(Outcome::Stopped)
    });
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let panel = &app.podxt().live;
    drop(Worker {
        log: None,
        device: panel.device.clone().expect("connected fixture"),
        saves: Arc::new(panel.save_ingress.begin()),
        stop: Arc::clone(&stop),
        thread: Some(thread),
    });
    assert!(stop.load(Ordering::Acquire));
    assert!(!released.load(Ordering::Acquire));
    release.send(()).unwrap();
    crate::editor::worker_release::wait_after_event_loop();
    assert!(released.load(Ordering::Acquire));
}

#[test]
fn close_and_quit_keep_rendering_while_a_podxt_notification_read_is_stopping() {
    use super::super::connection::with_owned_linux_link;
    use crate::editor::PodxtEditor;
    use std::sync::mpsc;
    use variax_workbench::session_log::{SessionLog, Severity};

    for (quit, release_fails) in [(false, false), (true, false), (true, true)] {
        let ctx = egui::Context::default();
        let (mut app, _) = connected_fixture(&ctx);
        let tab = app.test_editor_id::<PodxtEditor>();
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().to_owned()), Severity::Trace);
        app.session_log_panel.use_log(log.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let released = Arc::new(AtomicBool::new(false));
        let worker_released = Arc::clone(&released);
        let (release, wait_for_release) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let held = Cell::new(true);
            let writes = Cell::new(0);
            let time = Cell::new(Duration::ZERO);
            let result = with_owned_linux_link(
                FakeLink {
                    held: &held,
                    writes: &writes,
                    time: &time,
                    script: VecDeque::new(),
                    reply: None,
                },
                &AtomicBool::new(false),
                Box::new(|_| Err("PODxt read cancelled.".into())),
                |_| {
                    wait_for_release
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    assert!(worker_stop.load(Ordering::Acquire));
                    assert_eq!(writes.get(), 0);
                    assert!(!worker_released.swap(true, Ordering::AcqRel));
                    if release_fails {
                        Err("Synthetic release failed.")
                    } else {
                        Ok(())
                    }
                },
            );
            (result, VecDeque::new())
        });
        app.podxt_mut().live.follow_read = Some(NotificationRead {
            stop: Arc::clone(&stop),
            thread: Some(thread),
        });
        let (frame_returned, wait_for_frame) = mpsc::channel();
        // Unblock the synthetic release even if the UI waits in a join.
        let watchdog = std::thread::spawn(move || {
            let responsive = wait_for_frame.recv_timeout(Duration::from_secs(2)).is_ok();
            release.send(()).unwrap();
            responsive
        });

        if quit {
            app.request_close(&ctx);
        } else {
            app.close_tab(tab, &ctx);
        }
        assert!(!stage_frame(&ctx, &mut app).is_empty());
        let waiting = app.tabs.index(tab).is_some()
            && !app.permit_close
            && app.close_request.is_some()
            && !released.load(Ordering::Acquire);
        let _ = frame_returned.send(());
        assert!(
            watchdog.join().unwrap(),
            "frame blocked while waiting for release"
        );
        assert!(waiting, "closing must wait for the read's checked release");
        assert!(stop.load(Ordering::Acquire));

        let deadline = Instant::now() + Duration::from_secs(2);
        while if quit {
            !app.permit_close
        } else {
            app.tabs.index(tab).is_some()
        } {
            assert!(
                Instant::now() < deadline,
                "close did not finish after release"
            );
            stage_frame(&ctx, &mut app);
            std::thread::yield_now();
        }
        assert!(released.load(Ordering::Acquire));
        drop(guard);
        let rows = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        let releases: Vec<serde_json::Value> = rows
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["category"] == "checked_release" && row["endpoint"] == "podxt")
            .collect();
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0]["success"], !release_fails);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn cancelled_notification_read_discards_the_late_tone_and_notices() {
    enum Scenario {
        Active,
        Cancel,
        Reattach,
    }

    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let attachment = app.tabs.entries[0].device.as_ref();
    let playing = buffer("Original", 0);
    let drive = podxt::Control::Drive.cc();
    let original = playing.tone.cc(drive);
    let edited = original ^ 1;
    let seed_playing = |panel: &mut LivePanel| {
        panel.editor.accept_follow(playing.clone());
        panel.accept_editor_read(playing.clone(), &ctx);
        panel.initial_refresh = false;
        panel.live_editing = true;
    };
    for scenario in [Scenario::Active, Scenario::Cancel, Scenario::Reattach] {
        let mut panel = LivePanel::default();
        assert!(panel.set_device(attachment));
        seed_playing(&mut panel);
        let (finish, wait) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            let mut late = valid_dump("Late tone");
            late.raw[39 + usize::from(drive)] = edited;
            (
                Ok(NotificationUpdate::Read(ReadUpdate::Current(late))),
                [(Instant::now(), podxt::FollowNotice::Clip)].into(),
            )
        });
        panel.follow_read = Some(NotificationRead {
            stop: Arc::default(),
            thread: Some(thread),
        });
        match scenario {
            Scenario::Active => {}
            Scenario::Cancel => panel.cancel(),
            Scenario::Reattach => {
                panel.set_device(None);
                assert!(panel.set_device(attachment));
                seed_playing(&mut panel);
            }
        }
        let cancelled = !matches!(scenario, Scenario::Active);
        assert_eq!(panel.follow_read.as_ref().unwrap().cancelled(), cancelled);
        finish.send(()).unwrap();

        let deadline = Instant::now() + Duration::from_secs(2);
        while panel.follow_read.is_some() {
            assert!(Instant::now() < deadline);
            panel.poll_follow(&ctx);
            std::thread::yield_now();
        }
        let tone = panel.snapshot.tone.as_ref().unwrap();
        assert_eq!(tone.name(), "Original");
        assert_eq!(tone.cc(drive), if cancelled { original } else { edited });
        assert_eq!(panel.follow_notices.is_empty(), cancelled);
    }
}

#[test]
fn dropping_notification_read_defers_the_join_until_after_the_event_loop() {
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let (release, wait) = std::sync::mpsc::channel();
    let (finished, completion) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        wait.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(worker_stop.load(Ordering::Acquire));
        finished.send(()).unwrap();
        (Err("PODxt read cancelled.".into()), VecDeque::new())
    });
    drop(NotificationRead {
        stop: Arc::clone(&stop),
        thread: Some(thread),
    });
    assert!(stop.load(Ordering::Acquire));
    assert!(matches!(
        completion.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    release.send(()).unwrap();
    crate::editor::worker_release::wait_after_event_loop();
    completion.try_recv().unwrap();
}

#[test]
fn windows_reconnect_reads_the_verified_replacement_at_the_same_coordinates() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let tab = app.tabs.entries[0].device.as_mut().unwrap();
    tab.device.key.attachment.routes.podxt_identity = RouteClass::WindowsPodxtUsb;
    tab.device.key.attachment.registry_id = Some(0x8000_0001_0000_0001);
    assert!(!tab.device.key.attachment.is_macos_attachment());
    let mut panel = LivePanel::default();
    panel.editor.use_fake_get();
    assert!(panel.set_device(Some(tab)));
    assert_eq!(panel.attachment_read, Some(PodxtAction::ReadStartupTone));
    assert!(!panel.initial_refresh);
    panel.attachment_read = None;
    let old = panel.device.clone().unwrap();
    panel.set_device(None);
    assert!(panel.attachment_read.is_none());

    tab.device.key.attachment.registry_id = Some(0x8000_0002_0000_0001);
    tab.device.key.attachment.generation += 1;
    tab.device.podxt_identity_in_progress = true;
    assert!(panel.set_device(Some(tab)));
    let new = panel.device.as_ref().unwrap();
    assert_ne!(new, &old);
    assert!(new.same_session_route(&old));
    assert_eq!(panel.attachment_read, Some(PodxtAction::ReadReconnectTone));
    let requests = panel.device_requests;
    panel.poll(&ctx);
    assert_eq!(panel.device_requests, requests);

    tab.device.podxt_identity_in_progress = false;
    assert!(!panel.set_device(Some(tab)));
    panel.poll(&ctx);
    assert_eq!(panel.device_requests, requests + 1);
    assert!(panel.attachment_read.is_none());
    let deadline = Instant::now() + Duration::from_secs(5);
    while panel.editor.busy() {
        assert!(Instant::now() < deadline);
        panel.poll(&ctx);
        std::thread::yield_now();
    }
    assert_eq!(panel.device_requests, requests + 1);
    assert!(panel.snapshot.tone.is_some());
}
