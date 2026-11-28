use super::*;
use std::sync::mpsc;

const WAIT: Duration = Duration::from_secs(5);

struct Wire<'a> {
    owned: FakeLink<'a>,
    passive_ready: Option<mpsc::Sender<()>>,
    save_tail: Option<Vec<u8>>,
}

impl Link for Wire<'_> {
    fn path(&self) -> line6_devices::session::Path {
        self.owned.path()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.owned.write(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if wait == Duration::from_millis(20) {
            if let Some(ready) = self.passive_ready.take() {
                ready.send(()).unwrap();
                return Ok(Some(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1]));
            }
            // Give the actual UI worker time to submit. The passive reader
            // has the start of a save while its tail is still in flight.
            std::thread::sleep(Duration::from_millis(1));
        } else if let Some(tail) = self.save_tail.take() {
            assert_eq!(self.owned.writes.get(), 0, "the identity drain comes first");
            return Ok(Some(tail));
        }
        self.owned.read(wait)
    }

    fn elapsed(&self) -> Duration {
        self.owned.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        self.owned.pause(duration);
    }
}

fn recall_script(
    source: Location,
    playing: &EditBuffer,
    target: Location,
    saved: &EditBuffer,
) -> Vec<(PodxtRequest, Vec<u8>)> {
    let mut script = recall_source(source, playing);
    script.push((PodxtRequest::Stored(source), playing.raw.clone()));
    recall_destination(&mut script, source, playing, target, saved, saved);
    script
}

#[test]
fn sidebar_recall_uses_the_passive_receiver_and_variax_waits_for_checked_close() {
    shared_sidebar_recall(true);
}

#[test]
fn sidebar_recall_rejects_a_shared_receiver_with_uncertain_close() {
    shared_sidebar_recall(false);
}

fn shared_sidebar_recall(clean_close: bool) {
    let ctx = egui::Context::default();
    let (source, target) = recall_pair();
    let playing = valid_dump("Saved 2A");
    let (mut app, _, steps, saved) = recall_fixture(&ctx, &playing, &playing);
    let panel = &app.podxt().live;
    let endpoint = panel.device.clone().unwrap();
    let ingress = Arc::clone(&panel.save_ingress);
    let pending = Arc::clone(&panel.editor.reply_pending);
    let rig = Arc::new(Mutex::new(()));
    let active_intent = Arc::new(AtomicBool::new(false));
    let checked_close = Arc::new(AtomicBool::new(false));
    let mut script = recall_script(source, &playing, target, &saved);
    // The ordinary channel-settle drain receives a second save before the
    // checked playing-tone readback.
    let (_, settle) = script
        .iter_mut()
        .find(|(request, _)| *request == PodxtRequest::Program(target))
        .unwrap();
    *settle = vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, target.index() as u8, 0xf7];
    let (passive, ready) = mpsc::channel();
    let (closing, read_back) = mpsc::channel();
    let (finish, finish_allowed) = mpsc::channel();
    let pod = {
        let ingress = Arc::clone(&ingress);
        let rig = Arc::clone(&rig);
        let active_intent = Arc::clone(&active_intent);
        let checked_close = Arc::clone(&checked_close);
        std::thread::spawn(move || {
            let _rig = rig.lock().unwrap();
            let held = Cell::new(true);
            let time = Cell::new(Duration::ZERO);
            let writes = Cell::new(0);
            let expected = script.len();
            detection::ordered::run_fixture(
                &endpoint.attachment,
                &ingress,
                &pending,
                Wire {
                    owned: FakeLink {
                        held: &held,
                        script: script.into(),
                        reply: None,
                        time: &time,
                        writes: &writes,
                    },
                    passive_ready: Some(passive),
                    save_tail: Some(vec![source.index() as u8, 0xf7]),
                },
                || active_intent.load(Ordering::Acquire),
                |wire| {
                    assert_eq!(writes.get(), expected);
                    assert!(wire.save_tail.is_none());
                    closing.send(()).unwrap();
                    finish_allowed.recv_timeout(WAIT).unwrap();
                    drop(wire);
                    checked_close.store(clean_close, Ordering::Release);
                    if clean_close {
                        Ok(())
                    } else {
                        Err("Fake checked MIDI close failed.".into())
                    }
                },
            );
        })
    };

    ready.recv_timeout(WAIT).unwrap();
    let baseline = ingress.revision();
    click_text(&ctx, &mut app, "2B  Saved 2B");
    read_back.recv_timeout(WAIT).unwrap();
    // Both saves arrived on this descriptor, including the passive fragment.
    // Release invalidates the continuous window before returning the result.
    assert_eq!(ingress.revision(), baseline + 3);
    assert!(ingress.saved_since(baseline));
    assert_eq!(app.podxt().live.playing_channel(), Some(source));
    assert!(app.podxt().live.editor.busy());

    let (requested, request_seen) = mpsc::channel();
    let (acquired, acquisition) = mpsc::channel();
    let variax = std::thread::spawn(move || {
        active_intent.store(true, Ordering::Release);
        requested.send(()).unwrap();
        let _rig = rig.lock().unwrap();
        acquired
            .send(checked_close.load(Ordering::Acquire))
            .unwrap();
    });
    request_seen.recv_timeout(WAIT).unwrap();
    assert!(matches!(
        acquisition.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    finish.send(()).unwrap();
    assert_eq!(acquisition.recv_timeout(WAIT).unwrap(), clean_close);
    pod.join().unwrap();
    variax.join().unwrap();
    finish_action(&ctx, &mut app, &steps);
    if clean_close {
        assert_eq!(app.podxt().live.playing_channel(), Some(target));
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved));
    } else {
        let panel = &app.podxt().live;
        assert_eq!(panel.playing_channel(), Some(source));
        assert_eq!(panel.snapshot.tone.as_ref(), Some(&playing));
        assert!(panel.editor.reply_pending.load(Ordering::Acquire));
    }
}

