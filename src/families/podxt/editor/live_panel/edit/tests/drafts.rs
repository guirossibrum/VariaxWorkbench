use super::*;
use crate::editor::podxt_panel::live_panel::tests::valid_dump;
use line6_devices::session::Path as MidiPath;

#[test]
fn same_channel_is_only_already_playing_when_its_draft_matches() {
    let ctx = egui::Context::default();
    let (app, _) = super::super::super::tests::connected_fixture(&ctx);
    let device = app.podxt().live.device.as_ref().unwrap();
    let before = sample(20, 3);
    let after = sample(45, 3);
    let mut editor = LiveEditor::default();
    editor.publish_test_edit(device, before.clone(), after.clone());
    assert!(editor.already_playing(after.channel));
    editor.accept_follow(before.clone());
    assert_eq!(
        editor.playing_draft_status(before.channel),
        Some(PlayingDraftStatus::Differs)
    );
    assert!(!editor.already_playing(before.channel));
    editor.invalidate_follow_selection();
    assert!(!editor.already_playing(before.channel));
}

#[test]
fn a_direct_drag_is_one_history_step_and_channel_changes_keep_its_history() {
    use HistoryAction::*;
    let mut editor = LiveEditor::default();
    let original = sample(20, 3);
    let second = sample(31, 4);
    editor.accept_follow(original.clone());
    for drive in [21, 30, 45] {
        let after = sample(drive, 3);
        editor.record_direct_history(&after, true);
        editor.accept_follow_edit(after, true);
    }
    editor.finish_history_gesture();
    editor.accept_follow(second);
    assert!(!editor.history_available(Undo));
    let saved_draft = sample(45, 3);
    editor.accept_library_selection(original.clone(), Some(saved_draft.tone.clone()));
    assert!(editor.history_available(Undo));
    assert!(editor.prepare_history(Undo).unwrap().is_some());
    editor.accept_history(original.clone(), Undo);
    assert!(!editor.history_available(Undo));
    assert!(editor.history_available(Redo));
    assert_eq!(editor.draft_counts(), (0, 0));
    editor.accept_history(saved_draft.clone(), Redo);
    assert!(editor.history_available(RevertToOriginal));

    editor.accept_stored(&podxt::StoredTone {
        location: saved_draft.channel,
        tone: saved_draft.tone.clone(),
    });
    assert!(!editor.history_available(Undo));
    assert!(!editor.history_available(RevertToOriginal));
    let after = sample(66, 3);
    editor.record_direct_history(&after, false);
    editor.accept_follow_edit(after.clone(), true);
    editor.complete_job(Action::Get, false, Ok(EditOutcome::Buffer(after)), None);
    assert!(!editor.history_available(RevertToOriginal));
}

#[test]
fn checked_edits_keep_separate_drafts_through_failures_and_attachment_changes() {
    let ctx = egui::Context::default();
    let (app, _) = super::super::super::tests::connected_fixture(&ctx);
    let device = app.podxt().live.device.as_ref().unwrap();
    let a = sample(20, 3);
    let b = sample(30, 4);
    let mut editor = LiveEditor::default();
    let draft_a = sample(45, 3);
    editor.publish_test_edit(device, a.clone(), draft_a.clone());
    let saved_draft_a = TonePayload::from_dump(&draft_a.tone).unwrap();
    assert_eq!(editor.draft(a.channel), Some(&saved_draft_a));

    for action in [Action::Get, Action::Recall(b.channel), Action::Controls] {
        assert!(
            editor
                .complete_job(action, false, Err("Unverified reply".into()), None)
                .is_none()
        );
        assert_eq!(editor.draft(a.channel), Some(&saved_draft_a));
        assert_eq!(
            editor.playing_draft_status(a.channel),
            Some(PlayingDraftStatus::Unverified)
        );
    }
    editor.accept_follow(b.clone());
    for (stopped, pending_reply) in [(true, false), (false, true)] {
        editor.reply_pending.store(pending_reply, Ordering::Release);
        editor.complete_job(
            Action::Controls,
            stopped,
            Ok(EditOutcome::Buffer(sample(47, 4))),
            None,
        );
        assert!(editor.draft(b.channel).is_none());
        editor.reply_pending.store(false, Ordering::Release);
        editor.accept_follow(b.clone());
    }

    editor.complete_job(
        Action::Send,
        false,
        Ok(EditOutcome::Buffer(sample(56, 4))),
        None,
    );
    assert_eq!(editor.draft_counts(), (2, 0));
    editor.complete_job(Action::Undo, false, Ok(EditOutcome::Buffer(b)), None);
    assert_eq!(editor.draft_counts(), (1, 0));

    editor.accept_follow(a.clone());
    editor.complete_job(
        Action::Controls,
        false,
        Ok(EditOutcome::Buffer(a.clone())),
        None,
    );
    assert_eq!(editor.draft(a.channel), Some(&saved_draft_a));

    editor.detach_attachment();
    // Even a fresh read of the same channel and tone cannot rebind the old draft.
    editor.accept_follow(a.clone());
    assert_eq!(editor.draft_counts(), (0, 1));
    assert!(editor.draft(a.channel).is_none());
    assert_eq!(
        editor.drafts.previous_attachments[0][&a.channel.address()].payload,
        saved_draft_a
    );

    assert_eq!(editor.session.unwrap().current.tone, a.tone);
}

