use super::*;

#[test]
fn refresh_program_snapshot_distinguishes_missing_result_from_no_program() {
    let mut snapshot = Snapshot::default();
    assert_eq!(snapshot.refresh_program, None);
    snapshot.apply(ReadUpdate::RefreshProgram(None), Instant::now());
    assert_eq!(snapshot.refresh_program, Some(None));
    let channel = Location::new(BankKind::Tones, 17).unwrap();
    snapshot.apply(ReadUpdate::RefreshProgram(Some(channel)), Instant::now());
    assert_eq!(snapshot.refresh_program, Some(Some(channel)));
}

#[test]
fn open_pod_file_can_be_edited_and_saved_during_connection_read() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Offline.l6t");
    let tone = pod_preset::PodTone::new_podxt_tone("Offline").unwrap();
    let original = tone.into_bytes();
    std::fs::write(&path, &original).unwrap();
    let editor = app.podxt_mut();
    editor
        .open_stage_startup_file(path.clone(), original.clone())
        .unwrap();
    editor.live.worker = Some(Worker {
        command: ReadCommand::RefreshProgram,
        log: None,
        device: editor.live.device.clone().unwrap(),
        stop: Arc::new(AtomicBool::new(false)),
        snapshot: Arc::new(Mutex::new(Snapshot::default())),
        acquired: Some(Arc::new(AtomicBool::new(true))),
        thread: None,
    });
    editor.live.shared_sync_pending = true;
    assert!(editor.menu_busy());
    assert!(!editor.file_menu_busy());
    editor
        .live
        .start(ReadCommand::Current, &ctx, PodxtCommandInput::Other);
    assert_eq!(
        editor.live.worker.as_ref().unwrap().command,
        ReadCommand::RefreshProgram
    );
    assert!(
        editor
            .live
            .message
            .as_deref()
            .unwrap()
            .contains("unavailable")
    );
    let rows = editor.pod_library.tone(0).unwrap().table_controls(0);
    let row = rows
        .iter()
        .find(|row| row.parameter.key == "DELAY_PREPOST")
        .unwrap();
    editor.edit_stage_value(0, row, if row.bits == Some(0) { 1 } else { 0 });
    assert!(editor.pod_dirty());
    assert!(editor.history_while_busy(variax_workbench::HistoryAction::Undo));
    app.test_action(|editor: &mut PodxtEditor, services| {
        editor.save_stage_command(&ctx, services, false);
    });
    assert_ne!(std::fs::read(&path).unwrap(), original);
    assert!(app.podxt().menu_busy());
}
use crate::editor::detection::{PresenceSource, SimulatedGuitar, SimulatedJob, SimulatedOutcome};
use crate::editor::tests::workbench_frame;
use line6_devices::family::podxt::{EDIT_BUFFER_LEN, PodxtRequest, StoredTone};
use line6_devices::session::{Path as MidiPath, Request};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};
use variax_workbench::device_probe::{
    MetadataError, OsMetadataSource, PODXT_LIVE_USB, SoundCard, SyntheticSysfs, UsbDevice,
};

#[test]
fn dropped_download_worker_is_stopped_and_joined_before_exit() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let device = app.podxt().live.device.clone().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let (finished, received) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        while !stopped.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        finished.send(()).unwrap();
        Ok(())
    });
    drop(Worker {
        command: ReadCommand::ToneBank,
        log: None,
        device,
        stop,
        snapshot: Arc::new(Mutex::new(Snapshot::default())),
        acquired: None,
        thread: Some(thread),
    });
    crate::editor::worker_release::wait_after_event_loop();
    received.recv_timeout(Duration::from_secs(5)).unwrap();
}

