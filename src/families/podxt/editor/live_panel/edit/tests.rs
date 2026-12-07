mod drafts;

pub(super) type FakeDispatch =
    dyn Fn(&Job, &AtomicBool) -> Result<EditOutcome, String> + Send + Sync;

use super::super::tests::{FakeLink, FakeLock};
use super::*;
use podxt::{Global, PodxtRequest, Value};
use std::{cell::Cell, collections::VecDeque};

pub(in crate::editor::podxt_panel::live_panel) enum ScriptedKind {
    Get,
    Recall(Location),
    Controls,
}

pub(in crate::editor::podxt_panel::live_panel) struct ScriptedAction {
    pub kind: ScriptedKind,
    pub requests: VecDeque<(PodxtRequest, Vec<u8>)>,
    pub release: Box<dyn FnOnce() -> Result<(), String> + Send>,
}

impl ScriptedAction {
    pub(super) fn run(self, job: &Job, stop: &AtomicBool) -> Result<EditOutcome, String> {
        let expected = match self.kind {
            ScriptedKind::Get => Action::Get,
            ScriptedKind::Recall(target) => Action::Recall(target),
            ScriptedKind::Controls => Action::Controls,
        };
        assert_eq!(job.action, expected);
        let held = Cell::new(false);
        let writes = Cell::new(0);
        let expected = self.requests.len();
        let result = edit_transaction(
            job,
            stop,
            || {
                assert!(!held.replace(true));
                Ok(FakeLock(&held))
            },
            |_, run| {
                let result = run(&mut FakeLink {
                    held: &held,
                    script: self.requests,
                    reply: None,
                    time: &Cell::new(Duration::ZERO),
                    writes: &writes,
                });
                assert!(held.get(), "verified release must be inside the rig lock");
                checked_release(job.operation(), self.release)?;
                result
            },
        );
        assert_eq!(writes.get(), expected);
        assert!(!held.get());
        result
    }
}

fn sample(drive: u8, index: u16) -> EditorBuffer {
    let mut raw = vec![0; podxt::EDIT_BUFFER_LEN];
    raw[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    raw[39 + 13] = drive;
    raw[167] = 0xf7;
    EditorBuffer {
        channel: Location::new(BankKind::Tones, index).unwrap(),
        tone: EditBuffer::parse(raw).unwrap(),
        packs: Packs(4),
    }
}

fn drive(value: u8) -> LiveTarget {
    LiveTarget::Basic(Control::Drive, Target::Value(Value::new(value).unwrap()))
}

pub(super) fn fake_get(job: &Job, stop: &AtomicBool) -> Result<EditOutcome, String> {
    assert!(job.action == Action::Get);
    let held = Cell::new(false);
    let writes = Cell::new(0);
    let channel = (
        PodxtRequest::QueryGlobal(Global::CurrentChannel),
        vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7],
    );
    let result = edit_transaction(
        job,
        stop,
        || {
            assert!(!held.replace(true));
            Ok(FakeLock(&held))
        },
        |_, run| {
            run(&mut FakeLink {
                held: &held,
                script: VecDeque::from([
                    (
                        PodxtRequest::Identity,
                        variax_workbench::identity_stage::bridge_reply(),
                    ),
                    channel.clone(),
                    (
                        PodxtRequest::EditBuffer,
                        super::super::tests::valid_dump("Read Live Tone").raw,
                    ),
                    (
                        PodxtRequest::InstalledPacks,
                        vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0, 4, 0xf7],
                    ),
                    channel,
                ]),
                reply: None,
                time: &Cell::new(Duration::ZERO),
                writes: &writes,
            })
        },
    );
    assert_eq!(writes.get(), 5);
    assert!(!held.get());
    result
}

pub(super) fn fake_recall(job: &Job, stop: &AtomicBool) -> Result<EditOutcome, String> {
    let Action::Recall(target) = job.action else {
        unreachable!("the fixture only handles recall");
    };
    ScriptedAction {
        kind: ScriptedKind::Recall(target),
        requests: [(PodxtRequest::Program(target), Vec::new())].into(),
        release: Box::new(|| Ok(())),
    }
    .run(job, stop)
}

#[test]
fn queued_drag_edits_keep_the_latest_value_and_honor_the_dispatch_interval() {
    let now = Instant::now();
    let mut editor = LiveEditor {
        last_dispatch: Some(now),
        stage_only: false,
        ..Default::default()
    };
    let control = LiveControl::Basic(Control::Drive);
    let in_flight = [drive(20)];
    assert_eq!(editor.pending.overlay(&in_flight, control, 0), 20);

    for value in [22, 40, 57] {
        editor.pending.set(drive(value));
    }
    assert_eq!(editor.pending.targets, [drive(57)]);
    assert_eq!(editor.pending.overlay(&in_flight, control, 0), 57);
    assert!(editor.busy());
    assert_eq!(
        editor.dispatch_wait(now + Duration::from_millis(40)),
        Duration::from_millis(110)
    );
    assert!(editor.dispatch_wait(now + EDIT_INTERVAL).is_zero());

    editor.cancel();
    assert!(!editor.busy());
    editor.stage_only = true;
    editor.pending.set(drive(84));
    assert!(!editor.busy(), "staged values never dispatch automatically");
    editor.detach();
    assert!(editor.pending.targets.is_empty());
}