#[test]
fn only_matching_verified_explicit_store_clears_the_channel_draft() {
    let ctx = egui::Context::default();
    let (app, _) = super::super::super::tests::connected_fixture(&ctx);
    let device = app.podxt().live.device.as_ref().unwrap();
    let mut editor = LiveEditor::default();
    let original = sample(20, 3);
    let edited = sample(48, 3);
    editor.publish_test_edit(device, original.clone(), edited.clone());
    editor.reconcile_stored(&podxt::StoredTone {
        location: original.channel,
        tone: original.tone,
    });
    editor.reconcile_stored(&podxt::StoredTone {
        location: sample(20, 4).channel,
        tone: edited.tone.clone(),
    });
    assert_eq!(editor.draft_counts(), (1, 0));
    editor.reconcile_stored(&podxt::StoredTone {
        location: edited.channel,
        tone: edited.tone.clone(),
    });
    assert_eq!(editor.draft_counts(), (0, 0));
    assert_eq!(editor.session.unwrap().current.tone, edited.tone);
}

type Script = VecDeque<(Vec<u8>, Vec<u8>)>;

struct ScriptedLink<'a> {
    script: &'a mut Script,
    reply: Option<Vec<u8>>,
    now: Duration,
}

impl Link for ScriptedLink<'_> {
    fn path(&self) -> MidiPath {
        MidiPath::PodxtMidi
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (expected, reply) = self.script.pop_front().expect("unexpected MIDI request");
        assert_eq!(bytes, expected);
        self.reply = (!reply.is_empty()).then_some(reply);
        Ok(())
    }

    fn read(&mut self, duration: Duration) -> Result<Option<Vec<u8>>, String> {
        self.now += duration;
        Ok(self.reply.take())
    }

    fn elapsed(&self) -> Duration {
        self.now
    }

    fn pause(&mut self, duration: Duration) {
        self.now += duration;
    }
}

fn selection_script(channel: Location) -> Script {
    [(
        vec![0xc0, u8::try_from(channel.index()).unwrap()],
        Vec::new(),
    )]
    .into()
}

fn draft_script(draft: &EditorBuffer) -> Script {
    assert_eq!(&draft.tone.raw[4..6], &[0x03, 0x74]);
    [(draft.tone.raw.clone(), Vec::new())].into()
}

type Release = Box<dyn FnOnce() -> Result<(), String> + Send>;
type Dispatches = Arc<Mutex<VecDeque<(Action, Script, Release)>>>;

struct Fixture {
    ctx: egui::Context,
    app: Workbench,
    panel: LivePanel,
    a: EditorBuffer,
    b: EditorBuffer,
    draft: EditorBuffer,
    dispatches: Dispatches,
}