fn tone(name: &[u8]) -> EditBuffer {
    let mut frame = vec![0; EDIT_BUFFER_LEN];
    frame[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    frame[7..7 + name.len()].copy_from_slice(name);
    frame[167] = 0xf7;
    EditBuffer::parse(frame).unwrap()
}

#[derive(Clone, Default)]
pub(super) struct Presence {
    attached: Rc<Cell<bool>>,
    identified: Rc<Cell<bool>>,
    guitar_verified: Rc<Cell<bool>>,
    replacement_port: Rc<Cell<bool>>,
    registry_id: Rc<Cell<Option<u64>>>,
    pub(super) notices: Rc<RefCell<Vec<detection::SimulatedNotice>>>,
}

impl OsMetadataSource for Presence {
    fn usb_devices(&self) -> Result<Vec<UsbDevice>, MetadataError> {
        let mut sysfs = SyntheticSysfs::new();
        if self.attached.get() {
            sysfs.add_device(
                if self.replacement_port.get() {
                    "8-3"
                } else {
                    "8-2.1"
                },
                PODXT_LIVE_USB.0,
                PODXT_LIVE_USB.1,
                "PODxt Live",
                &[(0, Some("snd_usb_pod"))],
            );
        }
        sysfs.usb_devices()
    }

    fn sound_cards(&self) -> Result<Vec<SoundCard>, MetadataError> {
        panic!("automatic identity uses the injected result")
    }
}

impl PresenceSource for Presence {
    fn attachment_routes(
        &self,
        device: &variax_workbench::device_probe::UsbDevice,
    ) -> variax_workbench::attachment_key::AttachmentRoutes {
        crate::editor::detection::fixture_routes(self.registry_id.get(), device)
    }

    fn metadata(&self) -> &dyn OsMetadataSource {
        self
    }

    fn usb_address(&self, _: &str) -> Option<u8> {
        Some(10)
    }

    fn usb_registry_id(&self, _: &str) -> Option<u64> {
        self.registry_id.get()
    }

    fn simulated_notices(&self, _: &detection::AttachmentKey) -> Vec<detection::SimulatedNotice> {
        std::mem::take(&mut *self.notices.borrow_mut())
    }

    fn simulated_identity(&self, _: &SimulatedJob) -> Option<SimulatedOutcome> {
        self.identified.get().then_some(SimulatedOutcome::Finished {
            pod_firmware: Some("3.01"),
            guitar: if self.guitar_verified.get() {
                SimulatedGuitar::Verified("3.10")
            } else {
                SimulatedGuitar::Silent
            },
        })
    }
}

#[test]
fn shell_passes_verified_attachment_and_disconnect_cancels_the_worker() {
    let ctx = egui::Context::default();
    let mut app = Workbench::new(
        &ctx,
        EditorDefaults {
            artwork: PathBuf::new(),
            preferences: None,
            startup_panel: None,
        },
    );
    app.theme_polled = Instant::now();
    let presence = Presence::default();
    presence.attached.set(true);
    app.detection = Some(DetectionService::new(Box::new(presence.clone())));
    let frame = |app: &mut Workbench| {
        app.next_detection = Instant::now();
        workbench_frame(&ctx, app, vec![]);
    };

    frame(&mut app);
    assert!(app.podxt().live.visible());
    assert!(app.podxt().live.device.is_none());
    let live = &mut app.podxt_mut().live;
    live.start(ReadCommand::Current, &ctx, PodxtCommandInput::Other);
    assert!(!live.busy());

    presence.identified.set(true);
    frame(&mut app);
    let device = app
        .podxt()
        .live
        .device
        .clone()
        .expect("verified by detection");
    assert!(
        !app.podxt().live.busy(),
        "test build starts no native read after identity"
    );

    let cancel = Arc::new(AtomicBool::new(false));
    let (done, finish) = std::sync::mpsc::channel();
    let snapshot = Snapshot {
        tone: Some(tone(b"Old attachment")),
        ..Snapshot::default()
    };
    app.podxt_mut().live.worker = Some(Worker {
        log: None,
        acquired: None,
        command: ReadCommand::Follow,
        device: device.clone(),
        stop: Arc::clone(&cancel),
        snapshot: Arc::new(Mutex::new(snapshot)),
        thread: Some(std::thread::spawn(move || {
            finish.recv().map_err(|error| error.to_string())
        })),
    });
    assert!(app.podxt().busy());
    let old_reply = Arc::clone(&app.podxt().live.editor.reply_pending);
    old_reply.store(true, Ordering::Release);
    assert!(!app.podxt().live.device_ready());

    presence.attached.set(false);
    frame(&mut app);
    assert!(cancel.load(Ordering::Acquire));
    assert!(app.podxt().live.device.is_none());
    assert!(app.podxt().live.snapshot.tone.is_none());
    done.send(()).unwrap();
    let worker = app.podxt_mut().live.worker.as_mut().unwrap();
    worker.thread.take().unwrap().join().unwrap().unwrap();
    app.podxt_mut().live.worker = None;

    let tab_id = app.tabs.entries[0].id;
    presence.attached.set(true);
    presence.identified.set(false);
    frame(&mut app);
    assert_eq!(app.tabs.entries.len(), 1);
    assert_eq!(app.tabs.entries[0].id, tab_id);
    let tab = app.tabs.entries[0].device.as_ref().unwrap();
    assert_eq!(tab.connection, tabs::Connection::Disconnected);
    assert_eq!(tab.device.key, device);

    presence.identified.set(true);
    frame(&mut app);
    assert_eq!(app.tabs.entries.len(), 1);
    assert_eq!(app.tabs.entries[0].id, tab_id);
    let tab = app.tabs.entries[0].device.as_ref().unwrap();
    assert_eq!(tab.connection, tabs::Connection::Present);
    assert_ne!(tab.device.key, device);
    assert!(old_reply.load(Ordering::Acquire));
    assert!(app.podxt().live.device_ready());
    assert!(!Arc::ptr_eq(
        &old_reply,
        &app.podxt().live.editor.reply_pending
    ));
    assert_eq!(
        tab.device.support,
        detection::DeviceSupport::Verified("3.01")
    );
    assert!(
        !app.podxt().live.busy(),
        "test build starts no native read after reattachment"
    );
}

pub(super) struct FakeLock<'a>(pub(super) &'a Cell<bool>);

