use super::*;
use line6_devices::{
    backup::BackupFolder,
    gate::{GatePolicy, Operation},
    session::{Link, Path as LinkPath, Quiet, Session},
};
use std::time::Instant;

fn original() -> Levels {
    Levels::from_wire_words([0x800000, 0x123abc, 0xeeeeee, 0x345678, 0xffffff, 0x7fffff]).unwrap()
}

#[derive(Debug, PartialEq, Eq)]
enum Traffic {
    ReadRam(Levels),
    SetRam(Levels),
    Store,
}

struct FakeLink {
    ram: Levels,
    trace: Sender<Traffic>,
}

impl FakeLink {
    fn read_ram(&self) -> Levels {
        self.trace.send(Traffic::ReadRam(self.ram)).unwrap();
        self.ram
    }

    fn set_ram(&mut self, levels: Levels) -> Levels {
        self.trace.send(Traffic::SetRam(levels)).unwrap();
        self.ram = levels;
        self.read_ram()
    }
}

struct FakeEdit {
    link: FakeLink,
    original: Levels,
    backup: PathBuf,
}

impl EditSession for FakeEdit {
    fn original(&self) -> Levels {
        self.original
    }
    fn backup_folder(&self) -> &Path {
        &self.backup
    }
    fn set_ram(&mut self, levels: Levels) -> Result<Levels, String> {
        Ok(self.link.set_ram(levels))
    }
    fn restore_ram(&mut self) -> Result<(), String> {
        if self.link.ram != self.original {
            assert_eq!(self.link.set_ram(self.original), self.original);
        }
        Ok(())
    }
    fn request_store(&mut self) -> Result<StoreRequestSent, String> {
        let ram_before_request = self.link.read_ram();
        assert_eq!(
            std::fs::read(store_evidence_path(&self.backup)).unwrap(),
            ram_before_request.backup_bytes(),
        );
        self.link.trace.send(Traffic::Store).unwrap();
        Ok(StoreRequestSent { ram_before_request })
    }
}

fn fake_worker(root: &Path, can_store: bool) -> (Worker, Receiver<Traffic>) {
    let root = root.to_owned();
    let (trace, traffic) = mpsc::channel();
    let worker = Worker::spawn(can_store, move |io| {
        let link = FakeLink {
            ram: original(),
            trace,
        };
        let original = link.read_ram();
        let mut folder = BackupFolder::create(&root, "levels")?;
        folder.file(string_levels::BACKUP_FILE, &original.backup_bytes())?;
        let backup = folder.finish(true)?;
        let mut edit = FakeEdit {
            link,
            original,
            backup,
        };
        run_dialog(&mut edit, &io, can_store)
    })
    .unwrap();
    (worker, traffic)
}

fn until(worker: &mut Worker, ready: impl Fn(&Worker) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        assert!(worker.poll().is_none(), "worker exited early");
        if ready(worker) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "worker did not reach expected state"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn finish(worker: &mut Worker) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(result) = worker.poll() {
            return result;
        }
        assert!(Instant::now() < deadline, "worker did not finish");
        thread::sleep(Duration::from_millis(1));
    }
}

fn preview(worker: &mut Worker, fraction: f32) -> Levels {
    let draft = worker.draft.as_mut().unwrap();
    draft.values[0] = fraction;
    let levels = original().with_workbench_levels(draft.values).unwrap();
    until(worker, |worker| {
        !worker.draft.as_ref().unwrap().awaiting_ram
    });
    levels
}

#[test]
fn backup_precedes_sliders_and_cancel_restores_exact_ram_through_the_fake_link() {
    let root = tempfile::tempdir().unwrap();
    let (mut worker, traffic) = fake_worker(root.path(), false);
    assert!(worker.draft.is_none());
    until(&mut worker, |worker| worker.draft.is_some());
    let draft = worker.draft.as_ref().unwrap();
    assert_eq!(draft.values, original().workbench_levels());
    assert_eq!(traffic.try_recv().unwrap(), Traffic::ReadRam(original()));
    assert!(traffic.try_recv().is_err());
    assert_eq!(
        std::fs::read(draft.backup.join(string_levels::BACKUP_FILE)).unwrap(),
        original().backup_bytes(),
    );
    assert_eq!(line6_devices::backup::verify_manifest(&draft.backup), Ok(2));

    let ctx = egui::Context::default();
    let mut app = crate::editor::Workbench::with_context(&ctx, None, PathBuf::new(), None);
    app.variax_mut().string_volume.worker = Some(worker);
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.variax_mut().string_volume_dialog(ctx);
        });
    }
    let mut worker = app.variax_mut().string_volume.worker.take().unwrap();
    assert_eq!(
        worker.draft.as_ref().unwrap().values,
        original().workbench_levels()
    );
    assert!(traffic.try_recv().is_err());

    let edited = preview(&mut worker, 0.432);
    assert_ne!(edited, original());
    worker.confirm_store = true;
    worker.store();
    assert!(!worker.finishing);
    worker.cancel();
    finish(&mut worker).unwrap();
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [
            Traffic::SetRam(edited),
            Traffic::ReadRam(edited),
            Traffic::SetRam(original()),
            Traffic::ReadRam(original()),
        ],
    );
}