#[test]
fn sidebar_recall_falls_back_to_owned_link_after_passive_yield() {
    let ctx = egui::Context::default();
    let (source, target) = recall_pair();
    let playing = valid_dump("Saved 2A");
    let (mut app, _, steps, saved) = recall_fixture(&ctx, &playing, &playing);
    let panel = &app.podxt().live;
    let endpoint = panel.device.clone().unwrap();
    let ingress = Arc::clone(&panel.save_ingress);
    let pending = Arc::clone(&panel.editor.reply_pending);
    let yield_now = Arc::new(AtomicBool::new(false));
    let (passive, ready) = mpsc::channel();
    let (released, release) = mpsc::channel();
    let pod = {
        let yield_now = Arc::clone(&yield_now);
        let ingress = Arc::clone(&ingress);
        std::thread::spawn(move || {
            let held = Cell::new(true);
            let time = Cell::new(Duration::ZERO);
            let writes = Cell::new(0);
            detection::ordered::run_fixture(
                &endpoint.attachment,
                &ingress,
                &pending,
                Wire {
                    owned: FakeLink {
                        held: &held,
                        script: VecDeque::new(),
                        reply: None,
                        time: &time,
                        writes: &writes,
                    },
                    passive_ready: Some(passive),
                    save_tail: None,
                },
                || yield_now.load(Ordering::Acquire),
                |wire| {
                    drop(wire);
                    assert_eq!(writes.get(), 0);
                    released.send(()).unwrap();
                    Ok(())
                },
            );
        })
    };
    ready.recv_timeout(WAIT).unwrap();
    let baseline = ingress.revision();
    yield_now.store(true, Ordering::Release);
    release.recv_timeout(WAIT).unwrap();
    pod.join().unwrap();
    assert_eq!(ingress.revision(), baseline + 1);
    assert!(!ingress.saved_since(baseline));

    expect_action(
        &steps,
        Some(target),
        recall_script(source, &playing, target, &saved),
        || Ok(()),
    );
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.playing_channel(), Some(target));
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved));
}