impl Drop for FakeLock<'_> {
    fn drop(&mut self) {
        assert!(self.0.replace(false));
    }
}

pub(super) struct FakeLink<'a> {
    pub(super) held: &'a Cell<bool>,
    pub(super) script: VecDeque<(PodxtRequest, Vec<u8>)>,
    pub(super) reply: Option<Vec<u8>>,
    pub(super) time: &'a Cell<Duration>,
    pub(super) writes: &'a Cell<usize>,
}

impl Link for FakeLink<'_> {
    fn path(&self) -> MidiPath {
        MidiPath::PodxtMidi
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert!(self.held.get(), "request without the rig lock");
        let (request, response) = self.script.pop_front().expect("unexpected request");
        assert_eq!(bytes, request.bytes());
        self.writes.set(self.writes.get() + 1);
        self.reply = Some(response);
        Ok(())
    }

    fn read(&mut self, duration: Duration) -> Result<Option<Vec<u8>>, String> {
        assert!(self.held.get(), "read without the rig lock");
        self.time.set(self.time.get() + duration);
        Ok(self.reply.take())
    }

    fn check_receive_continuity(&mut self) -> Result<(), String> {
        assert!(self.held.get(), "continuity check without the rig lock");
        Ok(())
    }

    fn elapsed(&self) -> Duration {
        self.time.get()
    }

    fn pause(&mut self, duration: Duration) {
        self.time.set(self.time.get() + duration);
    }
}

pub(super) type DirectTransport =
    Box<dyn Fn(Transaction, bool) -> Result<podxt::EditorBuffer, String>>;

pub(super) struct TunerScript(pub VecDeque<(PodxtRequest, Vec<u8>)>);

impl TunerScript {
    pub(super) fn run(
        self,
        stop: &AtomicBool,
        reply_pending: &AtomicBool,
        log: variax_workbench::session_log::Operation,
        mut publish: impl FnMut(ReadUpdate),
    ) -> Result<(), String> {
        let held = Cell::new(false);
        let time = Cell::new(Duration::ZERO);
        let writes = Cell::new(0);
        let expected = self.0.len();
        let result = transaction(
            ReadCommand::Tuner,
            stop,
            reply_pending,
            || {
                assert!(!held.replace(true));
                Ok(FakeLock(&held))
            },
            |_, run| {
                run(&mut FakeLink {
                    held: &held,
                    script: self.0,
                    reply: None,
                    time: &time,
                    writes: &writes,
                })
            },
            |update| {
                assert!(matches!(update, ReadUpdate::Tuner(_)));
                publish(update);
                stop.store(true, Ordering::Release);
            },
            Some(log),
        );
        assert_eq!(writes.get(), expected);
        assert!(!held.get());
        result
    }
}

impl Drop for FakeLink<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.held.get(), "port closed after releasing the rig lock");
            assert!(self.script.is_empty());
        }
    }
}

#[test]
fn transaction_locks_before_open_through_reply_and_port_close() {
    let held = Cell::new(false);
    let writes = Cell::new(0);
    let stop = AtomicBool::new(false);
    transaction(
        ReadCommand::Current,
        &stop,
        &AtomicBool::new(false),
        || {
            assert!(!held.replace(true));
            Ok(FakeLock(&held))
        },
        |_, run| {
            assert!(held.get());
            run(&mut FakeLink {
                held: &held,
                writes: &writes,
                script: VecDeque::from([
                    (
                        PodxtRequest::Identity,
                        variax_workbench::identity_stage::bridge_reply(),
                    ),
                    (PodxtRequest::EditBuffer, tone(b"Offline fixture").raw),
                ]),
                reply: None,
                time: &Cell::new(Duration::ZERO),
            })
        },
        |update| {
            assert!(held.get());
            assert!(
                matches!(update, ReadUpdate::Current(tone) if tone.name() == "Offline fixture")
            );
        },
        None,
    )
    .unwrap();
    assert_eq!(writes.get(), 2);
    assert!(!held.get());

    let busy = transaction(
        ReadCommand::Current,
        &stop,
        &AtomicBool::new(false),
        || Err::<(), _>("Rig busy".into()),
        |_, _| panic!("lock refusal must prevent opening the link"),
        |_| panic!("lock refusal must prevent updates"),
        None,
    );
    assert_eq!(busy, Err("Rig busy".into()));
}

#[test]
fn notifications_update_the_current_snapshot_and_saved_preview_independently() {
    let mut snapshot = Snapshot::default();
    let now = Instant::now();
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    snapshot.apply(ReadUpdate::Current(tone(b"Playing")), now);
    snapshot.apply(
        ReadUpdate::Controller {
            number: 11,
            value: 12,
        },
        now,
    );
    snapshot.apply(
        ReadUpdate::Controller {
            number: 13,
            value: 90,
        },
        now,
    );
    snapshot.apply(ReadUpdate::Clip, now);
    snapshot.apply(ReadUpdate::Tap, now);
    snapshot.apply(ReadUpdate::Channel(slot), now);
    snapshot.apply(
        ReadUpdate::Stored(StoredTone {
            location: slot,
            tone: tone(b"Saved"),
        }),
        now,
    );
    assert_eq!(snapshot.library[&slot.address()].name(), "Saved");
    let current = snapshot.tone.unwrap();
    assert_eq!(current.name(), "Playing");
    assert_eq!(current.cc(12), 12);
    assert_eq!(current.cc(13), 90);
    assert_eq!(snapshot.channel, Some(slot));
    assert_eq!(snapshot.clip, Some(now + CLIP_PULSE));
    assert_eq!(snapshot.tap, Some(now + PULSE));
}