impl Fixture {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let (mut app, _) = super::super::super::tests::connected_fixture(&ctx);
        let mut panel = std::mem::take(&mut app.podxt_mut().live);
        let device = panel.device.clone().unwrap();
        let mut a = sample(0, 1);
        let mut tone =
            pod_preset::podxt_tone_from_dump(&valid_dump("Class A-30 TB"), BankKind::Tones)
                .unwrap();
        tone.set_table_model(
            "STOMP_MODEL",
            0x0205_0000,
            4,
            false,
            &pod_preset::UnknownPodDefaults,
        )
        .unwrap();
        let payload = TonePayload::from_bytes(tone.to_podxt_payload().unwrap()).unwrap();
        a.tone = payload.edit_dump();
        let mut b = sample(0, 2);
        b.tone = valid_dump("Saved B");
        let mut draft = a.clone();
        draft.tone.raw[7 + 111] = 47;

        panel
            .editor
            .publish_test_edit(&device, a.clone(), draft.clone());
        panel.editor.accept_follow(a.clone());
        panel.resume_live = true;
        panel.accept_editor_read(a.clone(), &ctx);
        panel.live_since = Some(Instant::now() - Duration::from_secs(1));
        panel.initial_refresh = false;
        for saved in [&a, &b] {
            panel
                .snapshot
                .library
                .insert(saved.channel.address(), saved.tone.clone());
        }
        let dispatches = Dispatches::default();
        let queue = Arc::clone(&dispatches);
        panel.editor.fake_native_admission = true;
        panel.editor.fake_dispatch = Some(Arc::new(move |job, stop| {
            let (action, mut script, release) = queue
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected edit dispatch");
            assert_eq!(job.action, action);
            let held = Cell::new(false);
            let result = edit_transaction(
                job,
                stop,
                || {
                    assert!(!held.replace(true));
                    Ok(FakeLock(&held))
                },
                |_, run| {
                    assert!(held.get());
                    let result = run(&mut ScriptedLink {
                        script: &mut script,
                        reply: None,
                        now: Duration::ZERO,
                    });
                    assert!(held.get());
                    assert!(
                        script.is_empty(),
                        "{:?} did not exhaust its expected traffic",
                        job.action
                    );
                    // The script whitelists each request, including every write.
                    // A store or any extra upload fails the test.
                    checked_release(job.operation(), release)?;
                    result
                },
            );
            assert!(!held.get());
            result
        }));
        Self {
            ctx,
            app,
            panel,
            a,
            b,
            draft,
            dispatches,
        }
    }

    fn expect(&self, action: Action, script: Script) {
        self.expect_release(action, script, || Ok(()));
    }

    fn expect_release(
        &self,
        action: Action,
        script: Script,
        release: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.dispatches
            .lock()
            .unwrap()
            .push_back((action, script, Box::new(release)));
    }

    fn notice(&mut self, target: Location) {
        let tab = self.app.tabs.entries[0].device.as_mut().unwrap();
        let observed_at = tab
            .device
            .podxt_program
            .map_or(self.panel.live_since.unwrap(), |notice| {
                notice.observed_at + Duration::from_millis(1)
            });
        tab.device.podxt_program = Some(detection::SimulatedPodxtProgram {
            channel: target.index() as u8,
            observed_at,
        });
        assert!(!self.panel.set_device(Some(tab)));
    }

    fn select(&mut self, target: Location, physical: bool) {
        if physical {
            self.notice(target);
            self.panel.poll_follow(&self.ctx);
        } else {
            self.panel.recall(target, &self.ctx);
        }
        if !physical {
            assert!(
                self.panel.editor.worker.is_some(),
                "selection was not dispatched"
            );
        }
    }

    fn wait_worker(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let thread = self
            .panel
            .editor
            .worker
            .as_ref()
            .unwrap()
            .thread
            .as_ref()
            .unwrap();
        while !thread.is_finished() {
            assert!(Instant::now() < deadline, "worker did not finish");
            std::thread::yield_now();
        }
    }

    fn finish(&mut self) {
        self.wait_worker();
        self.panel.poll(&self.ctx);
    }

    fn assert_retained(&self) {
        let editor = &self.panel.editor;
        assert_eq!(
            editor.draft(self.a.channel),
            Some(&TonePayload::from_dump(&self.draft.tone).unwrap())
        );
        assert!(editor.draft(self.b.channel).is_none());
        for saved in [&self.a, &self.b] {
            assert_eq!(self.panel.stored_tone(saved.channel), Some(&saved.tone));
        }
    }

    fn assert_idle(&self) {
        assert!(!self.panel.busy());
        assert!(self.dispatches.lock().unwrap().is_empty());
    }
}