#[test]
fn slider_frames_log_each_value_and_keep_preview_coalescing() {
    use variax_workbench::session_log::{Endpoint, Operation, SessionLog, Severity};

    let root = tempfile::tempdir().unwrap();
    let (mut worker, traffic) = fake_worker(root.path(), false);
    until(&mut worker, |worker| worker.draft.is_some());
    let original_value = worker.draft.as_ref().unwrap().values[0];
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().join("data")), Severity::Trace);
    let trace = Operation::with_log(&log, Endpoint::Variax);
    let ctx = egui::Context::default();
    let mut app = crate::editor::Workbench::with_context(&ctx, None, PathBuf::new(), None);
    let setup = &mut app.variax_mut().string_volume;
    setup.trace = Some(trace.clone());
    setup.worker = Some(worker);
    let frame = |app: &mut crate::editor::Workbench, events| {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| app.variax_mut().string_volume_dialog(ctx),
        );
        app.variax()
            .string_volume
            .worker
            .as_ref()
            .unwrap()
            .draft
            .as_ref()
            .unwrap()
            .values[0]
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let slider = app.variax().string_volume.string_level_slider.unwrap();
    let pos = |fraction| egui::pos2(slider.center().x, egui::lerp(slider.y_range(), fraction));
    let pointer = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let start = pos(0.2);
    let end = pos(0.8);
    let mut values = vec![
        original_value,
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
        ),
        frame(&mut app, vec![egui::Event::PointerMoved(pos(0.4))]),
        frame(&mut app, vec![egui::Event::PointerMoved(end)]),
        frame(&mut app, vec![pointer(end, false)]),
        frame(&mut app, vec![]),
    ];
    values.dedup();
    assert!(values.len() >= 3, "slider values: {values:?}");
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [Traffic::ReadRam(original())]
    );
    let mut worker = app.variax_mut().string_volume.worker.take().unwrap();
    let newest = original()
        .with_workbench_levels(worker.draft.as_ref().unwrap().values)
        .unwrap();
    until(&mut worker, |worker| {
        let draft = worker.draft.as_ref().unwrap();
        !draft.awaiting_ram && draft.values == draft.requested
    });
    worker.cancel();
    finish(&mut worker).unwrap();
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [
            Traffic::SetRam(newest),
            Traffic::ReadRam(newest),
            Traffic::SetRam(original()),
            Traffic::ReadRam(original()),
        ],
    );
    drop(guard);
    let json = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!json.contains(root.path().to_str().unwrap()));
    let records: Vec<_> = json
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect();
    let rows: Vec<_> = records
        .iter()
        .filter(|row| row["action"]["id"] == "string_level")
        .collect();
    assert_eq!(rows.len(), values.len() - 1);
    for (row, pair) in rows.iter().zip(values.windows(2)) {
        assert_eq!(
            row["parent_operation"],
            serde_json::to_value(trace.id()).unwrap()
        );
        assert_eq!(row["action"]["string"], 0);
        assert_eq!(row["action"]["old"], f64::from(pair[0]));
        assert_eq!(row["action"]["new"], f64::from(pair[1]));
        assert_eq!(row["action"]["input"], "pointer");
        assert_eq!(row["disposition"], "queued");
    }
    for (i, row) in rows.iter().enumerate() {
        let results: Vec<_> = records
            .iter()
            .filter(|r| r["operation"] == row["operation"] && r["action"]["id"] == "string_preview")
            .map(|r| r["disposition"].as_str().unwrap())
            .collect();
        assert_eq!(
            results,
            if i + 1 == rows.len() {
                vec!["accepted", "applied"]
            } else {
                vec!["coalesced"]
            }
        );
    }
}