pub(super) fn render_stage(
    ctx: &egui::Context,
    app: &mut Workbench,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 820.0))),
            ..Default::default()
        },
        |ctx| app.render(ctx),
    )
}

pub(super) fn stage_frame(ctx: &egui::Context, app: &mut Workbench) -> String {
    fn collect(shape: &egui::epaint::Shape, text: &mut String) {
        match shape {
            egui::epaint::Shape::Text(shape) => {
                text.push_str(shape.galley.text());
                text.push('\n');
            }
            egui::epaint::Shape::Vec(shapes) => {
                shapes.iter().for_each(|shape| collect(shape, text))
            }
            _ => {}
        }
    }
    let mut output = String::new();
    for _ in 0..2 {
        let frame = render_stage(ctx, app, vec![]);
        output.clear();
        for shape in &frame.shapes {
            collect(&shape.shape, &mut output);
        }
    }
    output
}

pub(super) fn valid_dump(name: &str) -> EditBuffer {
    let mut tone = pod_preset::PodTone::new_podxt_tone(name).unwrap();
    tone.set_table_model(
        "AMP_MODEL",
        131092,
        0,
        false,
        &pod_preset::UnknownPodDefaults,
    )
    .unwrap();
    tone.set_table_model(
        "CAB_MODEL",
        0x0102_0007,
        0,
        false,
        &pod_preset::UnknownPodDefaults,
    )
    .unwrap();
    let payload = tone.to_podxt_payload().unwrap();
    let mut raw = vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a];
    raw.extend(payload);
    raw.push(0xf7);
    EditBuffer::parse(raw).unwrap()
}

pub(super) fn complete_backup(root: &std::path::Path, active: &str, saved: &str) -> PathBuf {
    let mut folder = line6_devices::backup::BackupFolder::create(root, "podxt").unwrap();
    folder.record("PODxt Live library backup at 2024-01-01 00:00:00 UTC.".into());
    folder
        .file(
            "identity.syx",
            &variax_workbench::identity_stage::bridge_reply(),
        )
        .unwrap();
    folder
        .file("current-before.syx", &valid_dump("Before backup").raw)
        .unwrap();
    folder
        .file("current-after.syx", &valid_dump(active).raw)
        .unwrap();
    for (kind, name) in BankKind::ALL
        .into_iter()
        .zip([saved, "Backup Amp", "Backup FX"])
    {
        let dump = valid_dump(name);
        for slot in Location::all(&[kind]) {
            folder
                .file(&podxt::backup::podxt_entry_name(slot), &dump.raw)
                .unwrap();
        }
    }
    folder.finish(true).unwrap()
}

fn startup_app(ctx: &egui::Context, preferences: Option<PathBuf>) -> Workbench {
    let mut app = Workbench::new(
        ctx,
        EditorDefaults {
            artwork: PathBuf::new(),
            preferences,
            startup_panel: None,
        },
    );
    app.theme_polled = Instant::now();
    app.detection = None;
    app
}

pub(super) fn connected_fixture(ctx: &egui::Context) -> (Workbench, Presence) {
    let mut app = startup_app(ctx, None);
    let presence = Presence::default();
    presence.attached.set(true);
    presence.identified.set(true);
    app.detection = Some(DetectionService::new(Box::new(presence.clone())));
    stage_frame(ctx, &mut app);
    let editor = app.podxt_mut();
    editor.table_view_in_test = true;
    editor.live.advanced_edits = true;
    assert!(editor.live.connected());
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    for update in [
        ReadUpdate::Channel(slot),
        ReadUpdate::Current(valid_dump("Stage Current")),
        ReadUpdate::Stored(StoredTone {
            location: slot,
            tone: valid_dump("Saved 5B"),
        }),
    ] {
        editor.live.snapshot.apply(update, Instant::now());
    }
    (app, presence)
}

#[test]
fn ordinary_live_stage_keeps_diagnostics_and_staged_writes_out_of_its_controls() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    panel.advanced_edits = false;
    panel.live_editing = true;
    let tone = panel.snapshot.tone.clone().unwrap();
    let slot = panel.snapshot.channel.unwrap();
    panel.editor.accept_follow(podxt::EditorBuffer {
        channel: slot,
        tone,
        packs: Packs(0),
    });
    let frame = stage_frame(&ctx, &mut app);
    assert!(!frame.contains("Direct PODxt editing awaits its owner-run rig test"));
    assert!(!frame.contains("Store to POD…"));
    assert!(!frame.contains("Apply to playing tone"));
    assert!(!frame.contains("Restore playing snapshot"));
    assert!(podxt::controls::direct_edit::admission().is_ok());
    // The headless Stage has no native link.
    assert!(!app.podxt().live.can_edit_directly());
}