type Requests = Vec<(PodxtRequest, Vec<u8>)>;

struct RetainedWire<'a> {
    link: FakeLink<'a>,
    ready: Option<mpsc::Sender<()>>,
    notifications: mpsc::Receiver<Vec<u8>>,
    overrun: Arc<AtomicBool>,
    acknowledge: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
}

impl Link for RetainedWire<'_> {
    fn path(&self) -> line6_devices::session::Path {
        self.link.path()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        // Hold the first post-selection Edited response while inspecting the UI.
        if self.link.writes.get() == 129 + 5
            && let Some((reached, resume)) = self.acknowledge.take()
        {
            reached.send(()).unwrap();
            resume.recv_timeout(WAIT).unwrap();
        }
        self.link.write(bytes)
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if let Some(ready) = self.ready.take() {
            ready.send(()).unwrap();
        }
        if wait == Duration::from_millis(20) && self.link.reply.is_none() {
            std::thread::sleep(Duration::from_millis(1));
            if let Ok(bytes) = self.notifications.try_recv() {
                return Ok(Some(bytes));
            }
        }
        self.link.read(wait)
    }

    fn check_receive_continuity(&mut self) -> Result<(), String> {
        if self.overrun.load(Ordering::Acquire) {
            Err("Scripted ALSA receive overrun.".into())
        } else {
            Ok(())
        }
    }

    fn elapsed(&self) -> Duration {
        self.link.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        self.link.pause(duration);
    }
}

struct RetainedReceiver {
    yield_now: Arc<AtomicBool>,
    overrun: Arc<AtomicBool>,
    incoming: mpsc::Sender<Vec<u8>>,
    closed: mpsc::Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl RetainedReceiver {
    fn start(
        panel: &LivePanel,
        script: Requests,
        acknowledge: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
    ) -> Self {
        Self::start_with_idle(panel, script, acknowledge, || Ok(false))
    }

    fn start_with_idle(
        panel: &LivePanel,
        script: Requests,
        acknowledge: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
        idle: impl FnMut() -> Result<bool, String> + Send + 'static,
    ) -> Self {
        let endpoint = panel.device.clone().unwrap();
        let ingress = Arc::clone(&panel.save_ingress);
        let pending = Arc::clone(&panel.editor.reply_pending);
        let yield_now = Arc::<AtomicBool>::default();
        let stop = Arc::clone(&yield_now);
        let overrun = Arc::<AtomicBool>::default();
        let continuity = Arc::clone(&overrun);
        let (ready, listening) = mpsc::channel();
        let (incoming, notifications) = mpsc::channel();
        let (did_close, closed) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let held = Cell::new(true);
            let time = Cell::new(Duration::ZERO);
            let writes = Cell::new(0);
            let expected = script.len();
            detection::ordered::run_fixture_with_idle(
                &endpoint.attachment,
                &ingress,
                &pending,
                RetainedWire {
                    link: FakeLink {
                        held: &held,
                        script: script.into(),
                        reply: None,
                        time: &time,
                        writes: &writes,
                    },
                    ready: Some(ready),
                    notifications,
                    overrun: continuity,
                    acknowledge,
                },
                || stop.load(Ordering::Acquire),
                |wire| {
                    assert_eq!(writes.get(), expected);
                    drop(wire);
                    held.set(false);
                    did_close.send(()).unwrap();
                    Ok(())
                },
                idle,
            );
        });
        listening.recv_timeout(WAIT).unwrap();
        Self {
            yield_now,
            overrun,
            incoming,
            closed,
            thread: Some(thread),
        }
    }

    fn finish(mut self) {
        self.yield_now.store(true, Ordering::Release);
        self.closed.recv_timeout(WAIT).unwrap();
        self.thread.take().unwrap().join().unwrap();
    }
}