#[test]
fn a_failed_edit_keeps_the_original_snapshot_until_the_playing_channel_changes() {
    let mut editor = LiveEditor::default();
    editor.completed(Action::Get, Ok(sample(12, 17)));
    editor.completed(Action::Controls, Ok(sample(54, 17)));
    editor.pending.set(drive(58));
    editor.completed(Action::Controls, Err("missing readback".into()));
    assert!(editor.needs_get);
    assert!(editor.pending.targets.is_empty());
    editor.completed(Action::Get, Ok(sample(55, 17)));
    assert!(!editor.needs_get);
    let active = editor.session.as_ref().unwrap();
    assert_eq!(active.original.tone.cc(13), 12);
    assert_eq!(active.current.tone.cc(13), 55);

    editor.completed(Action::Get, Ok(sample(90, 18)));
    assert_eq!(editor.session.as_ref().unwrap().original.tone.cc(13), 90);
    editor.detach();
    assert!(editor.session.is_none());
}

#[test]
fn g6_transaction_holds_the_rig_lock_for_cc_and_readback_and_denies_other_writes() {
    let before = sample(20, 17);
    let after = sample(45, 17);
    let channel = || {
        (
            PodxtRequest::QueryGlobal(Global::CurrentChannel),
            vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7],
        )
    };
    let job = Job {
        recall_log: None,
        command_log: None,
        control_log: None,
        selection: None,
        reply_pending: Arc::default(),
        action: Action::Controls,
        whole_tone_backup: None,
        replay: None,
        current: Some(before.clone()),
        original: Some(before.clone()),
        targets: vec![drive(45)],
    };
    let held = Cell::new(false);
    let writes = Cell::new(0);
    let stop = AtomicBool::new(false);
    let result = edit_transaction(
        &job,
        &stop,
        || {
            assert!(!held.replace(true));
            Ok(FakeLock(&held))
        },
        |_, run| {
            assert!(held.get(), "the lock must cover opening the port");
            run(&mut FakeLink {
                held: &held,
                script: VecDeque::from([
                    (
                        PodxtRequest::Identity,
                        variax_workbench::identity_stage::bridge_reply(),
                    ),
                    channel(),
                    (PodxtRequest::EditBuffer, before.tone.raw),
                    channel(),
                    (
                        PodxtRequest::Set(Control::Drive, Value::new(45).unwrap()),
                        Vec::new(),
                    ),
                    (PodxtRequest::EditBuffer, after.tone.raw.clone()),
                    channel(),
                ]),
                reply: None,
                time: &Cell::new(Duration::ZERO),
                writes: &writes,
            })
        },
    )
    .unwrap();
    let EditOutcome::Buffer(result) = result else {
        panic!("expected edited buffer")
    };
    assert_eq!(result.tone, after.tone);
    assert_eq!(writes.get(), 7);
    assert!(!held.get());

    let busy = edit_transaction(
        &job,
        &stop,
        || Err::<(), _>("Rig busy".into()),
        |_, _| panic!("busy rig must prevent port open"),
    );
    assert_eq!(busy.unwrap_err(), "Rig busy");
    for denied in [
        Operation::PodxtChannelSwitch,
        Operation::PodxtLibraryRead,
        Operation::PodxtLinkedVariaxModelEdit,
        Operation::PodxtVariaxControlRelease,
        Operation::VariaxStoreRestore,
    ] {
        assert!(!EditPolicy(Action::Send).allows(denied));
    }
    assert!(!EditPolicy(Action::Get).allows(Operation::PodxtEditBufferWrite));
}

#[test]
fn model_specific_controls_only_appear_with_their_line6_layout() {
    let table = variax_workbench::pod_preset::pod_parameter_table();
    let names = table.wire_label(Control::StompParam2.cc(), |_| Some(33882112));
    assert_eq!(names.unwrap().label, "Drive");
    assert!(
        table
            .wire_label(Control::StompParam6.cc(), |_| Some(33882112))
            .is_none()
    );
    assert!(
        table.wire_label(96, |_| None).is_some(),
        "the table can describe linked model fields"
    );
    assert!(!Control::ALL.into_iter().any(|control| control.cc() == 96));
    assert!(
        !Setting::ALL
            .into_iter()
            .any(|setting| LiveControl::Additional(setting).cc() == 96)
    );
}