#[test]
fn dispatcher_replays_a_retained_draft_for_app_and_footswitch_selection() {
    for physical in [false, true] {
        use variax_workbench::session_log::{SessionLog, Severity};
        let mut f = Fixture::new();
        let log_dir = tempfile::tempdir().unwrap();
        let (sink, guard) =
            SessionLog::open_lossless_for_test(Some(log_dir.path().join("log")), Severity::Trace);
        f.panel.editor.use_session_log(sink.clone());
        assert_eq!(
            f.panel.playing_draft_status(),
            Some(PlayingDraftStatus::Differs)
        );
        let edit = variax_workbench::podxt_live_actions::direct::Edit::parameters(
            &f.a,
            &[("STOMP_PARAM2", (25.0_f32 / 127.0).to_bits())],
        )
        .unwrap();
        let affects_sync = edit.affects_sync();
        let mut cc_script = Script::from([(vec![0xb0, 79, 25], Vec::new())]);
        let mut quiet = Quiet;
        let mut session = MidiSession::new(
            ScriptedLink {
                script: &mut cc_script,
                reply: None,
                now: Duration::ZERO,
            },
            &hardware_gates::PodxtEditorWrite,
            &mut quiet,
        );
        let edited = edit.send(&mut session, false, &mut false).unwrap();
        assert!(cc_script.is_empty());
        assert_eq!(edited.tone.raw[7 + 111], 25);
        f.draft = edited;
        f.panel
            .editor
            .accept_follow_edit(f.draft.clone(), affects_sync);
        f.panel.update_playing(f.draft.clone());
        if !physical {
            f.expect(Action::Recall(f.b.channel), selection_script(f.b.channel));
        }
        f.expect(Action::ReplayDraft(f.a.channel), draft_script(&f.draft));

        f.select(f.b.channel, physical);
        if !physical {
            f.finish();
        }
        assert!(!f.panel.busy(), "B has no draft");
        assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&f.b.tone));

        assert!(f.panel.channel_modified(f.a.channel));
        assert!(!f.panel.channel_modified(f.b.channel));

        f.select(f.a.channel, physical);
        assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&f.b.tone));
        f.finish();
        assert_eq!(f.panel.playing_channel(), Some(f.a.channel));
        assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&f.draft.tone));
        assert_eq!(
            f.panel.playing_draft_status(),
            Some(PlayingDraftStatus::Playing)
        );
        assert!(f.panel.channel_modified(f.a.channel));
        f.assert_retained();
        f.assert_idle();

        drop(guard);
        let log = std::fs::read_to_string(sink.status().path.unwrap()).unwrap();
        assert!(!log.contains("Class A-30 TB") && !log.contains("Saved B"));
        let rows: Vec<serde_json::Value> = log
            .lines()
            .map(|row| serde_json::from_str(row).unwrap())
            .collect();
        let request = rows
            .iter()
            .position(|row| {
                if physical {
                    row["podxt_action"] == "follow_playing_tone"
                        && row["disposition"] == "applied"
                        && rows.iter().any(|sent| {
                            sent["operation"] == row["operation"]
                                && sent["podxt_action"] == "replay_session_draft"
                        })
                } else {
                    row["reason"] == "requested" && row["target"] == f.a.channel.index()
                }
            })
            .unwrap();
        let id = &rows[request]["operation"];
        assert!(rows[request..].iter().any(|row| row["operation"] == *id
            && row["observation"]["request"] == "PodxtEditBufferWrite"
            && row["observation"]["outcome"] == "Sent"));
    }
}

#[test]
fn failed_draft_selection_release_keeps_the_draft_and_previous_display() {
    let mut f = Fixture::new();
    f.select(f.b.channel, true);
    f.expect_release(
        Action::ReplayDraft(f.a.channel),
        draft_script(&f.draft),
        || Err("selection release failed".into()),
    );
    f.select(f.a.channel, false);
    f.finish();
    assert!(
        f.panel
            .editor
            .status_text()
            .unwrap()
            .contains("selection release failed")
    );
    assert!(f.panel.editor.needs_refresh());
    assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&f.b.tone));
    f.assert_retained();
    f.assert_idle();
}