#[test]
fn confirmed_ok_publishes_ram_evidence_before_sending_one_request() {
    let root = tempfile::tempdir().unwrap();
    let (mut worker, traffic) = fake_worker(root.path(), true);
    until(&mut worker, |worker| worker.draft.is_some());
    let edited = preview(&mut worker, 0.579);
    worker.store();
    assert!(!worker.finishing);
    worker.confirm_store = true;
    worker.store();
    worker.store();
    worker.cancel();
    finish(&mut worker).unwrap();
    assert!(matches!(worker.store, StoreProgress::Sent(levels) if levels == edited));
    let draft = worker.draft.as_ref().unwrap();
    assert_eq!(
        std::fs::read(store_evidence_path(&draft.backup)).unwrap(),
        edited.backup_bytes(),
    );
    assert_eq!(
        std::fs::read(draft.backup.join(string_levels::BACKUP_FILE)).unwrap(),
        original().backup_bytes(),
    );
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [
            Traffic::ReadRam(original()),
            Traffic::SetRam(edited),
            Traffic::ReadRam(edited),
            Traffic::ReadRam(edited),
            Traffic::Store,
        ],
    );
}

#[test]
fn failed_store_evidence_publication_refuses_the_request() {
    let root = tempfile::tempdir().unwrap();
    let (mut worker, traffic) = fake_worker(root.path(), true);
    until(&mut worker, |worker| worker.draft.is_some());
    let edited = preview(&mut worker, 0.579);
    let backup = worker.draft.as_ref().unwrap().backup.clone();
    let evidence = store_evidence_path(&backup);
    std::fs::write(&evidence, b"existing evidence").unwrap();

    worker.confirm_store = true;
    worker.store();
    let error = finish(&mut worker).unwrap_err();
    assert!(error.contains("Store request not sent"));
    assert!(error.contains("Could not save pre-store RAM evidence"));
    assert!(matches!(worker.store, StoreProgress::None));
    assert_eq!(std::fs::read(evidence).unwrap(), b"existing evidence");
    assert_eq!(
        std::fs::read(backup.join(string_levels::BACKUP_FILE)).unwrap(),
        original().backup_bytes()
    );
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [
            Traffic::ReadRam(original()),
            Traffic::SetRam(edited),
            Traffic::ReadRam(edited)
        ],
    );
}

#[test]
fn a_failed_backup_never_enables_the_sliders_or_sends_a_change() {
    let root = tempfile::tempdir().unwrap();
    let backup = root.path().join("levels");
    std::fs::write(&backup, b"existing backup").unwrap();
    let (mut worker, traffic) = fake_worker(root.path(), true);
    assert!(finish(&mut worker).unwrap_err().contains("already exists"));
    assert!(worker.draft.is_none());
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [Traffic::ReadRam(original())]
    );
    assert_eq!(std::fs::read(backup).unwrap(), b"existing backup");
}

#[test]
fn dropping_the_worker_waits_for_exact_restoration() {
    let root = tempfile::tempdir().unwrap();
    let (mut worker, traffic) = fake_worker(root.path(), false);
    until(&mut worker, |worker| worker.draft.is_some());
    let edited = preview(&mut worker, 0.211);
    drop(worker);
    assert_eq!(
        traffic.try_iter().collect::<Vec<_>>(),
        [
            Traffic::ReadRam(original()),
            Traffic::SetRam(edited),
            Traffic::ReadRam(edited),
            Traffic::SetRam(original()),
            Traffic::ReadRam(original()),
        ],
    );
}

#[test]
fn production_approvals_stay_closed_even_on_a_policy_permitted_fake_link() {
    struct Permit;
    impl GatePolicy for Permit {
        fn allows(&self, _: Operation) -> bool {
            true
        }
    }
    struct NoTraffic;
    impl Link for NoTraffic {
        fn path(&self) -> LinkPath {
            LinkPath::VariaxViaPodxt
        }
        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            panic!("unexpected write")
        }
        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            panic!("unexpected read")
        }
        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }
        fn pause(&mut self, _: Duration) {
            panic!("unexpected pause")
        }
    }
    assert!(!editing_approved());
    assert!(!store_approved());
    let temp = tempfile::tempdir().unwrap();
    let mut log = Quiet;
    let mut session = Session::new(NoTraffic, &Permit, &mut log);
    assert!(
        string_levels::read_ram(&mut session)
            .unwrap_err()
            .contains("approval")
    );
    let result = string_levels::with_temporary_edit(&mut session, temp.path(), "levels", |_| {
        panic!("unapproved edit callback")
    });
    assert!(matches!(result, Err::<(), _>(error) if error.contains("approval")));
    assert!(!temp.path().join("levels").exists());
}