#[test]
fn automatic_draft_recall_is_admitted_independently_of_diagnostic_resend() {
    assert!(!LiveEditor::admitted(Action::ResendWholeTone));
    let replay = Action::ReplayDraft(sample(0, 0).channel);
    assert!(replay.native_approval());
    assert!(LiveEditor::admitted_on(
        true,
        replay.native_approval(),
        replay
    ));
    assert!(EditPolicy(replay).allows(Operation::PodxtEditBufferWrite));
    assert!(EditPolicy(replay).allows(Operation::PodxtKeepEditBufferChanges));
    assert!(!EditPolicy(replay).allows(Operation::PodxtLibraryRead));
    assert!(!EditPolicy(replay).allows(Operation::PodxtStoreRestore));
    assert!(!EditPolicy(replay).allows(Operation::PodxtChannelSwitch));
    let policy = EditPolicy(Action::ResendWholeTone);
    assert_eq!(
        policy.allows(Operation::PodxtLibraryRead),
        !hardware_gates::is_locked(Gate::FullBackupRead)
    );
    assert!(!policy.allows(Operation::PodxtStoreRestore));
    assert!(!policy.allows(Operation::PodxtChannelSwitch));
}

#[test]
fn stage_get_recovers_and_selection_reads_only_the_missing_copy() {
    use super::super::tests::read_recovery::{TimedLink, identity_reply};

    let before = sample(20, 17);
    let target = sample(45, 18);
    let pending = Arc::new(AtomicBool::new(false));
    let held = Cell::new(false);
    let stop = AtomicBool::new(false);
    let channel = |index| {
        (
            PodxtRequest::QueryGlobal(Global::CurrentChannel),
            vec![(1, vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, index, 0xf7])],
        )
    };
    let packs = (
        PodxtRequest::InstalledPacks,
        vec![(1, vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0, 4, 0xf7])],
    );
    let current = (PodxtRequest::EditBuffer, vec![(1, before.tone.raw.clone())]);
    for (action, script, count, expected) in [
        (
            Action::Get,
            vec![
                identity_reply(),
                channel(1),
                (PodxtRequest::EditBuffer, vec![]),
                current.clone(),
                packs.clone(),
                channel(1),
            ],
            6,
            &before,
        ),
        (
            Action::Recall(target.channel),
            vec![
                (PodxtRequest::Program(target.channel), vec![]),
                (
                    PodxtRequest::Stored(target.channel),
                    vec![(1, target.tone.raw.clone())],
                ),
            ],
            2,
            &target,
        ),
    ] {
        let writes = Cell::new(0);
        let result = edit_transaction(
            &Job {
                recall_log: None,
                command_log: None,
                control_log: None,
                selection: matches!(action, Action::Recall(_)).then_some(Selection {
                    local_tone: None,
                    packs: target.packs,
                }),
                reply_pending: Arc::clone(&pending),
                action,
                whole_tone_backup: None,
                replay: None,
                current: None,
                original: None,
                targets: Vec::new(),
            },
            &stop,
            || {
                assert!(!held.replace(true));
                Ok(FakeLock(&held))
            },
            |_, run| {
                run(&mut TimedLink {
                    route: line6_devices::session::RouteClass::Unspecified,
                    held: &held,
                    writes: &writes,
                    script: script.into(),
                    queue: Vec::new(),
                    now: Duration::ZERO,
                    stop: &stop,
                    stop_at: Duration::MAX,
                })
            },
        )
        .unwrap();
        assert_eq!(writes.get(), count);
        assert!(!held.get());
        assert!(!pending.load(Ordering::Acquire));
        let result = match result {
            EditOutcome::Buffer(buffer) | EditOutcome::Selection { buffer, .. } => buffer,
        };
        assert_eq!(result.channel, expected.channel);
        assert_eq!(result.packs, expected.packs);
        assert_eq!(result.tone, expected.tone);
    }
}

pub(in crate::editor::podxt_panel::live_panel) fn assert_recall_and_edit_blocked(
    pending: &Arc<AtomicBool>,
) {
    let current = sample(20, 17);
    let target = Location::new(BankKind::Tones, 18).unwrap();
    for action in [Action::Recall(target), Action::Controls] {
        let result = edit_transaction(
            &Job {
                recall_log: None,
                command_log: None,
                control_log: None,
                selection: None,
                reply_pending: Arc::clone(pending),
                action,
                whole_tone_backup: None,
                replay: None,
                current: Some(current.clone()),
                original: Some(current.clone()),
                targets: vec![drive(45)],
            },
            &AtomicBool::new(false),
            || panic!("quarantined recall/edit must not acquire the rig lock"),
            |_: &(), _| panic!("quarantined recall/edit must not open MIDI"),
        );
        assert_eq!(result.unwrap_err(), PENDING_REPLY);
    }
}