#[test]
fn initial_refresh_rearms_for_an_attachment_without_a_complete_session_library() {
    let ctx = egui::Context::default();
    let (app, _) = connected_fixture(&ctx);
    let device = app.tabs.entries[0].device.as_ref();
    let mut panel = LivePanel::default();
    assert!(!panel.initial_refresh);
    assert!(panel.set_device(device));
    assert_eq!(panel.refresh_command(), ReadCommand::RefreshProgram);
    assert!(!panel.set_device(device));
    panel.set_device(None);
    assert!(!panel.initial_refresh);
    assert!(panel.set_device(device));
    assert_eq!(panel.refresh_command(), ReadCommand::RefreshProgram);
}

#[test]
fn connected_stage_uses_current_tone_channel_and_librarian_and_follows_updates() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let visible = stage_frame(&ctx, &mut app);
    for label in [
        "Connected",
        "Playing · 5B",
        "Stage Current",
        "Saved 5B",
        "Edit",
        "Live",
        "Tuner",
        "Tone Locker",
    ] {
        assert!(visible.contains(label), "missing {label}: {visible}");
    }
    for hidden in [
        "Advanced",
        "Details",
        "Read installed packs",
        "Read globals",
        "Resend whole current tone",
    ] {
        assert!(!visible.contains(hidden), "{visible}");
    }
    assert!(!app.podxt().dirty());
    let slot = Location::new(BankKind::Tones, 18).unwrap();
    let now = Instant::now();
    let snapshot = &mut app.podxt_mut().live.snapshot;
    snapshot.apply(ReadUpdate::Channel(slot), now);
    snapshot.apply(ReadUpdate::Current(valid_dump("Followed Tone")), now);
    let visible = stage_frame(&ctx, &mut app);
    assert!(
        visible.contains("Playing · 5C") && visible.contains("Followed Tone"),
        "{visible}"
    );
}

#[test]
fn followed_tuner_mode_is_visible_without_changing_the_playing_tone() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let now = Instant::now();
    let before = app.podxt().live.snapshot.tone.clone();
    app.podxt_mut()
        .live
        .snapshot
        .apply(ReadUpdate::TunerMode(true), now);
    assert!(stage_frame(&ctx, &mut app).contains("Tuner active on POD"));
    app.podxt_mut().live.tuner.device_notice(true);
    assert!(!app.podxt().live.tuner.pending_device_open());
    assert!(!app.podxt().live.tuner.is_open());
    assert_eq!(app.podxt().live.snapshot.tone, before);
    app.podxt_mut()
        .live
        .snapshot
        .apply(ReadUpdate::TunerMode(false), now);
    assert!(!stage_frame(&ctx, &mut app).contains("Tuner active on POD"));
    assert_eq!(app.podxt().live.snapshot.tone, before);
    assert!(!app.podxt().dirty());
}

#[test]
fn playing_view_does_not_substitute_a_file_when_the_dump_is_unreadable() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let editor = app.podxt_mut();
    let file = pod_preset::PodTone::new_podxt_tone("User").unwrap();
    editor.import_pod_document(file.into_bytes());
    let slot = Location::new(BankKind::Tones, 1).unwrap();
    let mut current = valid_dump("Class A-30 TB");
    current.raw[6] = 2;
    editor
        .live
        .snapshot
        .apply(ReadUpdate::Channel(slot), Instant::now());
    editor
        .live
        .snapshot
        .apply(ReadUpdate::Current(current), Instant::now());
    let visible = stage_frame(&ctx, &mut app);
    assert!(visible.contains("Class A-30 TB"), "{visible}");
    assert!(
        visible.contains("edit buffer could not be decoded"),
        "{visible}"
    );
    assert!(
        !visible.contains("Loaded User") && !visible.contains("Plexi 45"),
        "{visible}"
    );

    app.podxt_mut().live.snapshot.apply(
        ReadUpdate::Current(valid_dump("Class A-30 TB")),
        Instant::now(),
    );
    let visible = stage_frame(&ctx, &mut app);
    assert!(
        visible.contains("Class A-30 TB") && visible.contains("Amp ·"),
        "{visible}"
    );
    assert!(!visible.contains("Loaded User"), "{visible}");
}