#[test]
fn a_newer_physical_program_is_applied_after_an_inflight_click() {
    let mut f = Fixture::new();
    let physical = Location::tone_from_label("3A").unwrap();
    let physical_tone = valid_dump("Physical 3A");
    f.panel
        .snapshot
        .library
        .insert(physical.address(), physical_tone.clone());

    f.expect(Action::Recall(f.b.channel), selection_script(f.b.channel));
    f.select(f.b.channel, false);
    f.wait_worker();
    f.notice(physical);
    f.finish();
    f.panel.poll_follow(&f.ctx);
    assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&physical_tone));
    f.assert_retained();
    f.assert_idle();
}

#[test]
fn stale_replay_completion_cannot_publish_after_a_notice_or_reattachment() {
    for detach in [false, true] {
        let mut f = Fixture::new();
        let (closing, wait_for_close) = std::sync::mpsc::channel();
        let (release, wait_for_release) = std::sync::mpsc::channel();
        f.expect_release(
            Action::ReplayDraft(f.a.channel),
            draft_script(&f.draft),
            move || {
                closing.send(()).unwrap();
                wait_for_release
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
                Ok(())
            },
        );

        f.select(f.b.channel, true);
        f.select(f.a.channel, true);
        wait_for_close.recv_timeout(Duration::from_secs(5)).unwrap();
        f.panel.poll(&f.ctx);
        assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&f.b.tone));
        if detach {
            assert!(!f.panel.set_device(None));
            assert!(f.panel.set_device(f.app.tabs.entries[0].device.as_ref()));
            f.panel.initial_refresh = false;
        } else {
            f.notice(f.b.channel);
        }
        release.send(()).unwrap();
        f.finish();

        if detach {
            assert!(f.panel.snapshot.tone.is_none());
            assert_eq!(f.panel.draft_counts(), (0, 1));
        } else {
            assert_eq!(f.panel.snapshot.tone.as_ref(), Some(&f.b.tone));
            assert!(f.panel.editor.needs_refresh());
            f.assert_retained();
        }
        f.assert_idle();
    }
}

#[test]
fn post_sync_audition_updates_the_playing_image_without_creating_an_imported_draft() {
    let saved = sample(20, 3);
    let edited = sample(48, 3);
    let mut editor = LiveEditor::default();
    let playing = editor.accept_library_selection(saved.clone(), Some(edited.tone.clone()));
    assert_eq!(playing.tone, edited.tone);
    assert!(editor.draft(saved.channel).is_none());

    editor
        .drafts
        .mark_unsynchronized(saved.channel, TonePayload::from_dump(&edited.tone).unwrap());
    editor.accept_library_selection(saved.clone(), Some(edited.tone));
    assert!(!editor.draft_is_imported(saved.channel));
}

#[test]
fn reconnect_read_waits_for_identity_across_reenumeration() {
    let temp = tempfile::tempdir().unwrap();
    let mut f = Fixture::new();
    f.app.defaults.preferences = Some(temp.path().join("preferences"));
    f.panel.editor.fake_dispatch = None;
    f.panel.editor.use_fake_get();
    f.panel.set_device(None);
    for _ in 0..2 {
        let tab = f.app.tabs.entries[0].device.as_mut().unwrap();
        tab.device.key.attachment.generation += 1;
        tab.device.podxt_identity_in_progress = true;
        f.panel.set_device(Some(tab));
        f.panel.poll(&f.ctx);
        assert_eq!(
            f.panel.attachment_read,
            Some(PodxtAction::ReadReconnectTone)
        );
        assert!(f.panel.editor.worker.is_none());
        f.panel.set_device(None);
    }
    let tab = f.app.tabs.entries[0].device.as_mut().unwrap();
    tab.device.key.attachment.generation += 1;
    tab.device.podxt_identity_in_progress = true;
    f.panel.set_device(Some(tab));
    f.panel.poll(&f.ctx);
    assert_eq!(
        f.panel.attachment_read,
        Some(PodxtAction::ReadReconnectTone)
    );
    assert!(f.panel.editor.worker.is_none());
    tab.device.podxt_identity_in_progress = false;
    f.panel.set_device(Some(tab));
    f.panel.poll(&f.ctx);
    if f.panel.editor.worker.is_some() {
        f.finish();
    }
    assert!(!f.panel.playing_unverified());
    assert!(f.panel.attachment_read.is_none());
    assert_eq!(
        f.panel.snapshot.tone.as_ref().unwrap().name(),
        "Read Live Tone"
    );
}