#[test]
fn staged_edits_keep_channel_selection_blocked() {
    let ctx = egui::Context::default();
    let (mut app, _) = super::super::tests::connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    let device = panel.device.clone().unwrap();
    let editor = &mut panel.editor;
    editor.set_live(true);
    editor.pending.set(drive(55));
    let target = Location::tone_from_label("1B").unwrap();
    editor.select_channel(target, &device, &ctx, None, None, Packs(0));
    assert_eq!(editor.pending.targets, [drive(55)]);
    assert!(editor.worker.is_none());
}

#[test]
fn failed_selection_needs_refresh_and_keeps_staged_values() {
    let ctx = egui::Context::default();
    let (mut app, _) = super::super::tests::connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    let editor = &mut panel.editor;
    let playing = sample(44, 17);
    let target = Location::tone_from_label("1B").unwrap();
    editor.set_live(true);
    editor.completed(Action::Get, Ok(playing.clone()));
    editor.pending.set(drive(55));
    assert!(
        editor
            .complete_job(
                Action::Recall(target),
                false,
                Err("USB release failed.".into()),
                None
            )
            .is_none()
    );
    assert!(editor.needs_refresh());
    assert!(!editor.stage_editable());
    assert_eq!(editor.pending.targets, [drive(55)]);

    panel.editor.discard_staged();
    panel.live_editing = true;
    panel.initial_refresh = false;
    let text = super::super::tests::stage_frame(&ctx, &mut app);
    assert_eq!(
        text.lines()
            .filter(|line| *line == "Read playing tone")
            .count(),
        1
    );
    assert!(!text.contains("and discard changes"), "{text}");
}

#[test]
fn undo_is_available_only_for_changes_the_session_can_restore() {
    let mut editor = LiveEditor::default();
    let original = sample(20, 3);
    let changed = sample(45, 3);
    assert!(!editor.can_undo());
    editor.completed(Action::Get, Ok(original.clone()));
    assert!(!editor.can_undo());
    editor.completed(Action::Controls, Ok(changed));
    assert!(editor.can_undo());
    editor.pending.set(drive(60));
    assert!(!editor.can_undo());
    editor.discard_staged();
    editor.completed(Action::Undo, Ok(original));
    assert!(!editor.can_undo());
    editor.completed(Action::Get, Ok(sample(45, 4)));
    assert!(!editor.can_undo());
}

#[test]
fn edit_lock_retries_only_busy_and_stops_before_open_on_cancel() {
    use line6_devices::device_lock::{LockError, wait_for_edit_lock};
    let stop = AtomicBool::new(false);
    let mut script = VecDeque::from([Err(LockError::Busy), Err(LockError::BusyHere), Ok(42)]);
    let mut delays = Vec::new();
    assert_eq!(
        wait_for_edit_lock(
            || stop.load(Ordering::Acquire),
            || script.pop_front().unwrap(),
            |delay| delays.push(delay)
        ),
        Ok(42)
    );
    assert_eq!(delays, [Duration::from_millis(500); 2]);
    let result: Result<(), _> = wait_for_edit_lock(
        || stop.load(Ordering::Acquire),
        || {
            Err(LockError::Unavailable(
                "Variax Follow could not cleanly release the rig".into(),
            ))
        },
        |_| panic!("cleanup failure must stop"),
    );
    assert!(result.unwrap_err().contains("could not cleanly release"));
    let attempts = Cell::new(0);
    let result: Result<(), _> = wait_for_edit_lock(
        || stop.load(Ordering::Acquire),
        || {
            attempts.set(attempts.get() + 1);
            Err(LockError::Busy)
        },
        |_| stop.store(true, Ordering::Release),
    );
    assert_eq!(attempts.get(), 1);
    assert!(result.unwrap_err().contains("cancelled"));
}