#[test]
fn live_library_marks_unsynchronized_playing_tone_but_ignores_pedal_motion() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let slot = Location::new(BankKind::Tones, 17).unwrap();
    let mut changed = valid_dump("Saved 5B");
    changed.raw[39 + 7] ^= 1;
    app.podxt_mut().live.snapshot.tone = Some(changed.clone());
    assert!(!app.podxt().live.channel_modified(slot));
    changed.raw[39 + 13] ^= 1;
    app.podxt_mut().live.snapshot.tone = Some(changed);
    assert!(app.podxt().live.channel_modified(slot));
    let visible = stage_frame(&ctx, &mut app);
    assert!(
        visible.contains("Modified · not stored on device") && visible.contains("5B !  Saved 5B"),
        "{visible}"
    );
}
#[test]
fn disconnected_stage_loads_backup_and_no_backup_shows_labelled_default() {
    let ctx = egui::Context::default();
    let (mut app, presence) = connected_fixture(&ctx);
    presence.attached.set(false);
    app.next_detection = Instant::now();
    let root = tempfile::tempdir().unwrap();
    let preferences = root.path().join("preferences.json");
    let complete = complete_backup(root.path(), "Latest Backup", "Backup Channel");
    pod_preset::remember_podxt_backup(&preferences, &complete).unwrap();
    app.podxt_mut().initialize_stage(Some(preferences));
    let visible = stage_frame(&ctx, &mut app);
    for label in [
        "Disconnected",
        "Latest Backup",
        "Library backup",
        "Backup Channel",
        "Amp ·",
    ] {
        assert!(visible.contains(label), "missing {label}: {visible}");
    }
    assert!(!visible.contains("Stage Current"));
    assert!(!app.podxt().dirty());

    let ctx = egui::Context::default();
    let mut app = startup_app(&ctx, None);
    app.new_tab(&super::super::FAMILY);
    app.podxt_mut().table_view_in_test = true;
    let visible = stage_frame(&ctx, &mut app);
    for label in ["Default Tone", "offline", "Amp ·", "Library"] {
        assert!(visible.contains(label), "missing {label}: {visible}");
    }
    assert!(!visible.contains("Open a tone or create a new one"));
    assert!(!app.podxt().dirty());
}

mod stage_acceptance;

pub(super) mod read_recovery;