#[test]
fn reconnect_reads_once_and_keeps_the_previous_playing_draft() {
    for dirty in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let mut f = Fixture::new();
        f.app.defaults.preferences = Some(temp.path().join("preferences"));
        f.panel.editor.fake_dispatch = None;
        f.panel.editor.use_fake_get();
        let saved = TonePayload::from_dump(&f.draft.tone).unwrap();
        if !dirty {
            f.panel.editor.discard_drafts();
        }
        assert!(!f.panel.set_device(None));
        f.app.tabs.entries[0]
            .device
            .as_mut()
            .unwrap()
            .device
            .key
            .attachment
            .generation += 1;
        assert!(f.panel.set_device(f.app.tabs.entries[0].device.as_ref()));
        f.panel.poll(&f.ctx);
        if f.panel.editor.worker.is_some() {
            f.finish();
        }
        assert_eq!(
            f.panel.snapshot.tone.as_ref().unwrap().name(),
            "Read Live Tone"
        );
        assert!(!f.panel.playing_unverified());
        assert!(f.panel.live_editing);
        if dirty {
            assert_eq!(
                f.panel.editor.drafts.previous_attachments[0]
                    .get(&f.a.channel.address())
                    .unwrap()
                    .payload,
                saved
            );
        } else {
            assert_eq!(f.panel.editor.draft_counts(), (0, 0));
        }
        assert!(f.panel.attachment_read.is_none());
        f.panel.poll(&f.ctx);
        assert!(!f.panel.editor.busy());
    }
}

#[test]
fn failed_reconnect_read_keeps_the_playing_tone_locked() {
    let temp = tempfile::tempdir().unwrap();
    let mut f = Fixture::new();
    f.app.defaults.preferences = Some(temp.path().join("preferences"));
    f.panel.editor.fake_dispatch = Some(Arc::new(|job, _| {
        assert_eq!(job.action, Action::Get);
        Err("fake read failure".into())
    }));
    assert!(!f.panel.set_device(None));
    f.app.tabs.entries[0]
        .device
        .as_mut()
        .unwrap()
        .device
        .key
        .attachment
        .generation += 1;
    assert!(f.panel.set_device(f.app.tabs.entries[0].device.as_ref()));
    f.panel.poll(&f.ctx);
    if f.panel.editor.worker.is_some() {
        f.finish();
    }
    assert!(f.panel.playing_unverified());
    assert!(f.panel.attachment_read.is_none());
    assert!(!f.panel.editor.recall_ready());
    f.panel.poll(&f.ctx);
    assert!(!f.panel.editor.busy());
}

#[test]
fn reconnect_preserves_staged_controls_as_a_draft_without_sending() {
    let temp = tempfile::tempdir().unwrap();
    let mut f = Fixture::new();
    f.app.defaults.preferences = Some(temp.path().join("preferences"));
    f.panel.editor.fake_dispatch = None;
    f.panel.editor.use_fake_get();
    f.panel.enter_edit();
    f.panel.editor.stage_test_target(drive(88));
    let expected =
        TonePayload::from_bytes(f.panel.editor.stage_payload(&f.a.tone).unwrap()).unwrap();
    assert!(!f.panel.set_device(None));
    f.app.tabs.entries[0]
        .device
        .as_mut()
        .unwrap()
        .device
        .key
        .attachment
        .generation += 1;
    assert!(f.panel.set_device(f.app.tabs.entries[0].device.as_ref()));
    f.panel.poll(&f.ctx);
    if f.panel.editor.worker.is_some() {
        f.finish();
    }
    assert_eq!(
        f.panel.snapshot.tone.as_ref().unwrap().name(),
        "Read Live Tone"
    );
    assert!(!f.panel.playing_unverified());
    assert!(!f.panel.editor.has_pending());
    assert!(
        f.panel
            .editor
            .drafts
            .previous_attachments
            .iter()
            .any(|drafts| drafts
                .get(&f.a.channel.address())
                .is_some_and(|draft| draft.payload == expected))
    );
    f.panel.poll(&f.ctx);
    assert!(!f.panel.editor.busy());
}