#[test]
fn automatic_edits_hide_progress_and_success_but_keep_errors_visible() {
    let ctx = egui::Context::default();
    let (mut app, _) = super::super::tests::connected_fixture(&ctx);
    let panel = &mut app.podxt_mut().live;
    panel.editor.set_live(true);
    panel.editor.pending.set(drive(23));
    assert!(panel.busy());
    assert!(!panel.shows_operation_progress());

    let editor = &mut panel.editor;
    editor.pending.targets.clear();
    for (action, expected) in [
        (Action::Controls, None),
        (Action::Get, Some("Read playing tone")),
        (Action::Send, Some("Send edit buffer")),
    ] {
        editor.worker = Some(EditWorker {
            recall_log: None,
            command_log: None,
            control_log: None,
            replay: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            read_generation: Arc::default(),
            action,
            device: None,
            stop: Arc::default(),
            targets: Vec::new(),
            thread: None,
        });
        assert_eq!(editor.status_text(), expected);
        assert_eq!(editor.progress_label().is_some(), expected.is_some());
    }
    editor.worker = None;
    editor.completed(Action::Controls, Ok(sample(23, 0)));
    assert_eq!(editor.status_text(), None);
    editor.completed(Action::Controls, Err("Device update failed.".into()));
    assert_eq!(editor.status_text(), Some("Device update failed."));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlResult {
    Verified,
    BadReadback,
    CloseFailed,
    PendingReply,
    ChannelChanged,
    ChannelChangedBeforeUndo,
}

#[derive(Clone)]
pub(super) struct FakeEdit {
    outcome: ControlResult,
    actions: Arc<Mutex<Vec<Action>>>,
    readback_done: std::sync::mpsc::Sender<()>,
    release: Arc<Mutex<std::sync::mpsc::Receiver<()>>>,
}

impl FakeEdit {
    pub(super) fn run(&self, job: &Job, stop: &AtomicBool) -> Result<EditOutcome, String> {
        let held = Cell::new(false);
        let writes = Cell::new(0);
        let current = job.current.as_ref().unwrap();
        let original = job.original.as_ref().unwrap();
        let control = job.action == Action::Controls;
        let channel = |index| {
            (
                PodxtRequest::QueryGlobal(Global::CurrentChannel),
                vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 0, index, 0xf7],
            )
        };
        let before_channel = if !control && self.outcome == ControlResult::ChannelChangedBeforeUndo
        {
            4
        } else {
            3
        };
        let mut script = VecDeque::from([
            (
                PodxtRequest::Identity,
                variax_workbench::identity_stage::bridge_reply(),
            ),
            channel(before_channel),
        ]);
        if before_channel == 3 {
            let value = if control {
                assert_eq!(job.targets, [drive(45)]);
                45
            } else {
                assert_eq!(job.action, Action::Undo);
                assert!(job.targets.is_empty());
                original.tone.cc(13)
            };
            let readback = if control && self.outcome == ControlResult::BadReadback {
                43
            } else {
                value
            };
            let after_channel = if control && self.outcome == ControlResult::ChannelChanged {
                4
            } else {
                3
            };
            script.extend([
                (PodxtRequest::EditBuffer, current.tone.raw.clone()),
                channel(3),
                (
                    PodxtRequest::Set(Control::Drive, Value::new(value).unwrap()),
                    Vec::new(),
                ),
                (PodxtRequest::EditBuffer, sample(readback, 3).tone.raw),
                channel(after_channel),
            ]);
        }

        let result = edit_transaction(
            job,
            stop,
            || {
                assert!(!held.replace(true));
                Ok(FakeLock(&held))
            },
            |_, run| {
                let expected_actions = if control {
                    vec![]
                } else {
                    vec![Action::Controls]
                };
                assert!(*self.actions.lock().unwrap() == expected_actions);
                let result = run(&mut FakeLink {
                    held: &held,
                    script,
                    reply: None,
                    time: &Cell::new(Duration::ZERO),
                    writes: &writes,
                });
                if control {
                    self.readback_done.send(()).unwrap();
                    self.release
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    if self.outcome == ControlResult::PendingReply {
                        job.reply_pending.store(true, Ordering::Release);
                    }
                }
                self.actions.lock().unwrap().push(job.action);
                if control && self.outcome == ControlResult::CloseFailed {
                    Err("Checked release failed.".into())
                } else {
                    result
                }
            },
        );
        assert_eq!(writes.get(), if before_channel == 3 { 7 } else { 2 });
        assert!(!held.get());
        result
    }
}

struct UndoFixture {
    editor: LiveEditor,
    device: detection::DeviceKey,
    ctx: egui::Context,
    readback_done: std::sync::mpsc::Receiver<()>,
    release: std::sync::mpsc::Sender<()>,
    actions: Arc<Mutex<Vec<Action>>>,
}

impl UndoFixture {
    fn new(outcome: ControlResult) -> Self {
        let ctx = egui::Context::default();
        let (app, _) = super::super::tests::connected_fixture(&ctx);
        let device = app.podxt().live.device.clone().unwrap();
        let (readback, readback_done) = std::sync::mpsc::channel();
        let (release, finish) = std::sync::mpsc::channel();
        let actions = Arc::new(Mutex::new(Vec::new()));
        let mut editor = LiveEditor {
            fake_edit: Some(FakeEdit {
                outcome,
                actions: Arc::clone(&actions),
                readback_done: readback,
                release: Arc::new(Mutex::new(finish)),
            }),
            ..Default::default()
        };
        editor.completed(Action::Get, Ok(sample(20, 3)));
        editor.set_live(true);
        Self {
            editor,
            device,
            ctx,
            readback_done,
            release,
            actions,
        }
    }

