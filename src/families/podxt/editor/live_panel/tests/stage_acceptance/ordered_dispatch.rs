mod build_591_log;

use super::*;
use crate::editor::detection::DeviceSupport;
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

#[test]
fn sidebar_recall_falls_back_to_owned_link_after_passive_yield() {
    let ctx = egui::Context::default();
    let (_, target) = recall_pair();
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
        super::cached_recall::fast_requests(target),
        || Ok(()),
    );
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.playing_channel(), Some(target));
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved));
}

type Requests = Vec<(PodxtRequest, Vec<u8>)>;
type HeldSend = (mpsc::Sender<()>, mpsc::Receiver<Result<(), String>>);

struct RetainedWire<'a> {
    link: FakeLink<'a>,
    ready: Option<mpsc::Sender<()>>,
    notifications: mpsc::Receiver<Vec<u8>>,
    overrun: Arc<AtomicBool>,
    wire_writes: Arc<std::sync::atomic::AtomicUsize>,
    acknowledge: Option<HeldSend>,
    mac_interrupt_ingress: bool,
    draft_frames: VecDeque<Vec<u8>>,
    fail_library_write: bool,
    hold_first_write: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
}

impl Link for RetainedWire<'_> {
    fn path(&self) -> line6_devices::session::Path {
        self.link.path()
    }

    fn route_class(&self) -> line6_devices::session::RouteClass {
        use line6_devices::session::RouteClass;
        if self.mac_interrupt_ingress {
            RouteClass::MacPodxtInterrupt
        } else {
            RouteClass::LinuxPodxtRawMidi
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        if let Some((started, resume)) = self.hold_first_write.take() {
            started.send(()).unwrap();
            resume.recv().unwrap();
        }
        if self.fail_library_write {
            return Err("private scripted library failure".into());
        }
        // Hold the first Program Change before it is sent.
        let outcome = if bytes.first() == Some(&0xc0)
            && let Some((reached, resume)) = self.acknowledge.take()
        {
            reached.send(()).unwrap();
            resume.recv_timeout(WAIT).unwrap()
        } else {
            Ok(())
        };
        if bytes.starts_with(&[0xf0, 0, 1, 0x0c, 3, 0x74]) {
            let expected = self
                .draft_frames
                .pop_front()
                .expect("unexpected draft frame");
            assert_eq!(bytes, expected);
        } else {
            self.link.write(bytes)?;
        }
        self.wire_writes.fetch_add(1, Ordering::Release);
        outcome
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

    fn receive(&mut self, wait: Duration) -> Result<line6_devices::session::Receive, String> {
        use line6_devices::session::Receive;
        if self.mac_interrupt_ingress && self.overrun.load(Ordering::Acquire) {
            let (_, slot) = recall_pair();
            return Ok(Receive::Gap {
                prefix: vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, slot.index() as u8, 0xf7],
                reason: "Scripted terminal Mac USB interrupt gap.".into(),
            });
        }
        self.read(wait)
            .map(|packet| packet.map_or(Receive::Deadline, Receive::Packet))
    }

    fn check_receive_continuity(&mut self) -> Result<(), String> {
        if !self.mac_interrupt_ingress && self.overrun.load(Ordering::Acquire) {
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

enum ReceiverFixture {
    Idle(Box<dyn FnMut() -> Result<bool, String> + Send>),
    Shared(Arc<detection::variax_companion::Dispatch>),
}

struct RetainedReceiver {
    yield_now: Arc<AtomicBool>,
    overrun: Arc<AtomicBool>,
    wire_writes: Arc<std::sync::atomic::AtomicUsize>,
    incoming: mpsc::Sender<Vec<u8>>,
    closed: mpsc::Receiver<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[test]
fn edit_offline_preserves_paired_scripted_startup_in_both_orders() {
    const CHILD: &str = "VARIAX_TEST_OFFLINE_PAIRED_568";
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let (_, module) = module_path!().split_once("::").unwrap();
        let exact =
            format!("{module}::edit_offline_preserves_paired_scripted_startup_in_both_orders");
        let output = std::process::Command::new(std::env::args_os().next().unwrap())
            .args(["--exact", &exact, "--nocapture"])
            .env(CHILD, root.path())
            .env("XDG_RUNTIME_DIR", root.path())
            .env("XDG_DATA_HOME", root.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let root = PathBuf::from(std::env::var_os(CHILD).unwrap());
    for pod_finished in [false, true] {
        let ctx = egui::Context::default();
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-shell-variax-download"), true));
        let mut app = startup_app(&ctx, Some(root.join(format!("prefs-{pod_finished}"))));
        app.startup_connection = true;
        let presence = Presence::default();
        presence.attached.set(true);
        presence.guitar_verified.set(true);
        app.detection = Some(DetectionService::new(Box::new(presence.clone())));
        render_stage(&ctx, &mut app, vec![]);
        app.podxt_mut().live.test_ordered_bank = true;
        presence.identified.set(true);
        app.next_detection = Instant::now();
        let deadline = Instant::now() + WAIT;
        while !app.podxt().live.connected()
            || !app
                .tabs
                .entries
                .iter()
                .any(|entry| entry.family.info().id == "variax")
        {
            assert!(Instant::now() < deadline, "devices did not verify");
            render_stage(&ctx, &mut app, vec![]);
        }
        let saved = valid_dump("Saved 2A");
        let other = valid_dump("Saved 2B");
        if !pod_finished {
            assert!(app.podxt().live.busy(), "PODxt sync must be in progress");
            app.apply_connection_action(
                Some(variax_workbench::ui::connections::Action::EditOffline),
                &ctx,
            );
        }
        finish_split_shell_startup(&ctx, &mut app, &saved, &other, false);
        if pod_finished {
            assert!(
                !app.tabs
                    .entries
                    .iter()
                    .any(|entry| entry.family.info().id == "variax" && entry.has_session_library())
            );
            app.apply_connection_action(
                Some(variax_workbench::ui::connections::Action::EditOffline),
                &ctx,
            );
        }
        assert!(!app.startup_connection);
        while !app
            .tabs
            .entries
            .iter()
            .any(|entry| entry.family.info().id == "variax" && entry.has_session_library())
        {
            assert!(Instant::now() < deadline, "guitar library did not finish");
            render_stage(&ctx, &mut app, vec![]);
            std::thread::yield_now();
        }
        assert_eq!(app.podxt().live.snapshot.library_count, Some(299));
        assert_eq!(app.podxt().live.playing_channel(), Some(recall_pair().0));
        assert!(app.podxt().live.snapshot.tone.is_some());
        assert!(app.podxt().live.pending_reply_message().is_none());
        assert!(app.podxt().live.device_ready());
        assert!(app.podxt().live.live_editing);
    }
}

impl RetainedReceiver {
    fn start(panel: &LivePanel, script: Requests, acknowledge: Option<HeldSend>) -> Self {
        Self::start_with_idle(panel, script, acknowledge, || Ok(false))
    }

    fn start_with_idle(
        panel: &LivePanel,
        script: Requests,
        acknowledge: Option<HeldSend>,
        idle: impl FnMut() -> Result<bool, String> + Send + 'static,
    ) -> Self {
        Self::start_worker(
            panel,
            script,
            acknowledge,
            ReceiverFixture::Idle(Box::new(idle)),
            VecDeque::new(),
        )
    }

    fn start_worker(
        panel: &LivePanel,
        script: Requests,
        acknowledge: Option<HeldSend>,
        fixture: ReceiverFixture,
        draft_frames: VecDeque<Vec<u8>>,
    ) -> Self {
        Self::start_worker_with_cleanup(panel, script, acknowledge, fixture, draft_frames, None)
    }

    fn start_worker_with_cleanup(
        panel: &LivePanel,
        script: Requests,
        acknowledge: Option<HeldSend>,
        fixture: ReceiverFixture,
        draft_frames: VecDeque<Vec<u8>>,
        cleanup: Option<(mpsc::Sender<()>, mpsc::Receiver<()>, bool)>,
    ) -> Self {
        let fail_library_write = cleanup.is_some();
        Self::start_worker_controlled(
            panel,
            script,
            acknowledge,
            fixture,
            draft_frames,
            cleanup,
            None,
            fail_library_write,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_worker_controlled(
        panel: &LivePanel,
        script: Requests,
        acknowledge: Option<HeldSend>,
        fixture: ReceiverFixture,
        draft_frames: VecDeque<Vec<u8>>,
        cleanup: Option<(mpsc::Sender<()>, mpsc::Receiver<()>, bool)>,
        hold_first_write: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
        fail_library_write: bool,
    ) -> Self {
        let endpoint = panel.device.clone().unwrap();
        let mac_interrupt_ingress = endpoint.attachment.usb_registry_id().is_some();
        let ingress = Arc::clone(&panel.save_ingress);
        let pending = Arc::clone(&panel.editor.reply_pending);
        let yield_now = Arc::<AtomicBool>::default();
        let stop = Arc::clone(&yield_now);
        let overrun = Arc::<AtomicBool>::default();
        let continuity = Arc::clone(&overrun);
        let wire_writes = Arc::<std::sync::atomic::AtomicUsize>::default();
        let worker_writes = Arc::clone(&wire_writes);
        let (ready, listening) = mpsc::channel();
        let (incoming, notifications) = mpsc::channel();
        let (did_close, closed) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let held = Cell::new(true);
            let time = Cell::new(Duration::ZERO);
            let writes = Cell::new(0);
            let expected = script.len();
            let allow_partial = hold_first_write.is_some();
            let link = RetainedWire {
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
                wire_writes: worker_writes,
                acknowledge,
                mac_interrupt_ingress,
                draft_frames,
                fail_library_write,
                hold_first_write,
            };
            let finish = |wire: RetainedWire<'_>| {
                if !allow_partial {
                    assert_eq!(writes.get(), expected);
                }
                assert!(wire.draft_frames.is_empty());
                drop(wire);
                held.set(false);
                if let Some((started, resume, fail)) = cleanup {
                    started.send(()).unwrap();
                    resume.recv_timeout(WAIT).unwrap();
                    if fail {
                        did_close.send(()).unwrap();
                        return Err("private scripted cleanup failure".into());
                    }
                }
                did_close.send(()).unwrap();
                Ok(())
            };
            let stopping = || stop.load(Ordering::Acquire);
            match fixture {
                ReceiverFixture::Idle(idle) => detection::ordered::run_fixture_with_idle(
                    &endpoint.attachment,
                    &ingress,
                    &pending,
                    link,
                    stopping,
                    finish,
                    idle,
                ),
                ReceiverFixture::Shared(dispatch) => {
                    use line6_devices::device_lock::FollowDeviceLock;
                    let lease = FollowDeviceLock::acquire_passive().unwrap();
                    detection::ordered::run_fixture_with_companion(
                        &endpoint.attachment,
                        &ingress,
                        &pending,
                        link,
                        || stopping() || lease.yield_requested(),
                        finish,
                        detection::ordered::Companion {
                            serve: |cancelled: &dyn Fn() -> bool| {
                                dispatch.serve(&endpoint.attachment, lease.rig(), cancelled)
                            },
                            stop: || dispatch.stop(),
                            presence: |notice| dispatch.observe_presence(notice),
                        },
                    )
                    .unwrap();
                }
            }
        });
        listening.recv_timeout(WAIT).unwrap();
        Self {
            yield_now,
            overrun,
            wire_writes,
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

#[test]
fn tuner_starts_with_cc69_and_reuses_the_receiver_after_stop() {
    let ctx = egui::Context::default();
    let (mut app, _) = current_fixture(&ctx);
    let _log = EditorLog::attach(&ctx, &mut app);
    // Admit the headless toolbar without providing any valid fallback traffic.
    app.podxt_mut().live.test_tuner = Some(TunerScript(VecDeque::new()));
    let panel = &app.podxt().live;
    let stop = Arc::<AtomicBool>::default();
    let stop_after_pair = Arc::clone(&stop);
    let note = podxt::Global::TunerNote;
    let deviation = podxt::Global::TunerDeviation;
    let global = |field: podxt::Global| {
        (
            PodxtRequest::QueryGlobal(field),
            vec![0xf0, 0, 1, 0x0c, 3, 0x56, field.id(), 0, 0, 0, 1, 0xf7],
        )
    };
    let receiver = RetainedReceiver::start(
        panel,
        vec![
            (PodxtRequest::TunerMode(true), vec![]),
            global(note),
            global(deviation),
            (PodxtRequest::TunerMode(false), vec![]),
            (PodxtRequest::TunerMode(true), vec![]),
            (PodxtRequest::QueryGlobal(note), vec![0xb0, 69, 0]),
        ],
        None,
    );
    let endpoint = &panel.device.as_ref().unwrap().attachment;
    let operation = diagnostics::operation(&ctx);
    let result = tuner::run_on_receiver(
        &panel.save_ingress,
        endpoint,
        &stop,
        &panel.editor.reply_pending,
        &operation,
        move |update| {
            let ReadUpdate::Tuner(reading) = update else {
                panic!("expected a tuner reading");
            };
            assert_eq!((reading.note, reading.deviation), (Some(1), Some(1)));
            stop_after_pair.store(true, Ordering::Release);
        },
    );
    assert_eq!(result, Some(Err("PODxt read cancelled.".into())));
    assert_eq!(receiver.wire_writes.load(Ordering::Acquire), 4);
    assert!(receiver.closed.try_recv().is_err());

    click_text(&ctx, &mut app, "Tuner");
    let deadline = Instant::now() + WAIT;
    while app.podxt().live.worker.is_some() {
        render_stage(&ctx, &mut app, vec![]);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(receiver.wire_writes.load(Ordering::Acquire), 6);
    assert!(!app.podxt().live.tuner.is_open());
    assert!(receiver.closed.try_recv().is_err());
    receiver.finish();
}

fn startup_library(a: &EditBuffer, b: &EditBuffer) -> Requests {
    let (source, target) = recall_pair();
    let default = valid_dump("Other saved tone");
    std::iter::once(recall_packs())
        .chain(Location::all(&BankKind::ALL).map(|slot| {
            let tone = if slot == source {
                a
            } else if slot == target {
                b
            } else {
                &default
            };
            (PodxtRequest::Stored(slot), tone.raw.clone())
        }))
        .chain([
            recall_channel(source),
            (
                PodxtRequest::QueryGlobal(podxt::Global::Edited),
                vec![0xf0, 0, 1, 0x0c, 3, 0x56, 28, 0, 0, 0, 0, 0xf7],
            ),
        ])
        .collect()
}

fn finish_split_shell_startup(
    ctx: &egui::Context,
    app: &mut Workbench,
    a: &EditBuffer,
    b: &EditBuffer,
    observe_progress: bool,
) {
    let mut first_script = startup_library(a, b);
    let second_request = first_script.pop().unwrap();
    let expected_writes = first_script.len();
    let (reached, waiting) = mpsc::channel();
    let (resume, release) = mpsc::channel();
    let hold = observe_progress.then_some((reached, release));
    let mut first = RetainedReceiver::start_worker_controlled(
        &app.podxt().live,
        first_script,
        None,
        ReceiverFixture::Idle(Box::new(|| Ok(false))),
        VecDeque::new(),
        None,
        hold,
        false,
    );
    let deadline = Instant::now() + WAIT;
    if observe_progress {
        while waiting.try_recv().is_err() {
            assert!(
                Instant::now() < deadline,
                "first startup request did not start"
            );
            render_stage(ctx, app, vec![]);
            std::thread::yield_now();
        }
        loop {
            assert!(
                Instant::now() < deadline,
                "startup progress was not painted"
            );
            if stage_frame(ctx, app).contains("Model Sync") {
                break;
            }
            std::thread::yield_now();
        }
        resume.send(()).unwrap();
    }

    while first.closed.try_recv().is_err() {
        assert!(
            Instant::now() < deadline,
            "first startup receiver did not release"
        );
        render_stage(ctx, app, vec![]);
        std::thread::yield_now();
    }
    first.thread.take().unwrap().join().unwrap();
    assert_eq!(first.wire_writes.load(Ordering::Acquire), expected_writes);
    let mut second = RetainedReceiver::start(&app.podxt().live, vec![second_request], None);
    while second.closed.try_recv().is_err() {
        assert!(
            Instant::now() < deadline,
            "continuation receiver did not release"
        );
        render_stage(ctx, app, vec![]);
        std::thread::yield_now();
    }
    second.thread.take().unwrap().join().unwrap();
    while app.podxt().live.busy() || app.podxt().live.initial_refresh {
        assert!(
            Instant::now() < deadline,
            "startup continuation did not finish"
        );
        render_stage(ctx, app, vec![]);
        std::thread::yield_now();
    }
}

#[test]
fn split_program_read_releases_ordered_receiver_before_completion() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let saved = valid_dump("Saved tone");
    let other = valid_dump("Other saved tone");
    let mut script = startup_library(&saved, &other);
    script.pop(); // Global 28 belongs to the later continuation.
    let panel = &mut app.podxt_mut().live;
    panel.test_ordered_bank = true;
    let mut receiver = RetainedReceiver::start(panel, script, None);
    let log = CommandLog::begin(&ctx, PodxtAction::RefreshLibrary);
    panel
        .queue_read(ReadCommand::RefreshProgram, &ctx, true, &log)
        .unwrap();
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    let deadline = Instant::now() + WAIT;
    while panel
        .worker
        .as_ref()
        .is_some_and(|worker| !worker.thread.as_ref().unwrap().is_finished())
    {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let snapshot = panel.worker.as_ref().unwrap().snapshot.lock().unwrap();
    assert_eq!(snapshot.refresh_program, Some(Some(recall_pair().0)));
}

#[test]
fn initial_refresh_decides_after_release_and_continues_after_each_choice() {
    for edit_before_read in [false, true] {
        for choice in ["Yes", "No", "Cancel"] {
            let folder = tempfile::tempdir().unwrap();
            let ctx = egui::Context::default();
            let (mut app, _) = connected_fixture(&ctx);
            app.podxt_mut().table_view_in_test = true;
            let path = local_tone(folder.path());
            let original = std::fs::read(&path).unwrap();
            app.podxt_mut()
                .open_stage_startup_file(path.clone(), original.clone())
                .unwrap();
            let edit = |app: &mut Workbench| {
                app.podxt_mut().pod_name = "Edited File".into();
                assert_eq!(app.podxt_mut().apply_pod_name(), Disposition::Applied);
            };
            if edit_before_read {
                edit(&mut app);
            }
            let saved = valid_dump("Saved tone");
            let other = valid_dump("Other saved tone");
            let mut first_script = startup_library(&saved, &other);
            let edited_request = first_script.pop().unwrap();
            let panel = &mut app.podxt_mut().live;
            panel.test_ordered_bank = true;
            panel.initial_refresh = true;
            let mut first = RetainedReceiver::start(panel, first_script, None);
            panel
                .start_connection_sync(&ctx, &diagnostics::operation(&ctx))
                .unwrap();
            first.closed.recv_timeout(WAIT).unwrap();
            first.thread.take().unwrap().join().unwrap();
            if !edit_before_read {
                edit(&mut app);
            }
            let sent = Arc::new(Mutex::new(Vec::new()));
            app.podxt_mut().live.test_patch_capture = Some(Arc::clone(&sent));
            let deadline = Instant::now() + WAIT;
            while !app.podxt().stage_has_pending_document() {
                assert!(Instant::now() < deadline, "save decision did not appear");
                stage_frame(&ctx, &mut app);
                std::thread::yield_now();
            }
            assert!(!app.podxt().stage_is_current());
            assert!(app.podxt().live.save_ingress.initial_refresh_decision());
            assert!(app.podxt_mut().live.connection_sync_update().is_none());
            let mut observed_channel = app.podxt().live.playing_channel();
            let mut selection_changes = 0;
            click_text(&ctx, &mut app, choice);
            if choice == "Yes" {
                stage_frame(&ctx, &mut app);
                click_text(&ctx, &mut app, "Keep name");
            }
            let deadline = Instant::now() + WAIT;
            if choice == "Cancel" {
                while sent.lock().unwrap().is_empty() {
                    assert!(
                        app.podxt().live.worker.is_none(),
                        "edited-state read started before the buffer send"
                    );
                    assert!(Instant::now() < deadline, "buffer send did not start");
                    stage_frame(&ctx, &mut app);
                    std::thread::yield_now();
                }
            }
            let mut second = RetainedReceiver::start(&app.podxt().live, vec![edited_request], None);
            loop {
                stage_frame(&ctx, &mut app);
                let channel = app.podxt().live.playing_channel();
                if channel != observed_channel {
                    selection_changes += 1;
                    observed_channel = channel;
                }
                if let Some(update) = app.podxt_mut().live.connection_sync_update() {
                    match update {
                        SyncUpdate::Finished(Ok(())) => break,
                        SyncUpdate::WaitingForRig | SyncUpdate::Reading(_) => {}
                        _ => panic!("continuation failed for {choice}"),
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "continuation did not finish for {choice}"
                );
                std::thread::yield_now();
            }
            second.closed.recv_timeout(WAIT).unwrap();
            second.thread.take().unwrap().join().unwrap();
            assert_eq!(app.podxt().live.playing_channel(), Some(recall_pair().0));
            assert!(!app.podxt().live.save_ingress.initial_refresh_decision());
            assert!(selection_changes <= 1);
            assert_eq!(app.podxt().stage_is_current(), choice != "Cancel");
            assert_eq!(sent.lock().unwrap().len(), usize::from(choice == "Cancel"));
            assert_eq!(std::fs::read(path).unwrap() == original, choice != "Yes");
        }
    }
}

#[test]
fn initial_refresh_waits_for_checked_release_and_stops_on_release_failure() {
    let folder = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let path = local_tone(folder.path());
    app.podxt_mut()
        .open_stage_startup_file(path.clone(), std::fs::read(path).unwrap())
        .unwrap();
    app.podxt_mut().pod_name = "Edited File".into();
    assert_eq!(app.podxt_mut().apply_pod_name(), Disposition::Applied);
    let mut script = startup_library(&valid_dump("Saved"), &valid_dump("Other"));
    script.pop();
    let (started, waiting) = mpsc::channel();
    let (resume, allowed) = mpsc::channel();
    let panel = &mut app.podxt_mut().live;
    panel.test_ordered_bank = true;
    panel.initial_refresh = true;
    let mut receiver = RetainedReceiver::start_worker_controlled(
        panel,
        script,
        None,
        ReceiverFixture::Idle(Box::new(|| Ok(false))),
        VecDeque::new(),
        Some((started, allowed, true)),
        None,
        false,
    );
    panel
        .start_connection_sync(&ctx, &diagnostics::operation(&ctx))
        .unwrap();
    waiting.recv_timeout(WAIT).unwrap();
    stage_frame(&ctx, &mut app);
    assert!(!app.podxt().stage_has_pending_document());
    assert!(
        app.podxt_mut()
            .live
            .connection_sync_update()
            .is_some_and(|update| matches!(update, SyncUpdate::Reading(_)))
    );
    resume.send(()).unwrap();
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    let deadline = Instant::now() + WAIT;
    loop {
        stage_frame(&ctx, &mut app);
        if let Some(update) = app.podxt_mut().live.connection_sync_update()
            && matches!(update, SyncUpdate::CleanupFailed(_))
        {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(!app.podxt().stage_has_pending_document());
    assert!(app.podxt().live.initial_program_ready.is_none());
    assert!(!app.podxt().live.save_ingress.initial_refresh_decision());
}

#[test]
fn cancelling_initial_sync_between_checked_sessions_releases_the_prompt() {
    let folder = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let path = local_tone(folder.path());
    app.podxt_mut()
        .open_stage_startup_file(path.clone(), std::fs::read(path).unwrap())
        .unwrap();
    app.podxt_mut().pod_name = "Edited File".into();
    assert_eq!(app.podxt_mut().apply_pod_name(), Disposition::Applied);
    let mut script = startup_library(&valid_dump("Saved"), &valid_dump("Other"));
    script.pop();
    let panel = &mut app.podxt_mut().live;
    panel.test_ordered_bank = true;
    panel.initial_refresh = true;
    let mut receiver = RetainedReceiver::start(panel, script, None);
    panel
        .start_connection_sync(&ctx, &diagnostics::operation(&ctx))
        .unwrap();
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    let deadline = Instant::now() + WAIT;
    while !app.podxt().stage_has_pending_document() {
        assert!(Instant::now() < deadline);
        stage_frame(&ctx, &mut app);
    }
    FamilyTab::cancel_connection_sync(app.podxt_mut());
    assert!(!app.podxt().stage_has_pending_document());
    assert!(!app.podxt().live.save_ingress.initial_refresh_decision());
    assert!(matches!(
        app.podxt_mut().live.connection_sync_update(),
        Some(SyncUpdate::Finished(Err(_)))
    ));
}

#[test]
fn split_refresh_prompts_for_dirty_new_tone_but_not_clean_file() {
    for dirty in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let (mut app, _) = connected_fixture(&ctx);
        let path = local_tone(folder.path());
        let bytes = std::fs::read(&path).unwrap();
        if dirty {
            app.podxt_mut().open_stage_document(bytes);
            app.podxt_mut().pod_name = "Dirty new tone".into();
            assert_eq!(app.podxt_mut().apply_pod_name(), Disposition::Applied);
        } else {
            app.podxt_mut()
                .open_stage_startup_file(path, bytes)
                .unwrap();
        }
        let mut script = startup_library(&valid_dump("Saved"), &valid_dump("Other"));
        let continuation = script.pop().unwrap();
        let panel = &mut app.podxt_mut().live;
        panel.test_ordered_bank = true;
        panel.initial_refresh = true;
        let mut first = RetainedReceiver::start(panel, script, None);
        panel
            .start_connection_sync(&ctx, &diagnostics::operation(&ctx))
            .unwrap();
        first.closed.recv_timeout(WAIT).unwrap();
        first.thread.take().unwrap().join().unwrap();
        let mut second = RetainedReceiver::start(&app.podxt().live, vec![continuation], None);
        let deadline = Instant::now() + WAIT;
        if dirty {
            while !app.podxt().stage_has_pending_document() {
                assert!(Instant::now() < deadline);
                stage_frame(&ctx, &mut app);
            }
            click_text(&ctx, &mut app, "No");
        }
        while app.podxt().live.initial_refresh {
            assert!(Instant::now() < deadline);
            stage_frame(&ctx, &mut app);
            if !dirty {
                assert!(!app.podxt().stage_has_pending_document());
            }
            std::thread::yield_now();
        }
        second.closed.recv_timeout(WAIT).unwrap();
        second.thread.take().unwrap().join().unwrap();
        assert!(app.podxt().stage_is_current());
    }
}

#[test]
fn losing_the_attachment_during_the_save_decision_ends_the_sync() {
    let folder = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let path = local_tone(folder.path());
    app.podxt_mut()
        .open_stage_startup_file(path.clone(), std::fs::read(path).unwrap())
        .unwrap();
    app.podxt_mut().pod_name = "Edited File".into();
    assert_eq!(app.podxt_mut().apply_pod_name(), Disposition::Applied);
    let mut script = startup_library(&valid_dump("Saved"), &valid_dump("Other"));
    script.pop();
    let panel = &mut app.podxt_mut().live;
    panel.test_ordered_bank = true;
    panel.initial_refresh = true;
    let mut receiver = RetainedReceiver::start(panel, script, None);
    panel
        .start_connection_sync(&ctx, &diagnostics::operation(&ctx))
        .unwrap();
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    let deadline = Instant::now() + WAIT;
    while !app.podxt().stage_has_pending_document() {
        assert!(Instant::now() < deadline);
        stage_frame(&ctx, &mut app);
    }
    app.podxt_mut().live.set_device(None);
    app.podxt_mut().poll(&ctx);
    assert!(!app.podxt().stage_has_pending_document());
    assert!(matches!(
        app.podxt_mut().live.connection_sync_update(),
        Some(SyncUpdate::Finished(Err(_)))
    ));
}

fn download_retained_bank_for_recall(
    ctx: &egui::Context,
    app: &mut Workbench,
    steps: &RecallSteps,
) -> variax_workbench::session_log::OperationId {
    let panel = &mut app.podxt_mut().live;
    panel.test_ordered_bank = true;
    panel.initial_refresh = true;
    let trace = diagnostics::operation(ctx);
    // The following cache and recall scenarios exercise a retained complete
    // refresh. Initial connection is covered separately with two releases.
    let log = CommandLog {
        operation: trace.clone(),
        action: PodxtAction::RefreshLibrary,
        input: None,
    };
    panel
        .queue_read(ReadCommand::Refresh { initial: true }, ctx, true, &log)
        .unwrap();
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
    assert_eq!(panel.snapshot.library_count, Some(299));
    assert!(!panel.library_needs_verification());
    trace.id()
}

#[test]
fn retained_refresh_imports_edited_controls_as_an_unsynchronized_copy() {
    use crate::editor::podxt_panel::locker::tests::HeadlessLocker;

    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let (source, _) = recall_pair();
    let saved = valid_dump("Saved tone");
    let other = valid_dump("Other saved tone");
    let mut edited = valid_dump("Working-buffer name");
    let drive = 39 + usize::from(Control::Drive.cc());
    edited.raw[drive] = (saved.raw[drive] + 1) & 0x7f;
    let mut script = startup_library(&saved, &other);
    script.last_mut().unwrap().1[10] = 1;
    script.push((PodxtRequest::EditBuffer, edited.raw.clone()));
    let mut manual = startup_library(&saved, &other);
    manual.truncate(manual.len() - 2);
    script.extend(manual);
    let panel = &mut app.podxt_mut().live;
    panel.snapshot = Snapshot::default();
    panel.resume_live = true;
    let receiver = RetainedReceiver::start(panel, script, None);
    let log = EditorLog::attach(&ctx, &mut app);
    let op = download_retained_bank_for_recall(&ctx, &mut app, &RecallSteps::default());

    let panel = &app.podxt().live;
    assert_eq!(panel.playing_channel(), Some(source));
    assert_eq!(panel.stored_tone(source), Some(&saved));
    let playing = panel.snapshot.tone.as_ref().unwrap();
    assert_eq!(playing.name(), "Saved tone");
    assert_eq!(playing.raw[drive], edited.raw[drive]);
    assert_eq!(
        panel.channel_draft(source),
        podxt::TonePayload::from_dump(playing).ok().as_ref()
    );
    assert!(panel.channel_draft_is_imported(source));
    assert!(!panel.initial_refresh);
    assert!(panel.live_editing);
    let before = receiver.wire_writes.load(Ordering::Acquire);

    let locker = HeadlessLocker::new(&ctx);
    locker.click(&ctx, &mut app, false, "Tone Locker");
    locker.click(&ctx, &mut app, true, "Refresh");
    assert!(app.podxt().live.confirm_refresh.is_some());
    locker.click(&ctx, &mut app, true, "No");
    assert!(app.podxt().live.channel_draft_is_imported(source));
    assert_eq!(receiver.wire_writes.load(Ordering::Acquire), before);

    locker.click(&ctx, &mut app, true, "Refresh");
    locker.click(&ctx, &mut app, true, "Yes");
    let deadline = Instant::now() + WAIT;
    while app.podxt().live.busy() {
        assert!(Instant::now() < deadline, "manual refresh did not finish");
        locker.render(&ctx, &mut app, vec![]);
        std::thread::yield_now();
    }
    let panel = &app.podxt().live;
    assert!(panel.channel_draft(source).is_none());
    assert_eq!(panel.snapshot.tone.as_ref(), Some(&saved));
    assert_eq!(receiver.wire_writes.load(Ordering::Acquire), before + 300);
    receiver.finish();

    let id = serde_json::to_value(op).unwrap();
    let rows = log.read(&["Saved tone", "Working-buffer name"]);
    let phases: Vec<_> = rows
        .iter()
        .filter(|row| row["operation"] == id && row["observation"]["podxt"]["event"] == "refresh")
        .map(|row| {
            row["observation"]["podxt"]["phase"]
                .as_str()
                .expect("phase")
        })
        .collect();
    assert_eq!(
        phases,
        [
            "installed_packs",
            "library",
            "current_program",
            "edited_state",
            "edit_buffer"
        ]
    );
}

#[test]
fn held_receiver_replays_the_edited_copy_for_app_and_wire_program_selection() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let saved_b = valid_dump("Saved 2B");
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let mut edited = saved_a.clone();
    edited.raw[39 + usize::from(Control::Drive.cc())] ^= 1;
    let mut script = startup_library(&saved_a, &saved_b);
    script.push((
        PodxtRequest::Program(b),
        vec![0xc0, b.index() as u8, 0xb0, 7, 100],
    ));
    let receiver = RetainedReceiver::start_worker(
        &app.podxt().live,
        script,
        None,
        ReceiverFixture::Idle(Box::new(|| Ok(false))),
        [edited.raw.clone(), edited.raw.clone()].into(),
    );
    download_retained_bank_for_recall(&ctx, &mut app, &steps);
    let baseline = receiver.wire_writes.load(Ordering::Acquire);
    let panel = &mut app.podxt_mut().live;
    let saved = podxt::EditorBuffer {
        channel: a,
        tone: saved_a.clone(),
        packs: Packs(4),
    };
    let draft = podxt::EditorBuffer {
        tone: edited.clone(),
        ..saved.clone()
    };
    panel
        .editor
        .publish_test_edit(panel.device.as_ref().unwrap(), saved, draft.clone());
    panel.update_playing(draft);

    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
    click_text(&ctx, &mut app, "2A !  Saved 2A");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&edited));

    for (slot, expected) in [(b, &saved_b), (a, &edited)] {
        receiver
            .incoming
            .send(vec![0xc0, slot.index() as u8])
            .unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            render_stage(&ctx, &mut app, vec![]);
            let panel = &app.podxt().live;
            if panel.playing_channel() == Some(slot) && !panel.busy() {
                assert_eq!(panel.snapshot.tone.as_ref(), Some(expected));
                break;
            }
            assert!(
                Instant::now() < deadline,
                "observed PC did not select the slot"
            );
            std::thread::yield_now();
        }
    }
    assert_eq!(receiver.wire_writes.load(Ordering::Acquire), baseline + 3);
    assert_eq!(app.podxt().live.stored_tone(a), Some(&saved_a));
    receiver.finish();
}

#[test]
fn linux_sidebar_uses_one_receiver_from_retained_bank_through_clean_round_trip() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let mut saved_b = valid_dump("Saved 2B");
    saved_b.raw[39 + usize::from(Control::Drive.cc())] = 72;
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let log = EditorLog::attach(&ctx, &mut app);
    let mut script = startup_library(&saved_a, &saved_b);
    script.push((
        PodxtRequest::Program(b),
        vec![0xc0, b.index() as u8, 0xb0, 7, 100],
    ));
    script.extend(cached_recall::fast_requests(a));
    let (reached, wait) = mpsc::channel();
    let (resume, acknowledge) = mpsc::channel();
    let receiver = RetainedReceiver::start(&app.podxt().live, script, Some((reached, acknowledge)));
    let startup_operation = download_retained_bank_for_recall(&ctx, &mut app, &steps);
    let baseline = app.podxt().live.save_ingress.revision();

    click_text(&ctx, &mut app, "2B  Saved 2B");
    wait.recv_timeout(WAIT).unwrap();
    let visible = rendered(&ctx, &mut app, &["Playing · 2A"]);
    for label in [
        "Cancel selection",
        "Select channel…",
        "Reading model settings",
    ] {
        assert!(!visible.contains(label), "{visible}");
    }
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_a));
    resume.send(Ok(())).unwrap();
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
    rendered(
        &ctx,
        &mut app,
        &["Playing · 2A", "Downloaded names may be out of date"],
    );

    let rows = log.read(&["Saved 2A", "Saved 2B"]);
    let bank = position(&rows, |row| {
        row["podxt_action"] == "refresh_library" && row["disposition"] == "applied"
    });
    let bank_id = &rows[bank]["operation"];
    assert_eq!(*bank_id, serde_json::to_value(startup_operation).unwrap());
    let summary = rows[..bank]
        .iter()
        .find(|row| row["operation"] == *bank_id && row["category"] == "bulk_read_finished")
        .expect("bulk summary");
    assert_eq!(summary["requests"]["PodxtStoredTone"], 299);
    assert_eq!(summary["replies"]["PodxtTone"], 299);
    assert!(summary["received_bytes"].as_u64().unwrap() > 0);
    let bulk_rows = rows[..bank]
        .iter()
        .filter(|row| {
            row["operation"] == *bank_id
                && (row["category"] == "bulk_read_started"
                    || row["category"] == "bulk_read_finished"
                    || row["observation"]["request_kind"] == "PodxtStoredTone")
        })
        .count();
    assert!(bulk_rows < 20, "{bulk_rows} bulk read records");
    let start = position(&rows, |row| {
        row["operation"] == *bank_id && row["category"] == "bulk_read_started"
    });
    let end = position(&rows, |row| {
        row["operation"] == *bank_id && row["category"] == "bulk_read_finished"
    });
    let transfer_rows = rows[start..=end]
        .iter()
        .filter(|row| row["operation"] == *bank_id)
        .count();
    assert!(
        transfer_rows < 20,
        "{transfer_rows} records during bulk read"
    );
    for target in [a, b] {
        let operation = operation_for(&rows, target);
        assert!(
            operation
                .iter()
                .any(|row| row["category"] == "podxt_save_selection"
                    && row["observer_operation"].is_u64())
        );
        assert!(operation.iter().any(
            |row| row["category"] == "podxt_recall_baseline" && row["target"] == target.index()
        ));
        assert_eq!(operation.iter().filter(|row| program_sent(row)).count(), 1);
        assert!(!operation.iter().any(|row| {
            matches!(
                row["observation"]["stage"].as_str(),
                Some("Poll" | "WaitForReply")
            )
        }));
        if target == b {
            for phase in ["program_echo", "controller_echo"] {
                assert!(
                    operation
                        .iter()
                        .any(|row| row["observation"]["podxt"]["phase"] == phase)
                );
            }
        }
        for evidence in ["retained_route", "cached_slot"] {
            assert!(
                operation
                    .iter()
                    .any(|row| row["reason"] == "sent" && row["evidence"] == evidence)
            );
        }
        assert!(
            !operation
                .iter()
                .any(|row| row["category"] == "checked_release")
        );
    }
}

#[test]
fn linux_sidebar_shows_the_local_copy_after_a_save_or_overrun() {
    for save in [true, false] {
        let ctx = egui::Context::default();
        let (_, b) = recall_pair();
        let saved_a = valid_dump("Saved 2A");
        let saved_b = valid_dump("Saved 2B");
        let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
        let selection = cached_recall::fast_requests(b);
        let mut script = startup_library(&saved_a, &saved_b);
        if save {
            script.extend(selection.clone());
        }
        let receiver = RetainedReceiver::start(&app.podxt().live, script, None);
        download_retained_bank_for_recall(&ctx, &mut app, &steps);
        if save {
            receiver
                .incoming
                .send(vec![0xf0, 0, 1, 0x0c, 3, 0x24, 1, b.index() as u8, 0xf7])
                .unwrap();
        } else {
            receiver.overrun.store(true, Ordering::Release);
            receiver.closed.recv_timeout(WAIT).unwrap();
            expect_action(&steps, Some(b), selection, || Ok(()));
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
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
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
fn linux_sidebar_sends_one_program_without_readback_or_a_reply() {
    let ctx = egui::Context::default();
    let (a, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let saved_b = valid_dump("Saved 2B");
    let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
    let log = EditorLog::attach(&ctx, &mut app);
    let mut script = startup_library(&saved_a, &saved_b);
    script.extend(cached_recall::fast_requests(b));
    let receiver = RetainedReceiver::start(&app.podxt().live, script, None);
    download_retained_bank_for_recall(&ctx, &mut app, &steps);

    assert_eq!(app.podxt().live.playing_channel(), Some(a));
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    rendered(&ctx, &mut app, &["Playing · 2B", "Saved 2B"]);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
    receiver.finish();

    let rows = operation_for(&log.read(&["Saved 2A", "Saved 2B"]), b);
    let sends: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["observation"]["stage"] == "Send" && row["observation"]["outcome"] != "Started"
        })
        .collect();
    assert_eq!(sends.len(), 1);
    assert!(program_sent(sends[0]));
    assert!(!rows.iter().any(|row| {
        matches!(
            row["observation"]["stage"].as_str(),
            Some("Poll" | "WaitForReply")
        )
    }));
    assert!(
        rows.iter()
            .any(|row| row["reason"] == "sent" && row["evidence"] == "cached_slot")
    );
    assert!(!rows.iter().any(|row| row["reason"] == "verified"));
}

#[test]
fn linux_sidebar_leaves_the_playing_tone_visible_on_a_send_failure() {
    use variax_workbench::session_log::Severity;
    for level in [Severity::Trace, Severity::Error] {
        let ctx = egui::Context::default();
        let (a, b) = recall_pair();
        let saved_a = valid_dump("Saved 2A");
        let saved_b = valid_dump("Saved 2B");
        let (mut app, _, steps) = recall_startup(&ctx, &saved_a);
        let log = EditorLog::attach_with_level(&ctx, &mut app, level);
        let mut script = startup_library(&saved_a, &saved_b);
        script.extend(cached_recall::fast_requests(b));
        let (reached, wait) = mpsc::channel();
        let (send_result, acknowledge) = mpsc::channel();
        let receiver =
            RetainedReceiver::start(&app.podxt().live, script, Some((reached, acknowledge)));
        download_retained_bank_for_recall(&ctx, &mut app, &steps);
        click_text(&ctx, &mut app, "2B  Saved 2B");
        wait.recv_timeout(WAIT).unwrap();
        send_result
            .send(Err("Scripted MIDI send failure.".into()))
            .unwrap();
        finish_action(&ctx, &mut app, &steps);
        receiver.finish();

        rendered(
            &ctx,
            &mut app,
            &["Playing · 2A", "Could not send the channel switch."],
        );
        assert_eq!(app.podxt().live.playing_channel(), Some(a));
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_a));
        let records = log.read(&["Saved 2A", "Saved 2B", "Scripted MIDI send failure"]);
        if level == Severity::Error {
            assert!(!records.is_empty());
            assert!(records.iter().all(|row| row["severity"] == "ERROR"));
            assert!(records.iter().any(|row| row["reason"] == "failed"));
            continue;
        }
        let rows = operation_for(&records, b);
        assert!(
            rows.iter()
                .any(|row| row["severity"] == "WARN" && row["observation"]["outcome"] == "Failed")
        );
        assert!(
            rows.iter()
                .any(|row| row["severity"] == "ERROR" && row["reason"] == "failed")
        );
        assert_eq!(
            rows.iter()
                .filter(|row| row["observation"]["stage"] == "Send"
                    && row["observation"]["outcome"] != "Started")
                .count(),
            1
        );
        assert!(
            rows.iter()
                .any(|row| row["observation"]["podxt"]["phase"] == "send"
                    && row["observation"]["outcome"] == "Failed")
        );
        assert!(!rows.iter().any(|row| row["disposition"] == "applied"));
    }
}

#[test]
fn startup_library_failure_waits_for_checked_cleanup_before_painting() {
    use variax_workbench::session_log::{SessionLog, Severity};

    for cleanup_fails in [false, true] {
        let ctx = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(root.path().join("log")), Severity::Trace);
        let mut app = startup_app(&ctx, None);
        app.session_log_panel.use_log(log.clone());
        app.startup_connection = true;
        let presence = Presence::default();
        presence.attached.set(true);
        app.detection = Some(DetectionService::new(Box::new(presence.clone())));
        render_stage(&ctx, &mut app, vec![]);
        app.podxt_mut().live.test_ordered_bank = true;
        presence.identified.set(true);
        app.next_detection = Instant::now();
        let deadline = Instant::now() + WAIT;
        while app.podxt().live.device.is_none() {
            assert!(Instant::now() < deadline);
            render_stage(&ctx, &mut app, vec![]);
        }
        let (started, waiting) = mpsc::channel();
        let (resume, allowed) = mpsc::channel();
        let mut receiver = RetainedReceiver::start_worker_with_cleanup(
            &app.podxt().live,
            vec![],
            None,
            ReceiverFixture::Idle(Box::new(|| Ok(false))),
            VecDeque::new(),
            Some((started, allowed, cleanup_fails)),
        );
        waiting.recv_timeout(WAIT).unwrap();
        let pending = stage_frame(&ctx, &mut app);
        assert!(!pending.contains("Sync failed"), "{pending}");
        assert!(
            !pending.contains("private scripted library failure"),
            "{pending}"
        );
        resume.send(()).unwrap();
        receiver.closed.recv_timeout(WAIT).unwrap();
        receiver.thread.take().unwrap().join().unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let screen = stage_frame(&ctx, &mut app);
            if screen.contains("Sync failed") {
                break;
            }
            assert!(Instant::now() < deadline, "{screen}");
            std::thread::yield_now();
        }
        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let release = position(&rows, |row| row["category"] == "checked_release");
        let failed = position(&rows, |row| {
            row["stage"] == "sweep"
                && matches!(row["outcome"].as_str(), Some("failed" | "cleanup_failed"))
        });
        let card = position(&rows, |row| {
            row["category"] == "connection_card" && row["status"] == "sync_failed"
        });
        assert!(release < failed && failed < card);
        assert_eq!(rows[release]["success"], !cleanup_fails);
        assert_eq!(
            rows[failed]["outcome"],
            if cleanup_fails {
                "cleanup_failed"
            } else {
                "failed"
            }
        );
        assert_eq!(rows[release]["operation"], rows[failed]["operation"]);
        assert_eq!(rows[failed]["operation"], rows[card]["operation"]);
        assert_eq!(rows[failed]["severity"], "ERROR");
        assert!(rows[release]["unix_ms"].as_u64() <= rows[failed]["unix_ms"].as_u64());
        assert!(rows[failed]["unix_ms"].as_u64() <= rows[card]["unix_ms"].as_u64());
        assert!(!text.contains("private scripted"));
    }
}

#[test]
fn quit_during_startup_waits_for_real_editor_scripted_release() {
    let root = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = startup_app(&ctx, Some(root.path().join("preferences")));
    app.startup_connection = true;
    let presence = Presence::default();
    presence.attached.set(true);
    app.detection = Some(DetectionService::new(Box::new(presence.clone())));
    render_stage(&ctx, &mut app, vec![]);
    app.podxt_mut().live.test_ordered_bank = true;
    presence.identified.set(true);
    app.next_detection = Instant::now();
    let deadline = Instant::now() + WAIT;
    while app.podxt().live.device.is_none() {
        assert!(Instant::now() < deadline);
        render_stage(&ctx, &mut app, vec![]);
    }
    let (started, waiting) = mpsc::channel();
    let (resume, allowed) = mpsc::channel();
    let (request_started, request_waiting) = mpsc::channel();
    let (resume_request, request_allowed) = mpsc::channel();
    let saved = valid_dump("Saved tone");
    let other = valid_dump("Other saved tone");
    let mut script = startup_library(&saved, &other);
    script.truncate(1);
    let mut receiver = RetainedReceiver::start_worker_controlled(
        &app.podxt().live,
        script,
        None,
        ReceiverFixture::Idle(Box::new(|| Ok(false))),
        VecDeque::new(),
        Some((started, allowed, false)),
        Some((request_started, request_allowed)),
        false,
    );
    request_waiting.recv_timeout(WAIT).unwrap();
    app.request_close(&ctx);
    render_stage(&ctx, &mut app, vec![]);
    assert!(!app.permit_close, "Quit must wait for the active read");
    resume_request.send(()).unwrap();
    waiting.recv_timeout(WAIT).unwrap();
    render_stage(&ctx, &mut app, vec![]);
    assert!(!app.permit_close, "Quit must wait for checked release");
    resume.send(()).unwrap();
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    let deadline = Instant::now() + WAIT;
    while !app.permit_close {
        assert!(
            Instant::now() < deadline,
            "Quit did not complete after release"
        );
        render_stage(&ctx, &mut app, vec![]);
        std::thread::yield_now();
    }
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
    presence.identified.set(true);
    app.next_detection = Instant::now();

    let deadline = Instant::now() + WAIT;
    fn guitar(app: &Workbench) -> Option<&crate::editor::tabs::TabEntry> {
        app.tabs
            .entries
            .iter()
            .find(|entry| entry.family.info().id == "variax")
    }
    while !app.podxt().live.connected() || guitar(&app).is_none() {
        render_stage(&ctx, &mut app, vec![]);
        assert!(
            guitar(&app).is_none_or(|entry| !entry.has_session_library()),
            "the guitar swept before PODxt Model Sync"
        );
        assert!(Instant::now() < deadline, "startup devices did not verify");
        std::thread::yield_now();
    }
    assert!(app.podxt().live.playing_channel().is_none());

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
    finish_split_shell_startup(&ctx, &mut app, &saved_a, &saved_b, false);
    let mut script = startup_library(&saved_a, &saved_b);
    script.truncate(script.len() - 2);
    script.remove(0);
    script.extend(cached_recall::fast_requests(b));
    script.extend(cached_recall::fast_requests(a));
    let receiver = RetainedReceiver::start_with_idle(&app.podxt().live, script, None, move || {
        let ran = watch.poll(Instant::now(), || {
            detection::SimulatedOutcome::BindingObserved
        })?;
        if ran {
            checked.send(()).unwrap();
        }
        Ok(ran)
    });

    let log = CommandLog::begin(&ctx, PodxtAction::RefreshLibrary);
    app.podxt_mut()
        .live
        .queue_read(ReadCommand::Library, &ctx, false, &log)
        .unwrap();

    let deadline = Instant::now() + WAIT;
    while app.podxt().live.snapshot.complete_tone_bank().is_none() || app.podxt().live.busy() {
        assert!(
            Instant::now() < deadline,
            "the paired POD bank did not complete"
        );
        render_stage(&ctx, &mut app, vec![]);
        if app.podxt().live.snapshot.complete_tone_bank().is_none() {
            assert!(!guitar(&app).unwrap().has_session_library());
        }
        std::thread::yield_now();
    }
    while !guitar(&app).is_some_and(|entry| entry.has_session_library()) {
        assert!(
            Instant::now() < deadline,
            "the deferred guitar sweep did not finish"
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
    let (_, b) = recall_pair();
    let saved_a = valid_dump("Saved 2A");
    let saved_b = valid_dump("Saved 2B");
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
    download_retained_bank_for_recall(&ctx, &mut app, &steps);
    fail.store(true, Ordering::Release);
    receiver.closed.recv_timeout(WAIT).unwrap();
    receiver.thread.take().unwrap().join().unwrap();
    assert!(app.podxt().live.library_needs_verification());

    expect_action(&steps, Some(b), cached_recall::fast_requests(b), || Ok(()));
    click_text(&ctx, &mut app, "2B  Saved 2B");
    finish_action(&ctx, &mut app, &steps);
    assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
}

#[test]
fn late_guitar_sweep_and_preset_follow_keep_the_shared_sidebar_bank() {
    paired_late_guitar(
        "late_guitar_sweep_and_preset_follow_keep_the_shared_sidebar_bank",
        None,
    );
}

#[test]
fn macos_late_guitar_sweep_follow_ram_return_and_cached_sidebar() {
    paired_late_guitar(
        "macos_late_guitar_sweep_follow_ram_return_and_cached_sidebar",
        Some(984),
    );
}

fn paired_late_guitar(test: &str, registry_id: Option<u64>) {
    const CHILD: &str = "VARIAX_TEST_SHARED_EDITOR_RIG";
    if std::env::var_os(CHILD).is_none() {
        let runtime = tempfile::tempdir().unwrap();
        let (_, module) = module_path!().split_once("::").unwrap();
        let executable = std::env::args_os().next().unwrap();
        let exact = format!("{module}::{test}");
        let output = std::process::Command::new(executable)
            .args(["--exact", &exact, "--nocapture"])
            .env(CHILD, runtime.path())
            .env("XDG_RUNTIME_DIR", runtime.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() || !stdout.contains("1 passed") {
            let evidence = runtime.keep();
            panic!(
                "Paired fixture evidence retained at {}\n{stdout}\n{}",
                evidence.display(),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        return;
    }
    assert_eq!(std::env::var_os(CHILD), std::env::var_os("XDG_RUNTIME_DIR"));

    use line6_devices::family::variax::VariaxRequest;
    let follow_start = [
        VariaxRequest::Identity.bytes(),
        vec![0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7],
        VariaxRequest::SessionOn.bytes(),
    ];
    let follow_stop = [
        VariaxRequest::SessionOff.bytes(),
        vec![0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7],
    ];
    for announced in [true, false] {
        let ctx = egui::Context::default();
        let (a, b) = recall_pair();
        let saved_a = valid_dump("Saved 2A");
        let saved_b = valid_dump("Saved 2B");
        let runtime = PathBuf::from(std::env::var_os(CHILD).unwrap());
        let preferences = runtime.join(if announced {
            "announced.conf"
        } else {
            "polled.conf"
        });
        let mut app = startup_app(&ctx, Some(preferences));
        let trace = (announced && registry_id.is_none()).then(|| {
            use variax_workbench::session_log::{SessionLog, Severity};

            let (log, guard) =
                SessionLog::open_lossless_for_test(Some(runtime.join("trace")), Severity::Trace);
            app.session_log_panel.use_log(log.clone());
            (log, guard)
        });
        app.startup_connection = true;
        let presence = Presence::default();
        presence.attached.set(true);
        presence.registry_id.set(registry_id);
        app.detection = Some(DetectionService::new(Box::new(presence.clone())));
        render_stage(&ctx, &mut app, vec![]);

        let steps = RecallSteps::default();
        {
            let editor = app.podxt_mut();
            editor.table_view_in_test = true;
            editor.live.test_ordered_bank = true;
            editor.live.editor.use_scripted_actions(Arc::clone(&steps));
        }
        presence.identified.set(true);
        app.next_detection = Instant::now();
        let deadline = Instant::now() + WAIT;
        while app.podxt().live.device.is_none() {
            assert!(Instant::now() < deadline, "POD-only startup did not verify");
            render_stage(&ctx, &mut app, vec![]);
        }
        assert!(app.podxt().live.playing_channel().is_none());
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-shell-variax-download"), true));
        let panel = &app.podxt().live;
        let parent = panel.device.clone().unwrap().attachment;
        let companion = app
            .detection
            .as_ref()
            .unwrap()
            .variax_companion_for_test(&parent);
        finish_split_shell_startup(&ctx, &mut app, &saved_a, &saved_b, trace.is_some());
        let mut script = startup_library(&saved_a, &saved_b);
        script.truncate(script.len() - 2);
        script.remove(0);
        script.extend(cached_recall::fast_requests(b));
        script.extend(cached_recall::fast_requests(a));
        let mut receiver = RetainedReceiver::start_worker(
            &app.podxt().live,
            script,
            None,
            ReceiverFixture::Shared(Arc::clone(&companion)),
            VecDeque::new(),
        );
        let log = CommandLog::begin(&ctx, PodxtAction::RefreshLibrary);
        app.podxt_mut()
            .live
            .queue_read(ReadCommand::Library, &ctx, false, &log)
            .unwrap();
        let deadline = Instant::now() + WAIT;
        while app.podxt().live.snapshot.complete_tone_bank().is_none() || app.podxt().live.busy() {
            assert!(
                Instant::now() < deadline,
                "POD-only startup bank did not complete"
            );
            render_stage(&ctx, &mut app, vec![]);
            std::thread::yield_now();
        }
        app.startup_connection = false;
        app.connections.dismiss();
        app.tabs.active = Some(app.test_editor_id::<crate::editor::PodxtEditor>());
        assert!(steps.lock().unwrap().is_empty());
        assert!(
            app.tabs
                .entries
                .iter()
                .all(|entry| entry.family.info().id != "variax")
        );
        let baseline = app.podxt().live.save_ingress.revision();

        if announced && registry_id.is_none() {
            companion.fixture_miss_sweeps(2);
        }
        presence.guitar_verified.set(true);
        if announced {
            receiver
                .incoming
                .send(vec![0xf0, 0, 1, 0x0c, 3, 0x11, 0, 0, 0, 1, 0xf7])
                .unwrap();
        } else {
            app.detection
                .as_mut()
                .unwrap()
                .make_linux_guitar_poll_due(&parent);
        }

        let deadline = Instant::now() + WAIT;
        let started = Instant::now();
        loop {
            if Instant::now() >= deadline {
                let tabs: Vec<_> = app
                    .tabs
                    .entries
                    .iter()
                    .map(|entry| {
                        (
                            entry.title(),
                            entry.has_session_library(),
                            entry.editor.busy(),
                        )
                    })
                    .collect();
                panic!(
                    "late guitar sweep or Follow did not start (notice={announced}): {tabs:?}, writes {:?}, coverage {} -> {}, stage {}",
                    companion.fixture_writes(),
                    baseline,
                    app.podxt().live.save_ingress.revision(),
                    stage_frame(&ctx, &mut app)
                );
            }
            app.next_detection = Instant::now();
            render_stage(&ctx, &mut app, vec![]);
            let checked_library = app
                .tabs
                .entries
                .iter()
                .any(|entry| entry.family.info().id == "variax" && entry.has_session_library());
            if checked_library && companion.fixture_writes().ends_with(&follow_start) {
                break;
            }
            std::thread::yield_now();
        }
        let library_reads = companion.fixture_sweeps();
        if announced && registry_id.is_none() {
            assert_eq!(library_reads, [(2, 0, 0), (2, 0, 0), (1, 60, 12)]);
            assert!(started.elapsed() >= Duration::from_millis(1500));
        } else {
            assert_eq!(library_reads, [(1, 60, 12)]);
        }
        let setup = companion.fixture_writes();
        let pod_writes = receiver.wire_writes.load(Ordering::Acquire);
        assert_eq!(pod_writes, 299);
        assert_ne!(app.variax().fixture_selection(), Some((4, 2)));
        companion.fixture_packet(vec![0xc0, 77]);
        let deadline = Instant::now() + WAIT;
        while app.variax().fixture_selection() != Some((4, 2)) {
            if Instant::now() >= deadline {
                let selected = app.variax().fixture_selection();
                app.tabs.active = Some(app.test_editor_id::<crate::editor::VariaxEditor>());
                panic!(
                    "the physical selector did not update the real editor: {selected:?}, writes {:?}, stage {}",
                    companion.fixture_writes(),
                    stage_frame(&ctx, &mut app)
                );
            }
            render_stage(&ctx, &mut app, vec![]);
            std::thread::yield_now();
        }
        assert_eq!(
            companion.fixture_writes(),
            setup,
            "the selector interval sent MIDI"
        );
        assert_eq!(
            receiver.wire_writes.load(Ordering::Acquire),
            pod_writes,
            "the selector interval sent PODxt MIDI"
        );
        assert_eq!(app.podxt().live.save_ingress.revision(), baseline);
        assert!(!app.podxt().live.library_needs_verification());

        if let Some((log, _)) = &trace {
            app.podxt_mut().live.editor.use_session_log(log.clone());
            crate::editor::podxt_panel::diagnostics::use_log(&ctx, log.clone());
        }
        click_text(&ctx, &mut app, "2B  Saved 2B");
        finish_action(&ctx, &mut app, &steps);
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
        click_text(&ctx, &mut app, "2A  Saved 2A");
        finish_action(&ctx, &mut app, &steps);
        assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_a));
        assert_eq!(
            companion.fixture_writes(),
            setup,
            "PODxt recall stopped Variax Follow"
        );
        assert_eq!(app.podxt().live.save_ingress.revision(), baseline);

        if announced {
            let old_guitar = app
                .tabs
                .entries
                .iter()
                .find(|entry| entry.family.info().id == "variax")
                .unwrap()
                .device
                .as_ref()
                .unwrap()
                .device
                .key
                .clone();
            assert!(companion.is_current(&old_guitar));
            let after_round_trip = receiver.wire_writes.load(Ordering::Acquire);

            // A requested check may yield Follow and withdraw control proof
            // without claiming a detach. A routine check leaves Follow running.
            app.connections.dismiss();
            presence.guitar_verified.set(false);
            assert!(
                app.detection
                    .as_mut()
                    .unwrap()
                    .queue_guitar_refresh(&parent, false)
            );
            let deadline = Instant::now() + WAIT;
            loop {
                assert!(Instant::now() < deadline, "the old guitar remained live");
                app.next_detection = Instant::now();
                let screen = stage_frame(&ctx, &mut app);
                assert!(!screen.contains("Device connections"), "{screen}");
                let tab = app
                    .tabs
                    .entries
                    .iter()
                    .find(|entry| entry.family.info().id == "variax")
                    .unwrap()
                    .device
                    .as_ref()
                    .unwrap();
                assert_eq!(tab.device.key, old_guitar);
                if tab.device.support == DeviceSupport::PresenceUncertain {
                    assert!(tab.verified_attachment().is_none());
                    assert!(!companion.is_current(&old_guitar));
                    break;
                }
                std::thread::yield_now();
            }
            assert_eq!(&companion.fixture_writes()[setup.len()..], &follow_stop);
            assert_eq!(app.podxt().live.save_ingress.revision(), baseline);

            // Reverified same key tries Follow again. Its single partial
            // identity retracts proof once more, also without a popup.
            companion.fixture_partial_follow();
            presence.guitar_verified.set(true);
            app.detection
                .as_mut()
                .unwrap()
                .make_linux_guitar_poll_due(&parent);
            let mut expected = setup.clone();
            expected.extend_from_slice(&follow_stop);
            expected.push(VariaxRequest::Identity.bytes());
            let deadline = Instant::now() + WAIT;
            loop {
                assert!(
                    Instant::now() < deadline,
                    "Follow partial reply did not retire proof"
                );
                app.next_detection = Instant::now();
                let screen = stage_frame(&ctx, &mut app);
                assert!(!screen.contains("Device connections"), "{screen}");
                let unverified = app.tabs.entries.iter().any(|entry| {
                    entry.device.as_ref().is_some_and(|tab| {
                        tab.device.key == old_guitar
                            && tab.device.support == DeviceSupport::PresenceUncertain
                            && tab.verified_attachment().is_none()
                    })
                });
                if companion.fixture_writes() == expected
                    && !companion.is_current(&old_guitar)
                    && unverified
                {
                    break;
                }
                std::thread::yield_now();
            }
            app.detection
                .as_mut()
                .unwrap()
                .make_linux_guitar_poll_due(&parent);
            expected.extend_from_slice(&follow_start);
            let deadline = Instant::now() + WAIT;
            while companion.fixture_writes() != expected {
                assert!(
                    Instant::now() < deadline,
                    "Follow did not resume after revalidation"
                );
                app.next_detection = Instant::now();
                render_stage(&ctx, &mut app, vec![]);
                std::thread::yield_now();
            }
            assert!(companion.is_current(&old_guitar));
            assert_eq!(app.variax().fixture_selection(), Some((4, 2)));
            assert_eq!(companion.fixture_sweeps(), library_reads);

            // Keep the PODxt receiver open and stop only the guitar replies.
            // Make the detector's deadline due while the held listener checks.
            presence.guitar_verified.set(false);
            companion.fixture_set_follow_silent(true);
            app.detection
                .as_mut()
                .unwrap()
                .make_linux_guitar_poll_due(&parent);
            expected.push(VariaxRequest::Identity.bytes());
            expected.push(VariaxRequest::Identity.bytes());
            let deadline = Instant::now() + WAIT;
            loop {
                assert!(Instant::now() < deadline, "actual detach did not appear");
                app.next_detection = Instant::now();
                render_stage(&ctx, &mut app, vec![]);
                if app.tabs.entries.iter().any(|entry| {
                    entry.device.as_ref().is_some_and(|tab| {
                        tab.device.key == old_guitar && tab.status().contains("Disconnected")
                    })
                }) {
                    break;
                }
            }
            presence.guitar_verified.set(true);
            companion.fixture_set_follow_silent(false);
            app.detection
                .as_mut()
                .unwrap()
                .make_linux_guitar_poll_due(&parent);
            expected.extend_from_slice(&follow_stop);
            expected.extend_from_slice(&follow_start);
            let deadline = Instant::now() + WAIT;
            loop {
                assert!(
                    Instant::now() < deadline,
                    "known guitar did not return with RAM"
                );
                app.next_detection = Instant::now();
                render_stage(&ctx, &mut app, vec![]);
                let recovered = app.tabs.entries.iter().any(|entry| {
                    entry.family.info().id == "variax"
                        && entry.has_session_library()
                        && entry.device.as_ref().is_some_and(|tab| {
                            tab.reuses_session_library()
                                && tab.device.key != old_guitar
                                && companion.is_current(&tab.device.key)
                        })
                });
                if recovered && companion.fixture_writes() == expected {
                    break;
                }
                std::thread::yield_now();
            }
            assert!(!companion.is_current(&old_guitar));
            assert_eq!(companion.fixture_sweeps(), library_reads);
            assert_eq!(app.podxt().live.save_ingress.revision(), baseline);
            assert!(!app.podxt().live.library_needs_verification());
            assert_eq!(
                receiver.wire_writes.load(Ordering::Acquire),
                after_round_trip
            );

            // The real lock API requests a foreground handoff in the isolated
            // directory. Both fake interfaces must close before it acquires.
            let foreground = std::thread::spawn(|| {
                use line6_devices::device_lock::DeviceLock;
                let deadline = Instant::now() + WAIT;
                DeviceLock::acquire_for_download(
                    || Instant::now() >= deadline,
                    &AtomicBool::new(false),
                )
            });
            receiver.closed.recv_timeout(WAIT).unwrap();
            let _rig = foreground.join().unwrap().unwrap();
            assert_eq!(
                &companion.fixture_writes()[expected.len()..],
                &follow_stop,
                "the rig was handed out before checked Follow shutdown"
            );
        } else {
            receiver.overrun.store(true, Ordering::Release);
            receiver.closed.recv_timeout(WAIT).unwrap();
            assert!(app.podxt().live.library_needs_verification());
            expect_action(&steps, Some(b), cached_recall::fast_requests(b), || Ok(()));
            click_text(&ctx, &mut app, "2B  Saved 2B");
            finish_action(&ctx, &mut app, &steps);
            assert_eq!(app.podxt().live.snapshot.tone.as_ref(), Some(&saved_b));
        }
        receiver.thread.take().unwrap().join().unwrap();
        if let Some((log, guard)) = trace {
            drop(guard);
            let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
            check_build_591_trace(&text);
        }
    }
}

fn check_build_591_trace(text: &str) {
    let records: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for overflow in records
        .iter()
        .filter(|record| record["category"] == "queue_overflow")
    {
        for level in ["info", "warn", "error", "critical"] {
            assert_eq!(
                overflow["dropped_by_severity"][level], 0,
                "the paired log dropped protected {level} records: {overflow}"
            );
        }
    }
    let waiting = position(&records, |row| {
        row["endpoint"] == "podxt"
            && row["category"] == "connection_card"
            && row["status"] == "waiting"
    });
    let progress = position(&records, |row| {
        row["endpoint"] == "podxt"
            && row["category"] == "connection_card"
            && row["status"] == "sync_progress"
    });
    let complete = position(&records, |row| {
        row["endpoint"] == "podxt"
            && row["category"] == "connection_card"
            && row["status"] == "sync_complete"
    });
    assert!(waiting < progress && progress < complete);
    assert_eq!(
        records[waiting]["operation"],
        records[progress]["operation"]
    );
    assert_eq!(
        records[progress]["operation"],
        records[complete]["operation"]
    );
    assert_eq!(records[progress]["total"], 299);
    assert_eq!(records[waiting]["severity"], "INFO");
    assert_eq!(records[progress]["severity"], "DEBUG");
    assert_eq!(records[complete]["severity"], "INFO");
    let interrupted = position(&records, |row| {
        row["outcome"] == "interrupted" && row["reason"] == "superseded_by_verification"
    });
    let holder = &records[interrupted]["operation"];
    let requester = &records[interrupted]["caused_by"];
    let waiting_for_holder = position(&records, |row| {
        row["category"] == "route_use"
            && row["state"] == "waiting"
            && row["holder_operation"] == *holder
            && row["operation"] == *requester
    });
    let recovered = position(&records, |row| {
        row["outcome"] == "recovered" && row["caused_by"] == *holder
    });
    assert!(waiting_for_holder < interrupted && interrupted < recovered);
    assert_eq!(records[interrupted]["severity"], "WARN");
    assert_eq!(records[recovered]["severity"], "INFO");
    let (a, b) = recall_pair();
    for target in [a, b] {
        let operation = operation_for(&records, target);
        let send = position(&operation, program_sent);
        let cached = position(&operation, |row| {
            row["reason"] == "sent" && row["evidence"] == "cached_slot"
        });
        let applied = position(&operation, |row| {
            row["control"] == "podxt_channel" && row["disposition"] == "applied"
        });
        assert_eq!(operation.iter().filter(|row| program_sent(row)).count(), 1);
        assert!(send < cached && cached < applied);
        assert_eq!(
            operation[send]["observation"]["route"],
            "linux_podxt_raw_midi"
        );
        assert!(operation[send]["observation"]["duration_ms"].is_number());
        assert!(
            operation
                .iter()
                .all(|row| row["session_id"] == records[waiting]["session_id"])
        );
    }
    let events: Vec<_> = records
        .into_iter()
        .filter(|record| record["endpoint"] == "variax")
        .collect();
    let index = |stage, outcome| {
        events
            .iter()
            .position(|event| event["stage"] == stage && event["outcome"] == outcome)
            .expect("connection event missing")
    };
    let retries: Vec<_> = events
        .iter()
        .enumerate()
        .filter(|(_, event)| event["stage"] == "sweep" && event["outcome"] == "retry_scheduled")
        .collect();
    assert_eq!(retries.len(), 2);
    for (offset, &(retry_index, retry)) in retries.iter().enumerate() {
        assert_eq!(retry["reason"], "identity_incomplete_second_reply");
        assert_eq!(retry["severity"], "INFO");
        assert!(retry["retry"]["delay_ms"].as_u64().is_some_and(|ms| ms > 0));
        assert_eq!(retry["route"], "linux_variax_via_podxt_usb");
        assert_eq!(retry["retry"]["attempt"], offset + 2);
        let sends: Vec<_> = events
            .iter()
            .filter(|event| {
                event["operation"] == retry["operation"]
                    && event["observation"]["stage"] == "Send"
                    && event["observation"]["request_kind"] == "Identity"
                    && event["observation"]["outcome"] == "Sent"
            })
            .collect();
        assert_eq!(sends.len(), 2);
        assert_ne!(
            sends[0]["observation"]["sequence"],
            sends[1]["observation"]["sequence"]
        );

        let observations = events[..retry_index]
            .iter()
            .filter(|event| event["operation"] == retry["operation"])
            .map(|event| &event["observation"])
            .collect::<Vec<_>>();
        assert!(observations.iter().any(|event| {
            event["variax"]["operation"] == "Preflight" && event["outcome"] == "Incomplete"
        }));
        assert!(events[..retry_index].iter().any(|event| {
            event["operation"] == retry["operation"]
                && event["observation"]["variax"]["operation"] == "Preflight"
                && event["observation"]["outcome"] == "Incomplete"
                && event["severity"] == "WARN"
        }));
        assert!(
            observations
                .iter()
                .any(|event| { event["stage"] == "Release" && event["outcome"] == "Succeeded" })
        );
    }

    let fresh = index("sweep", "fresh_library");
    let verified = events[fresh + 1..]
        .iter()
        .find(|event| {
            event["stage"] == "publication"
                && event["outcome"] == "verified"
                && event["operation"] == events[fresh]["operation"]
        })
        .expect("checked result published");
    assert_eq!(verified["session_id"], events[fresh]["session_id"]);
    let fetch_observations = events[..fresh]
        .iter()
        .filter(|event| event["operation"] == events[fresh]["operation"])
        .map(|event| &event["observation"])
        .collect::<Vec<_>>();
    assert!(fetch_observations.iter().any(|event| {
        event["variax"]["operation"] == "LibrarySweep"
            && event["variax"]["counts"]["presets"] == 60
            && event["variax"]["counts"]["bank_names"] == 12
    }));
    assert!(
        fetch_observations
            .iter()
            .any(|event| { event["stage"] == "Release" && event["outcome"] == "Succeeded" })
    );

    let playback: Vec<_> = fetch_observations
        .iter()
        .filter_map(|event| {
            let kind = event["variax"]["operation"].as_str()?;
            (event["outcome"] == "Sent" && matches!(kind, "DspRestore" | "FullUpload"))
                .then_some(kind)
        })
        .collect();
    assert_eq!(playback, ["DspRestore", "FullUpload", "FullUpload"]);
    assert!(
        fetch_observations
            .iter()
            .all(|event| event["variax"]["operation"] != "PresetReturn")
    );

    let loss = index("follow", "incomplete");
    let waiting = events[..loss]
        .iter()
        .rev()
        .find(|event| {
            event["stage"] == "follow"
                && event["outcome"] == "waiting_for_verification"
                && event["reason"] == "identity_incomplete"
        })
        .expect("Follow preserved its intent");
    assert_eq!(waiting["operation"], events[loss]["operation"]);
    assert!(events[..loss].iter().any(|event| {
        event["operation"] == waiting["operation"]
            && event["observation"]["variax"]["operation"] == "FollowSetup"
            && event["observation"]["variax"]["reason"] == "Incomplete"
    }));
    let resumed = events[loss + 1..]
        .iter()
        .find(|event| event["stage"] == "follow" && event["outcome"] == "resumed")
        .expect("Follow resumed after verification");
    assert_ne!(resumed["operation"], waiting["operation"]);
    assert_eq!(resumed["parent_operation"], waiting["parent_operation"]);

    assert!(events[loss + 1..].iter().any(|event| {
        event["parent_operation"] == waiting["operation"]
            && event["stage"] == "verification"
            && event["outcome"] == "verified"
    }));

    let detached = index("presence", "detached");
    let reused = index("sweep", "session_library_reused");
    assert!(fresh < loss && loss < detached && detached < reused);
    assert_eq!(events[fresh]["operation"], events[reused]["caused_by"]);
    assert_eq!(events[fresh]["session_id"], events[reused]["session_id"]);
    assert!(!text.contains("Saved 2A"));
    assert!(!text.contains("Saved 2B"));
    assert!(!text.contains("8-2.1"));
}