impl Drop for RetainedReceiver {
    fn drop(&mut self) {
        self.yield_now.store(true, Ordering::Release);
    }
}

fn startup_library(a: &EditBuffer, b: &EditBuffer) -> Requests {
    let (source, target) = recall_pair();
    let default = valid_dump("Other saved tone");
    std::iter::once((
        PodxtRequest::Identity,
        variax_workbench::identity_stage::bridge_reply(),
    ))
    .chain(Location::all(&[BankKind::Tones]).map(|slot| {
        let tone = if slot == source {
            a
        } else if slot == target {
            b
        } else {
            &default
        };
        (PodxtRequest::Stored(slot), tone.raw.clone())
    }))
    .collect()
}

fn download_startup_bank(ctx: &egui::Context, app: &mut Workbench, steps: &RecallSteps) {
    let panel = &mut app.podxt_mut().live;
    panel.test_ordered_bank = true;
    assert_eq!(panel.next_startup(), Some(Startup::Tones));
    panel.start_connection_sync(ctx).unwrap();
    let deadline = Instant::now() + WAIT;
    let panel = &mut app.podxt_mut().live;
    while panel.busy() {
        assert!(
            Instant::now() < deadline,
            "startup bank worker did not complete"
        );
        panel.poll(ctx);
        std::thread::yield_now();
    }
    let update = panel.connection_sync_update();
    assert!(
        matches!(update, Some(SyncUpdate::Finished(Ok(())))),
        "{:?}",
        panel.message
    );
    assert!(steps.lock().unwrap().is_empty());
    assert_eq!(panel.snapshot.library_count, Some(128));
    assert!(!panel.library_needs_verification());
}

#[test]
fn linux_sidebar_uses_one_receiver_from_startup_bank_through_clean_round_trip() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let mut saved_b = valid_dump("Saved 2B");
    saved_b.raw[39 + usize::from(Control::Drive.cc())] = 72;
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let mut script = startup_library(&saved_a, &saved_b);
    script.extend(cached_recall::fast_requests(a, b));
    script.extend(cached_recall::fast_requests(b, a));
    let (reached, wait) = mpsc::channel();
    let (resume, acknowledge) = mpsc::channel();
    let receiver = RetainedReceiver::start(&app.podxt().live, script, Some((reached, acknowledge)));
    download_startup_bank(&ctx, &mut app, &steps);
    let baseline = app.podxt().live.save_ingress.revision();

    click_text(&ctx, &mut app, "2B  Saved 2B");
    wait.recv_timeout(WAIT).unwrap();
    let visible = rendered(
        &ctx,
        &mut app,
        &["Playing · 2A", "Select channel…", "Cancel selection"],
    );
    assert!(!visible.contains("Reading model settings"), "{visible}");
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_a));
    resume.send(()).unwrap();
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.playing_channel(), Some(b));
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));

    click_text(&ctx, &mut app, "2A  Saved 2A");
    finish_action(&ctx, &mut app, &steps);
    let panel = &app.podxt().live;
    assert_eq!(panel.playing_channel(), Some(a));
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&saved_a));
    assert_eq!(panel.save_ingress.revision(), baseline);
    assert!(matches!(
        receiver.closed.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    receiver.finish();
    rendered(&ctx, &mut app, &["Last verified tone · resync required"]);
}

#[test]
fn linux_sidebar_checks_the_addressed_tone_after_a_save_or_overrun() {
    for save in [true, false] {
        let ctx = egui::Context::default();
        let (a, b) = recall_pair();
        let saved_a = valid_dump("Saved 2A");
        let saved_b = valid_dump("Saved 2B");
        let changed_b = valid_dump("New hardware 2B");
        let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
        let checked = recall_script(a, &saved_a, b, &changed_b);
        let mut script = startup_library(&saved_a, &saved_b);
        if save {
            script.extend(checked.clone());
        }
        let receiver = RetainedReceiver::start(&app.podxt().live, script, None);
        download_startup_bank(&ctx, &mut app, &steps);
        if save {
            receiver
                .incoming
                .send(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, b.index() as u8, 0xf7])
                .unwrap();
        } else {
            receiver.overrun.store(true, Ordering::Release);
            receiver.closed.recv_timeout(WAIT).unwrap();
            expect_action(&steps, Some(b), checked, || Ok(()));
        }
        let deadline = Instant::now() + WAIT;
        while !app.podxt().live.library_needs_verification() {
            assert!(Instant::now() < deadline, "the bank proof must expire");
            std::thread::sleep(Duration::from_millis(1));
        }
        rendered(&ctx, &mut app, &["Downloaded names"]);
        click_text(&ctx, &mut app, "2B  Saved 2B");
        finish_action(&ctx, &mut app, &steps);
        assert_eq!(app.podxt().live.playing_channel(), Some(b));
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&changed_b));
        if !save {
            // The overrun already closed the old receiver.
            let mut receiver = receiver;
            receiver.thread.take().unwrap().join().unwrap();
        } else {
            receiver.finish();
        }
    }
}