    fn queue_undo_while_controls_run(&mut self) {
        self.editor.queue_stage_target(
            drive(45),
            None,
            &self.ctx,
            PodxtGesture::Dial(super::super::super::diagnostics::PodxtInput::Other),
        );
        self.editor.poll(Some(&self.device), true, &self.ctx);
        self.readback_done
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        self.editor.queue_stage_target(
            drive(60),
            None,
            &self.ctx,
            PodxtGesture::Dial(super::super::super::diagnostics::PodxtInput::Other),
        );
        assert!(self.editor.can_request_undo(&self.device));
        self.editor.request_undo(&self.device, &self.ctx);
        assert!(!self.editor.has_pending());
        assert!(
            self.editor
                .status_text()
                .unwrap()
                .starts_with("Undo pending")
        );
        assert!(!self.editor.can_request_undo(&self.device));
        self.editor.request_undo(&self.device, &self.ctx);
        self.editor.queue_stage_target(
            drive(70),
            None,
            &self.ctx,
            PodxtGesture::Dial(super::super::super::diagnostics::PodxtInput::Other),
        );
        assert!(
            !self.editor.has_pending(),
            "controls cannot queue behind Undo"
        );
        assert!(
            self.editor
                .poll(Some(&self.device), true, &self.ctx)
                .is_none()
        );
        assert!(
            self.actions.lock().unwrap().is_empty(),
            "no Undo before checked release"
        );
    }

    fn poll_finished(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self
            .editor
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.thread.as_ref().unwrap().is_finished())
        {
            assert!(Instant::now() < deadline, "fake editor worker timed out");
            std::thread::yield_now();
        }
        self.editor.poll(Some(&self.device), true, &self.ctx);
    }

    fn assert_actions(&self, expected: &[Action]) {
        assert!(*self.actions.lock().unwrap() == expected);
    }
}

#[test]
fn undo_discards_unsent_live_targets_without_sending_or_applying_staged_edits() {
    let mut fixture = UndoFixture::new(ControlResult::Verified);
    let editor = &mut fixture.editor;
    editor.queue_stage_target(
        drive(60),
        None,
        &fixture.ctx,
        PodxtGesture::Dial(super::super::super::diagnostics::PodxtInput::Other),
    );
    editor.request_undo(&fixture.device, &fixture.ctx);
    assert!(!editor.has_pending());
    assert!(!editor.busy());
    editor.poll(Some(&fixture.device), true, &fixture.ctx);
    assert_eq!(
        editor.session.as_ref().unwrap().current.tone,
        sample(20, 3).tone
    );

    editor.set_live(false);
    editor.queue_stage_target(
        drive(60),
        None,
        &fixture.ctx,
        PodxtGesture::Dial(super::super::super::diagnostics::PodxtInput::Other),
    );
    assert!(!editor.can_request_undo(&fixture.device));
    editor.request_undo(&fixture.device, &fixture.ctx);
    assert_eq!(editor.pending.targets, [drive(60)]);
    assert!(editor.worker.is_none());
    fixture.assert_actions(&[]);
}

#[test]
fn queued_undo_runs_once_after_the_control_readback_and_checked_release() {
    let mut fixture = UndoFixture::new(ControlResult::Verified);
    fixture.queue_undo_while_controls_run();
    assert_eq!(fixture.editor.draft_counts(), (0, 0));
    fixture.release.send(()).unwrap();
    fixture.poll_finished();
    assert_eq!(fixture.editor.draft_counts(), (1, 0));
    assert!(fixture.editor.worker.as_ref().unwrap().action == Action::Undo);
    fixture.poll_finished();
    assert_eq!(fixture.editor.draft_counts(), (0, 0));
    assert_eq!(
        fixture.editor.status_text(),
        Some("Original snapshot verified byte for byte.")
    );
    assert_eq!(
        fixture.editor.session.as_ref().unwrap().current.tone,
        sample(20, 3).tone
    );
    assert!(!fixture.editor.busy());
    fixture.assert_actions(&[Action::Controls, Action::Undo]);
}

#[test]
fn queued_snapshot_undo_after_direct_history_resets_that_history() {
    let mut fixture = UndoFixture::new(ControlResult::Verified);
    let prior = sample(30, 3);
    fixture.editor.record_direct_history(&prior, false);
    fixture.editor.accept_follow_edit(prior.clone(), true);
    assert!(
        fixture
            .editor
            .history_available(variax_workbench::HistoryAction::Undo)
    );
    assert_eq!(fixture.editor.draft_counts(), (1, 0));
    fixture.queue_undo_while_controls_run();
    fixture.release.send(()).unwrap();
    fixture.poll_finished();
    assert!(
        !fixture
            .editor
            .history_available(variax_workbench::HistoryAction::Undo)
    );
    fixture.poll_finished();
    assert_eq!(
        fixture.editor.session.as_ref().unwrap().current.tone,
        sample(20, 3).tone
    );
    assert_eq!(fixture.editor.draft_counts(), (0, 0));
    assert!(
        !fixture
            .editor
            .history_available(variax_workbench::HistoryAction::Undo)
    );
    fixture.assert_actions(&[Action::Controls, Action::Undo]);
}