#[test]
fn locker_rename_dialog_accepts_and_cancels_without_losing_staged_tones() {
    use crate::editor::podxt_panel::locker::tests::HeadlessLocker;
    use variax_workbench::session_log::{SessionLog, Severity};

    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), Severity::Trace);
    diagnostics::use_log(&ctx, log.clone());
    let locker = HeadlessLocker::new(&ctx);
    locker.set_height(640.0);
    locker.click(&ctx, &mut app, false, "Tone Locker");
    locker.click(&ctx, &mut app, true, "Tones · 1/128 loaded");
    let row = locker
        .labels()
        .into_iter()
        .find(|label| label.starts_with("5B · Saved 5B"))
        .unwrap();
    locker.click(&ctx, &mut app, true, &row);
    locker.click(&ctx, &mut app, true, "Stage file editor tone → 5B");
    let slot = Location::tone_from_label("5B").unwrap();
    let before = app.podxt().live.locker.staged(slot).unwrap().clone();

    let select_all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    locker.click(&ctx, &mut app, true, "Rename");
    assert!(
        app.podxt().live.locker_rename_open(),
        "rename dialog must open"
    );
    locker.child_input(
        &ctx,
        &mut app,
        vec![
            select_all.clone(),
            egui::Event::Text("Private draft".into()),
        ],
    );
    locker.click(&ctx, &mut app, true, "Cancel");
    assert_eq!(
        app.podxt().live.locker.staged(slot).unwrap().as_bytes(),
        before.as_bytes()
    );

    locker.click(&ctx, &mut app, true, "Rename");
    locker.child_input(
        &ctx,
        &mut app,
        vec![
            select_all.clone(),
            egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert_eq!(app.podxt().live.locker.rename_text(), "");
    locker.click(&ctx, &mut app, true, "OK");
    assert!(
        app.podxt().live.locker_rename_open(),
        "blank name should leave the dialog open"
    );
    assert_eq!(
        app.podxt().live.locker.staged(slot).unwrap().as_bytes(),
        before.as_bytes()
    );
    locker.child_input(
        &ctx,
        &mut app,
        vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    assert_eq!(
        app.podxt().live.locker.staged(slot).unwrap().as_bytes(),
        before.as_bytes()
    );

    locker.click(&ctx, &mut app, true, "Rename");
    locker.child_input(
        &ctx,
        &mut app,
        vec![select_all, egui::Event::Text("Private accepted".into())],
    );
    locker.click(&ctx, &mut app, true, "OK");
    assert_eq!(
        app.podxt().live.locker.staged(slot).unwrap().name(),
        "Private accepted"
    );
    assert_eq!(
        app.podxt().live.snapshot.library[&slot.address()].name(),
        "Saved 5B"
    );
    drop(guard);
    let output = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!output.contains("Private"));
    let rows: Vec<serde_json::Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for disposition in ["applied", "failed", "cancelled"] {
        assert!(rows.iter().any(|row| {
            row["podxt_action"] == "stage_slot_rename" && row["disposition"] == disposition
        }));
    }
    assert!(rows.iter().any(|row| {
        row["podxt_action"] == "discard_text_draft" && row["disposition"] == "applied"
    }));
}

#[test]
fn multi_device_drag_uses_selection_order_without_device_io() {
    use crate::editor::podxt_panel::locker::tests::HeadlessLocker;
    use variax_workbench::session_log::{SessionLog, Severity};
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    for (index, name) in ["Hidden A", "Hidden B", "Hidden C", "Hidden D", "Hidden E"]
        .into_iter()
        .enumerate()
    {
        let slot = Location::new(BankKind::Tones, index as u16).unwrap();
        app.podxt_mut()
            .live
            .snapshot
            .library
            .insert(slot.address(), valid_dump(name));
    }
    let requests = app.podxt().live.device_requests;
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), Severity::Trace);
    diagnostics::use_log(&ctx, log.clone());
    let locker = HeadlessLocker::new(&ctx);
    locker.set_height(640.0);
    locker.click(&ctx, &mut app, false, "Tone Locker");
    locker.click(&ctx, &mut app, true, "Tones · 6/128 loaded");
    let labels = locker.labels();
    let row = |prefix: &str| {
        labels
            .iter()
            .find(|label| label.starts_with(prefix))
            .unwrap()
            .clone()
    };
    let source = row("1C · Hidden C");
    let other = row("1A · Hidden A");
    let target = row("1D · Hidden D");
    locker.click(&ctx, &mut app, true, &source);
    locker.command_click(&ctx, &mut app, &other);
    let from = locker.child_position(&source);
    let to = locker.child_position(&target);
    locker.child_input(
        &ctx,
        &mut app,
        vec![
            egui::Event::PointerMoved(from),
            egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    locker.child_input(&ctx, &mut app, vec![egui::Event::PointerMoved(to)]);
    locker.child_input(
        &ctx,
        &mut app,
        vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let staged = |name| {
        app.podxt()
            .live
            .locker
            .staged(Location::tone_from_label(name).unwrap())
            .unwrap()
            .name()
    };
    assert_eq!(staged("1D"), "Hidden C");
    assert_eq!(staged("2A"), "Hidden A");
    assert_eq!(app.podxt().live.device_requests, requests);
    drop(guard);
    let records = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!records.contains("Hidden"));
    assert!(records.contains("device_to_device"));
}

#[test]
fn multi_selected_clipboard_uses_first_click_and_marks_equal_without_device_io() {
    use crate::editor::podxt_panel::locker::tests::HeadlessLocker;
    use variax_workbench::session_log::{SessionLog, Severity};
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let first = Location::tone_from_label("1B").unwrap();
    let second = Location::tone_from_label("1A").unwrap();
    app.podxt_mut()
        .live
        .snapshot
        .library
        .insert(first.address(), valid_dump("Private 1B"));
    app.podxt_mut()
        .live
        .snapshot
        .library
        .insert(second.address(), valid_dump("Saved 1A"));
    let requests = app.podxt().live.device_requests;
    let dir = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(dir.path().into()), Severity::Trace);
    diagnostics::use_log(&ctx, log.clone());
    let locker = HeadlessLocker::new(&ctx);
    locker.set_height(640.0);
    locker.click(&ctx, &mut app, false, "Tone Locker");
    locker.click(&ctx, &mut app, true, "Tones · 3/128 loaded");
    let labels = locker.labels();
    let first_row = labels
        .clone()
        .into_iter()
        .find(|label| label.starts_with("1B · Private 1B"))
        .unwrap_or_else(|| panic!("{labels:?}"));
    let second_row = locker
        .labels()
        .into_iter()
        .find(|label| label.starts_with("1A · Saved 1A"))
        .unwrap();
    locker.click(&ctx, &mut app, true, &first_row);
    locker.command_click(&ctx, &mut app, &second_row);
    locker.click(&ctx, &mut app, true, "Copy device tone");
    assert!(locker.labels().contains(&"Stage clipboard → 1B".into()));
    locker.click(&ctx, &mut app, true, "Stage clipboard → 1B");
    assert_eq!(
        app.podxt().live.locker.staged(first).unwrap().name(),
        "Private 1B"
    );
    assert!(app.podxt().live.locker.staged(second).is_none());
    assert_eq!(app.podxt().live.device_requests, requests);
    drop(guard);
    let output = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!output.contains("Private"));
    assert!(output.contains("copy_device_tone") && output.contains("stage_clipboard_tone"));
}