#[test]
fn linux_sidebar_requires_resync_after_unconfirmed_selection_without_a_second_program() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let saved_b = valid_dump("Saved 2B");
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let mut script = startup_library(&saved_a, &saved_b);
    let mut failed = cached_recall::fast_requests(a, b);
    failed.truncate(4);
    failed.push(recall_channel(a));
    script.extend(failed);
    let receiver = RetainedReceiver::start(&app.podxt().live, script, None);
    download_startup_bank(&ctx, &mut app, &steps);

    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    receiver.finish();
    let panel = &app.podxt().live;
    assert_eq!(panel.playing_channel(), Some(a));
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&saved_a));
    rendered(
        &ctx,
        &mut app,
        &["Last verified tone · resync required", "Read playing tone"],
    );

    let mut actual = recall_source(b, &saved_b);
    actual.extend([recall_packs(), recall_channel(b)]);
    expect_action(&steps, None, actual, || Ok(()));
    click_text(&ctx, &mut app, "Read playing tone");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.playing_channel(), Some(b));
    assert!(!app.podxt().live.playing_unverified());
}

#[test]
fn paired_linux_startup_and_due_guitar_watch_preserve_clean_normal_sidebar_round_trip() {
    let ctx = egui::Context::default();
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-shell-variax-download"), true));
    let mut app = startup_app(&ctx, None);
    app.startup_connection = true;
    let presence = Presence::default();
    presence.attached.set(true);
    presence.guitar_verified.set(true);
    app.detection = Some(DetectionService::new(Box::new(presence.clone())));
    render_stage(&ctx, &mut app, vec![]);

    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let saved_b = valid_dump("Saved 2B");
    let steps = RecallSteps::default();
    {
        let editor = app.podxt_mut();
        editor.table_view_in_test = true;
        editor.live.test_ordered_bank = true;
        editor.live.editor.use_scripted_actions(Arc::clone(&steps));
    }
    let mut startup = recall_source(a, &saved_a);
    startup.extend([recall_packs(), recall_channel(a)]);
    expect_action(&steps, None, startup, || Ok(()));
    presence.identified.set(true);
    app.next_detection = Instant::now();

    let deadline = Instant::now() + WAIT;
    fn guitar(app: &Workbench) -> Option<&crate::editor::tabs::TabEntry> {
        app.tabs
            .entries
            .iter()
            .find(|entry| entry.family.info().id == "variax")
    }
    loop {
        render_stage(&ctx, &mut app, vec![]);
        if guitar(&app).is_some_and(|entry| entry.has_session_library()) {
            break;
        }
        assert!(
            app.podxt().live.worker.is_none(),
            "POD bank started before the guitar sweep"
        );
        assert!(
            Instant::now() < deadline,
            "initial guitar sweep did not complete"
        );
        std::thread::yield_now();
    }

    assert!(
        guitar(&app)
            .unwrap()
            .device
            .as_ref()
            .unwrap()
            .defer_variax_follow
    );
    let panel = &app.podxt().live;
    let attachment = panel.device.clone().unwrap().attachment;
    let watch = app
        .detection
        .as_ref()
        .unwrap()
        .linux_guitar_watch_for_test(&attachment);
    let (checked, outcome) = mpsc::channel();
    let mut script = startup_library(&saved_a, &saved_b);
    script.extend(cached_recall::fast_requests(a, b));
    script.extend(cached_recall::fast_requests(b, a));
    let receiver = RetainedReceiver::start_with_idle(panel, script, None, move || {
        let ran = watch.poll(Instant::now(), || detection::SimulatedOutcome::Finished {
            pod_firmware: None,
            guitar: detection::SimulatedGuitar::Verified("3.10"),
        })?;
        if ran {
            checked.send(()).unwrap();
        }
        Ok(ran)
    });

    let deadline = Instant::now() + WAIT;
    while app.podxt().live.snapshot.complete_tone_bank().is_none() || app.podxt().live.busy() {
        assert!(
            Instant::now() < deadline,
            "the paired POD bank did not complete"
        );
        render_stage(&ctx, &mut app, vec![]);
        std::thread::yield_now();
    }
    app.startup_connection = false;
    app.connections.dismiss();
    app.tabs.active = Some(app.test_editor_id::<crate::editor::PodxtEditor>());
    let revision = app.podxt().live.save_ingress.revision();
    let check_due_probe = |app: &mut Workbench| {
        app.detection
            .as_mut()
            .unwrap()
            .make_linux_guitar_poll_due(&attachment);
        // The retained receiver handles the due deadline. A normal frame
        // then collects the outcome and schedules the next check.
        outcome.recv_timeout(WAIT).unwrap();
        app.next_detection = Instant::now();
        render_stage(&ctx, app, vec![]);
        assert!(guitar(app).unwrap().has_session_library());
        assert_eq!(app.podxt().live.save_ingress.revision(), revision);
        assert!(!app.podxt().live.library_needs_verification());
    };

    check_due_probe(&mut app);
    check_due_probe(&mut app);
    assert_eq!(app.podxt().live.playing_channel(), Some(a));
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
    assert!(
        !guitar(&app)
            .unwrap()
            .device
            .as_ref()
            .unwrap()
            .defer_variax_follow
    );

    check_due_probe(&mut app);

    click_text(&ctx, &mut app, "2A  Saved 2A");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_a));
    assert_eq!(app.podxt().live.playing_channel(), Some(a));
    receiver.finish();
}

#[test]
fn failed_idle_probe_closes_the_receiver_and_ends_cached_coverage() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let saved_b = valid_dump("Saved 2B");
    let changed_b = valid_dump("Checked after failed probe");
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let fail = Arc::<AtomicBool>::default();
    let fail_probe = Arc::clone(&fail);
    let mut receiver = RetainedReceiver::start_with_idle(
        &app.podxt().live,
        startup_library(&saved_a, &saved_b),
        None,
        move || {
            if fail_probe.load(Ordering::Acquire) {
                Err("Fake idle probe lost its attachment proof.".into())
            } else {
                Ok(false)
            }
        },
    );
    download_startup_bank(&ctx, &mut app, &steps);
    fail.store(true, Ordering::Release);
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    assert!(app.podxt().live.library_needs_verification());

    expect_action(
        &steps,
        Some(b),
        recall_script(a, &saved_a, b, &changed_b),
        || Ok(()),
    );
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&changed_b));
}