#[test]
fn queued_undo_drops_after_unverified_controls_or_ambiguous_reply() {
    for (outcome, reason) in [
        (ControlResult::BadReadback, "read back"),
        (ControlResult::CloseFailed, "Checked release failed"),
        (ControlResult::PendingReply, "reply may still be pending"),
        (ControlResult::ChannelChanged, "playing channel changed"),
    ] {
        let mut fixture = UndoFixture::new(outcome);
        fixture.queue_undo_while_controls_run();
        fixture.release.send(()).unwrap();
        fixture.poll_finished();
        let status = fixture.editor.status_text().unwrap();
        assert!(
            status.starts_with("Undo cancelled.") && status.contains(reason),
            "{status}"
        );
        assert!(!fixture.editor.busy());
        assert!(!fixture.editor.can_request_undo(&fixture.device));
        fixture.assert_actions(&[Action::Controls]);
    }
}

#[test]
fn queued_undo_rechecks_the_playing_channel_before_restore_writes() {
    let mut fixture = UndoFixture::new(ControlResult::ChannelChangedBeforeUndo);
    fixture.queue_undo_while_controls_run();
    fixture.release.send(()).unwrap();
    fixture.poll_finished();
    fixture.poll_finished();
    assert!(
        fixture
            .editor
            .status_text()
            .unwrap()
            .contains("playing channel changed")
    );
    assert!(fixture.editor.needs_refresh());
    fixture.assert_actions(&[Action::Controls, Action::Undo]);
}

#[test]
fn queued_undo_is_cleared_on_attachment_change_or_cancel() {
    for detach in [true, false] {
        let mut fixture = UndoFixture::new(ControlResult::Verified);
        fixture.queue_undo_while_controls_run();
        if detach {
            fixture.editor.cancel();
            fixture.editor.detach_attachment();
        } else {
            fixture
                .editor
                .cancel_queued_undo("The pending restore was cancelled.");
            assert!(
                !fixture
                    .editor
                    .worker
                    .as_ref()
                    .unwrap()
                    .stop
                    .load(Ordering::Acquire)
            );
        }
        fixture.release.send(()).unwrap();
        fixture.poll_finished();
        assert!(
            fixture
                .editor
                .status_text()
                .unwrap()
                .starts_with("Undo cancelled.")
        );
        assert!(!fixture.editor.busy());
        if !detach {
            assert_eq!(
                fixture.editor.session.as_ref().unwrap().current.tone,
                sample(45, 3).tone
            );
        }
        fixture.assert_actions(&[Action::Controls]);
    }
}

#[test]
fn undo_never_queues_behind_non_control_jobs() {
    let mut fixture = UndoFixture::new(ControlResult::Verified);
    for action in [
        Action::Get,
        Action::Send,
        Action::ResendWholeTone,
        Action::Undo,
        Action::Recall(sample(20, 3).channel),
    ] {
        fixture.editor.worker = Some(EditWorker {
            recall_log: None,
            command_log: None,
            control_log: None,
            replay: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            read_generation: Arc::default(),
            action,
            device: Some(fixture.device.clone()),
            stop: Arc::default(),
            targets: Vec::new(),
            thread: None,
        });
        fixture.editor.request_undo(&fixture.device, &fixture.ctx);
        assert!(fixture.editor.queued_undo.is_none());
    }
}

#[test]
fn queued_undo_expires_when_a_fresh_read_updates_the_snapshot() {
    let mut fixture = UndoFixture::new(ControlResult::Verified);
    fixture.queue_undo_while_controls_run();
    let other_channel = sample(87, 4);
    fixture.editor.accept_follow(other_channel.clone());
    fixture.release.send(()).unwrap();
    fixture.poll_finished();
    assert_eq!(
        fixture.editor.status_text(),
        Some("Undo cancelled. The playing tone changed.")
    );
    let active = fixture.editor.session.as_ref().unwrap();
    assert_eq!(active.current.channel, other_channel.channel);
    assert_eq!(active.original.tone, other_channel.tone);
    fixture.assert_actions(&[Action::Controls]);
}