#[test]
fn tone_locker_keeps_staged_destination_without_device_requests() {
    use crate::editor::podxt_panel::locker::tests::HeadlessLocker;

    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let locker = HeadlessLocker::new(&ctx);
    locker.set_height(640.0);
    let slot = Location::tone_from_label("5B").unwrap();
    let (requests, library, playing) = {
        let live = &app.podxt().live;
        (
            live.device_requests,
            live.snapshot.library.clone(),
            live.snapshot.tone.clone(),
        )
    };

    locker.click(&ctx, &mut app, false, "Tone Locker");
    assert!(locker.labels().contains(&"Amp Setups · Not loaded".into()));
    assert!(locker.labels().contains(&"FX Setups · Not loaded".into()));
    locker.click(&ctx, &mut app, true, "Tones · 1/128 loaded");
    let labels = locker.labels();
    let row = labels
        .iter()
        .find(|label| label.starts_with("5B · Saved 5B"))
        .unwrap_or_else(|| panic!("{labels:?}"));
    locker.click(&ctx, &mut app, true, row);
    locker.click(&ctx, &mut app, true, "Stage file editor tone → 5B");
    assert!(app.podxt().live.locker_dirty());
    locker.click(&ctx, &mut app, true, "Close");
    locker.click(&ctx, &mut app, false, "Tone Locker");

    let labels = locker.labels();
    assert!(
        labels
            .iter()
            .any(|label| label.starts_with("PODxt Live slot: 5B"))
    );
    assert!(
        labels
            .iter()
            .any(|label| label.contains("1 modified device slots"))
    );
    assert_eq!(app.podxt().live.device_requests, requests);
    assert_eq!(app.podxt().live.snapshot.library, library);
    assert_eq!(app.podxt().live.snapshot.tone, playing);
    assert_eq!(app.podxt().live.playing_channel(), Some(slot));

    // A fake attachment can populate the editor, while the test build keeps
    // the real platform read unavailable.
    locker.click(&ctx, &mut app, true, "Backup Device…");
    assert_eq!(app.podxt().live.device_requests, requests);
    assert!(app.podxt().live.locker_dirty());
}

#[test]
fn setup_transfer_hooks_read_staged_candidates_and_publish_only_the_acknowledged_slot() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let live = &mut app.podxt_mut().live;
    let first = Location::tone_from_label("5B").unwrap();
    let second = Location::tone_from_label("5C").unwrap();
    let stored = live.stored_tone(first).unwrap().clone();
    live.snapshot.library.insert(second.address(), stored);
    assert_eq!(live.locker_cached_patch(first).unwrap().name(), "Saved 5B");

    let setup = Location::new(BankKind::FxSetups, 0).unwrap();
    live.snapshot
        .library
        .insert(setup.address(), live.stored_tone(first).unwrap().clone());
    let identical = live.locker_cached_patch(setup).unwrap();
    live.stage_locker_patch(setup, &identical).unwrap();
    assert!(live.locker.staged(setup).is_none());
    assert!(
        live.stage_locker_patch_marked(setup, &live.locker_cached_patch(first).unwrap())
            .is_err()
    );
    live.stage_locker_patch_marked(setup, &identical).unwrap();
    let baseline = podxt::TonePayload::from_dump(live.stored_tone(setup).unwrap()).unwrap();
    assert_eq!(live.locker.staged(setup), Some(&baseline));

    let mut candidate = live.locker_cached_patch(first).unwrap();
    candidate.rename("Staged").unwrap();
    live.stage_locker_patch(first, &candidate).unwrap();
    live.stage_locker_patch(second, &candidate).unwrap();
    assert_eq!(live.locker_cached_patch(first).unwrap().name(), "Staged");
    assert_eq!(live.stored_tone(first).unwrap().name(), "Saved 5B");

    let attachment = live.device.clone().unwrap();
    let acknowledged = live.locker.staged(first).unwrap().edit_dump();
    live.accept_locker_store(
        &attachment,
        podxt::StoredTone {
            location: first,
            tone: acknowledged,
        },
    );
    assert!(live.locker.staged(first).is_none());
    assert!(live.locker.staged(second).is_some());
    assert_eq!(live.locker.staged(setup), Some(&baseline));
    assert_eq!(live.stored_tone(first).unwrap().name(), "Staged");
}

mod tuner_popup;

#[test]
fn notification_merge_keeps_the_current_name_and_marks_an_equal_tone_unsynchronized() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    let channel = panel.snapshot.channel.unwrap();
    let current = panel.snapshot.tone.clone().unwrap();
    let saved = panel.stored_tone(channel).unwrap().clone();
    let packs = Packs(0);
    panel.snapshot.packs = Some(packs);
    panel.editor.accept_follow(podxt::EditorBuffer {
        channel,
        tone: current.clone(),
        packs,
    });
    assert!(panel.channel_draft(channel).is_none());

    let mut incoming = current.clone();
    incoming.raw[7..23].fill(b' ');
    incoming.raw[7..11].copy_from_slice(b"Wire");
    panel.apply_follow_update(ReadUpdate::Current(incoming), Instant::now());

    assert_eq!(panel.snapshot.tone.as_ref(), Some(&current));
    assert_eq!(panel.stored_tone(channel), Some(&saved));
    assert_eq!(
        panel.channel_draft(channel),
        Some(&podxt::TonePayload::from_dump(&current).unwrap())
    );
}

#[test]
fn pack_cache_uses_only_an_observed_mask_when_attachment_changes() {
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    assert_eq!(panel.packs_before_device_change(None), None);
    panel
        .snapshot
        .apply(ReadUpdate::Packs(Packs(0x85)), Instant::now());
    assert_eq!(panel.known_installed_packs(), Some(0x85));
    assert_eq!(panel.packs_before_device_change(None), Some(0x85));
}