#[cfg(target_os = "linux")]
#[test]
fn read_snapshot_provenance_requires_the_same_uninterrupted_owner() {
    use detection::ordered::AfterExchange;
    use std::sync::mpsc;

    struct FakeReceiver {
        ready: Option<mpsc::Sender<()>>,
        packets: mpsc::Receiver<Vec<u8>>,
    }
    impl Link for FakeReceiver {
        fn path(&self) -> line6_devices::session::Path {
            line6_devices::session::Path::PodxtMidi
        }
        fn check_receive_continuity(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            panic!("provenance test must not write")
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            if let Some(ready) = self.ready.take() {
                ready.send(()).unwrap();
            }
            match self.packets.recv_timeout(wait) {
                Ok(packet) => Ok(Some(packet)),
                Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
                Err(mpsc::RecvTimeoutError::Disconnected) => Ok(None),
            }
        }
        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }
        fn pause(&mut self, _: Duration) {}
    }

    let ctx = egui::Context::default();
    let (app, _) = super::super::tests::connected_fixture(&ctx);
    let device = app.podxt().live.device.clone().unwrap();
    let ingress = Arc::new(detection::PodxtSaveIngress::default());
    ingress.set_follow_repaint(Some(&ctx));
    let stopping = Arc::new(AtomicBool::new(false));
    let (ready, wait_ready) = mpsc::channel();
    let (packets, receive_packets) = mpsc::channel();
    let worker = std::thread::spawn({
        let ingress = Arc::clone(&ingress);
        let attachment = device.attachment.clone();
        let stopping = Arc::clone(&stopping);
        move || {
            detection::ordered::run_fixture(
                &attachment,
                &ingress,
                &AtomicBool::new(false),
                FakeReceiver {
                    ready: Some(ready),
                    packets: receive_packets,
                },
                || stopping.load(Ordering::Acquire),
                |_| Ok(()),
            );
        }
    });
    wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
    let source = sample(20, 17);
    let read_snapshot = source.clone();
    let retained_ingress = Arc::clone(&ingress);
    let attachment = device.attachment.clone();
    let ticket = ingress
        .ordered
        .submit_retained_nonblocking(&device.attachment, ReadBufferPolicy, None, move |_, _| {
            let generation = retained_ingress
                .ordered
                .capture_owner_generation(&attachment);
            Ok(AfterExchange::Retain((read_snapshot, generation)))
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let (snapshot, generation) = loop {
        match ticket.try_result() {
            Err(mpsc::TryRecvError::Empty) => {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            result => break result.unwrap().unwrap().unwrap(),
        }
    };
    let mut editor = LiveEditor {
        ordered_ingress: Some(Arc::clone(&ingress)),
        ..Default::default()
    };
    editor.completed(Action::Get, Ok(snapshot.clone()));
    editor.set_live(true);
    editor.snapshot_provenance = Some(SnapshotProvenance {
        device: device.clone(),
        snapshot: snapshot.clone(),
        generation: Some(generation.clone()),
    });
    assert_eq!(
        editor.queued_snapshot_generation(&device),
        Some(generation.clone())
    );
    let mut different_device = device.clone();
    different_device.attachment.path.push_str("-replacement");
    assert!(
        editor
            .queued_snapshot_generation(&different_device)
            .is_none()
    );
    editor.snapshot_provenance.as_mut().unwrap().generation = None;
    assert!(
        editor.queued_snapshot_generation(&device).is_none(),
        "released read has no continuity proof"
    );
    editor.snapshot_provenance.as_mut().unwrap().generation = Some(generation.clone());
    packets.send(vec![0xc0, 18]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while ingress.ordered.channel_generation(&device.attachment) == Some(generation.clone()) {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(
        editor.queued_snapshot_generation(&device).is_none(),
        "physical channel changed"
    );
    let changed_generation = ingress
        .ordered
        .channel_generation(&device.attachment)
        .unwrap();
    packets.send(vec![0xc0, 17]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while ingress.ordered.channel_generation(&device.attachment) == Some(changed_generation.clone())
    {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(
        editor.queued_snapshot_generation(&device).is_none(),
        "returning to the old channel does not restore proof"
    );
    stopping.store(true, Ordering::Release);
    worker.join().unwrap();
    assert!(
        editor.queued_snapshot_generation(&device).is_none(),
        "released owner cannot validate proof"
    );
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn released_editor_read_records_snapshot_but_no_receiver_continuity() {
    let ctx = egui::Context::default();
    let (app, _) = super::super::tests::connected_fixture(&ctx);
    let device = app.podxt().live.device.clone().unwrap();
    let mut editor = LiveEditor {
        fake_get: true,
        ..Default::default()
    };
    editor.set_live(true);
    editor.get(&device, &ctx, None);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if editor.poll(Some(&device), true, &ctx).is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "fake Get did not finish");
        std::thread::yield_now();
    }
    let proof = editor
        .snapshot_provenance
        .as_ref()
        .expect("actual read snapshot");
    assert_eq!(proof.device, device);
    let current = editor.direct_current().unwrap();
    assert_eq!(proof.snapshot.channel, current.channel);
    assert_eq!(proof.snapshot.tone, current.tone);
    assert_eq!(proof.snapshot.packs, current.packs);
    assert!(
        proof.generation.is_none(),
        "checked release does not prove a new receiver"
    );
    assert!(editor.queued_snapshot_generation(&device).is_none());
    editor.accept_follow(current.clone());
    assert!(
        editor.snapshot_provenance.is_none(),
        "new editor state discards read evidence"
    );
}
