use super::*;
use crate::editor::podxt_panel::live_panel::tests::{FakeLock, connected_fixture};
use line6_devices::backup::BackupFolder;
use line6_devices::session::{Path as MidiPath, Request};
use podxt::PodxtRequest;
use std::cell::Cell;
use std::collections::VecDeque;
use variax_workbench::session_log::{Endpoint, SessionLog, Severity};

struct ScriptedLink<'a> {
    held: &'a Cell<bool>,
    control: &'a StoreControl,
    script: VecDeque<(Vec<u8>, Vec<u8>)>,
    reply: Option<Vec<u8>>,
    clock: Duration,
}

impl Link for ScriptedLink<'_> {
    fn path(&self) -> MidiPath {
        MidiPath::PodxtMidi
    }

    fn write(&mut self, frame: &[u8]) -> Result<(), String> {
        assert!(self.held.get());
        let (expected, reply) = self.script.pop_front().expect("unexpected write");
        assert_eq!(frame, expected);
        if frame.get(5).is_some_and(|byte| *byte == 0x71) {
            assert!(self.control.started());
            assert!(!self.control.cancel());
        }
        self.reply = (!reply.is_empty()).then_some(reply);
        Ok(())
    }

    fn read(&mut self, duration: Duration) -> Result<Option<Vec<u8>>, String> {
        assert!(self.held.get());
        self.clock += duration;
        Ok(self.reply.take())
    }

    fn elapsed(&self) -> Duration {
        self.clock
    }

    fn pause(&mut self, duration: Duration) {
        self.clock += duration;
    }
}

impl Drop for ScriptedLink<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.held.get(), "rig lock must outlive the store transport");
            assert!(self.script.is_empty(), "unfulfilled store transcript");
        }
    }
}

fn fixture(root: &std::path::Path) -> (PreparedStore, Vec<u8>, Location) {
    let mut raw = vec![0; podxt::EDIT_BUFFER_LEN];
    raw[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    raw[7..11].copy_from_slice(b"Test");
    raw[167] = 0xf7;
    let mut folder = BackupFolder::create(root, "backup").unwrap();
    folder.record("PODxt Live library backup at 2024-01-01 00:00:00 UTC.".into());
    folder
        .file(
            "identity.syx",
            &variax_workbench::identity_stage::bridge_reply(),
        )
        .unwrap();
    for slot in Location::all(&BankKind::ALL) {
        folder
            .file(&podxt::backup::podxt_entry_name(slot), &raw)
            .unwrap();
    }
    let path = folder.finish(true).unwrap();
    let slot = Location::new(BankKind::Tones, 64).unwrap();
    let plan = podxt::prepare_tone_store(&path, slot, StoreSource::OriginalSlot).unwrap();
    (plan, raw, slot)
}

pub(in crate::editor::podxt_panel::live_panel) fn scripted_store(
    slot: Location,
    original: EditBuffer,
    candidate: EditBuffer,
) -> TestStore {
    scripted_store_with_close(slot, original, candidate, true, Ok(()))
}

fn scripted_store_with_close(
    slot: Location,
    original: EditBuffer,
    candidate: EditBuffer,
    acknowledge: bool,
    close: Result<(), &'static str>,
) -> TestStore {
    Box::new(move |plan, control, pending, operation| {
        let held = Cell::new(false);
        let mut frame = vec![
            0xf0,
            0,
            1,
            0x0c,
            3,
            0x71,
            0x0a,
            (slot.index() >> 6) as u8,
            slot.index() as u8,
        ];
        frame.extend_from_slice(&candidate.raw[7..]);
        let ack = if acknowledge {
            vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7]
        } else {
            Vec::new()
        };
        let mut script = VecDeque::from([
            (
                PodxtRequest::Identity.bytes(),
                variax_workbench::identity_stage::bridge_reply(),
            ),
            (PodxtRequest::Stored(slot).bytes(), original.raw),
            (frame, vec![]),
            (vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7], ack),
        ]);
        if acknowledge {
            script.push_back((PodxtRequest::Stored(slot).bytes(), candidate.raw));
        }
        operation.observe_device(|| {
            store_transaction(
                plan,
                control,
                pending,
                || {
                    assert!(!held.replace(true));
                    Ok(FakeLock(&held))
                },
                |_, run| {
                    with_owned_store_link(
                        ScriptedLink {
                            held: &held,
                            control,
                            reply: None,
                            clock: Duration::ZERO,
                            script,
                        },
                        pending,
                        run,
                        operation,
                        |link| {
                            use line6_devices::session::{RouteClass, Stage, observe_boundary};
                            observe_boundary(RouteClass::LinuxPodxtRawMidi, Stage::Release, || {
                                drop(link);
                                close
                            })
                        },
                    )
                },
                Some(operation.clone()),
            )
        })
    })
}

#[test]
fn store_holds_the_rig_lock_and_cancellation_ends_before_the_first_write() {
    let root = tempfile::tempdir().unwrap();
    let (plan, raw, slot) = fixture(root.path());
    let held = Cell::new(false);
    let control = StoreControl::default();
    let mut store = vec![0xf0, 0, 1, 0x0c, 3, 0x71, 0x0a, 0x01, 0x40];
    store.extend_from_slice(&raw[7..]);
    let (sink, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().join("logs")), Severity::Trace);
    let operation = variax_workbench::session_log::Operation::with_log(&sink, Endpoint::Podxt);
    let result = store_transaction(
        plan.confirm("STORE PODXT 17A").unwrap(),
        &control,
        &AtomicBool::new(false),
        || {
            assert!(!held.replace(true));
            Ok(FakeLock(&held))
        },
        |_, run| {
            assert!(held.get());
            run(&mut ScriptedLink {
                held: &held,
                control: &control,
                reply: None,
                clock: Duration::ZERO,
                script: VecDeque::from([
                    (
                        PodxtRequest::Identity.bytes(),
                        variax_workbench::identity_stage::bridge_reply(),
                    ),
                    (PodxtRequest::Stored(slot).bytes(), raw.clone()),
                    (store, vec![]),
                    (
                        vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7],
                        vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7],
                    ),
                    (PodxtRequest::Stored(slot).bytes(), raw.clone()),
                ]),
            })
            .map(StoreCompletion::released)
        },
        Some(operation),
    )
    .unwrap();
    assert!(
        matches!(result.outcome, StoreResult::Verified { slot: actual, tone } if actual == slot && tone.raw == raw)
    );
    assert!(!held.get());
    drop(guard);
    let log = std::fs::read_to_string(sink.status().path.unwrap()).unwrap();
    assert!(!log.contains(root.path().to_str().unwrap()));
    let rows: Vec<serde_json::Value> = log
        .lines()
        .map(|row| serde_json::from_str(row).unwrap())
        .collect();
    let ack = rows
        .iter()
        .position(|row| {
            row["observation"]["stage"] == "WaitForReply"
                && row["observation"]["request"] == "PodxtStoreRestore"
                && row["observation"]["reply_kind"] == "PodxtStoreAck"
                && row["observation"]["outcome"] == "Reply"
        })
        .unwrap();
    assert_eq!(
        rows.iter()
            .filter(|row| row["observation"]["outcome"] == "Sent")
            .count(),
        5
    );
    assert!(
        rows[ack + 1..]
            .iter()
            .any(|row| row["operation"] == rows[ack]["operation"]
                && row["observation"]["request"] == "PodxtLibraryRead"
                && row["observation"]["outcome"] == "Reply")
    );
}

#[test]
fn pending_live_tone_clears_only_after_a_checked_store() {
    use crate::editor::FamilyTab;

    for (acknowledge, release, pending_after) in [
        (false, Ok(()), true),
        (true, Err("scripted release failure"), true),
        (true, Ok(()), false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (plan, raw, slot) = fixture(root.path());
        let tone = EditBuffer::parse(raw).unwrap();
        let mut before = tone.clone();
        before.raw[39 + usize::from(podxt::Control::Drive.cc())] ^= 1;
        let ctx = egui::Context::default();
        let (mut app, _) = connected_fixture(&ctx);
        let live = &mut app.podxt_mut().live;
        let device = live.device.clone().unwrap();
        let buffer = |tone| podxt::EditorBuffer {
            channel: slot,
            tone,
            packs: podxt::Packs(0),
        };
        live.editor
            .publish_test_edit(&device, buffer(before), buffer(tone.clone()));
        assert_eq!(
            app.podxt().pending_changes(),
            ["1 unsaved PODxt channel drafts (working-buffer edits)"]
        );

        let live = &mut app.podxt_mut().live;
        let requests = live.device_requests;
        let store = &mut live.store;
        store.prepared = Some((StoreStage::Sync, plan));
        store.typed = "STORE PODXT 17A".into();
        store.scripts.push_back(scripted_store_with_close(
            slot,
            tone.clone(),
            tone,
            acknowledge,
            release,
        ));
        store.start(
            &device,
            &live.editor.reply_pending,
            &ctx,
            CommandLog {
                operation: TraceOperation::begin(Endpoint::Podxt),
                action: PodxtAction::StoreSyncSlot,
                input: None,
            },
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while live.store.busy() {
            live.poll(&ctx);
            assert!(Instant::now() < deadline, "scripted Store worker timed out");
            std::thread::yield_now();
        }
        let requests_after_store = live.device_requests;
        assert_eq!(requests, requests_after_store);
        assert_eq!(!app.podxt().pending_changes().is_empty(), pending_after);
    }
}

#[test]
fn verified_store_survives_failed_owned_close_in_status_and_log() {
    assert_failed_owned_close(
        true,
        "Slot 17A acknowledged and verified byte for byte.",
        "verified",
        5,
    );
}

#[test]
fn unanswered_store_with_failed_owned_close_reports_unknown_without_retry() {
    assert_failed_owned_close(
        false,
        "Slot state unknown. No PODxt store reply (03 50/03 51) within 7 seconds.",
        "slot_state_unknown",
        4,
    );
}

fn assert_failed_owned_close(
    acknowledge: bool,
    expected_status: &str,
    expected_outcome: &str,
    frame_count: usize,
) {
    let root = tempfile::tempdir().unwrap();
    let (plan, raw, slot) = fixture(root.path());
    let tone = EditBuffer::parse(raw).unwrap();
    let (sink, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().join("logs")), Severity::Trace);
    let operation = TraceOperation::with_log(&sink, Endpoint::Podxt);
    let ctx = egui::Context::default();
    let (mut app, _) = connected_fixture(&ctx);
    let live = &mut app.podxt_mut().live;
    let device = live.device.clone().unwrap();
    let pending = Arc::clone(&live.editor.reply_pending);
    let store = &mut live.store;
    store.prepared = Some((StoreStage::Sync, plan));
    store.typed = "STORE PODXT 17A".into();
    store.scripts.push_back(scripted_store_with_close(
        slot,
        tone.clone(),
        tone,
        acknowledge,
        Err("scripted close failure"),
    ));
    store.start(
        &device,
        &pending,
        &ctx,
        CommandLog {
            operation,
            action: PodxtAction::StoreSyncSlot,
            input: None,
        },
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let (completed_device, result) = loop {
        if let Some(completion) = store.poll(&ctx) {
            break completion;
        }
        assert!(Instant::now() < deadline, "scripted Store worker timed out");
        std::thread::yield_now();
    };
    assert_eq!(completed_device, device);
    assert!(result.is_err(), "unclean release stops the Store workflow");
    assert_eq!(
        store.status.as_deref(),
        Some(format!(
            "{expected_status} Device release failed: scripted close failure. Reconnect the PODxt Live before using device actions."
        ).as_str())
    );
    assert!(pending.load(Ordering::Acquire));
    assert_store_blocked(&pending);

    drop(guard);
    let log = std::fs::read_to_string(sink.status().path.unwrap()).unwrap();
    assert!(!log.contains("scripted close failure"));
    let rows: Vec<serde_json::Value> = log
        .lines()
        .map(|row| serde_json::from_str(row).unwrap())
        .collect();
    let facts: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row["category"] == "podxt_store")
        .collect();
    assert_eq!(facts.len(), 1);
    let (store_index, fact) = facts[0];
    assert!(fact["operation"].is_number());
    assert_eq!(fact["outcome"], expected_outcome);
    assert_eq!(fact["bank"], "tones");
    assert_eq!(fact["slot_index"], slot.index());
    let checked_releases: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row["category"] == "checked_release")
        .collect();
    assert_eq!(checked_releases.len(), 1);
    let (release_index, release) = checked_releases[0];
    assert!(store_index < release_index);
    assert_eq!(release["operation"], fact["operation"]);
    assert_eq!(release["success"], false);
    let requests: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["operation"] == fact["operation"] && row["observation"]["outcome"] == "Sent"
        })
        .filter_map(|row| row["observation"]["request_kind"].as_str())
        .collect();
    assert_eq!(requests.len(), frame_count);
    assert_eq!(&requests[2..4], ["PodxtStoreTone", "PodxtStoreCommit"]);
    assert!(rows.iter().any(|row| row["operation"] == fact["operation"]
        && row["podxt_action"] == "store_sync_slot"
        && row["disposition"] == "accepted"));
}

#[test]
fn offline_build_denies_native_store_and_store_policy_denies_other_writes() {
    const {
        assert!(!hardware_gates::STORE_OWNER_APPROVED);
    }
    const {
        assert!(
            !SETUP_STORE_OWNER_APPROVED && !hardware_gates::PODXT_REPLACEMENT_STORE_OWNER_APPROVED
        );
    }
    for stage in [StoreStage::Tone, StoreStage::Setup, StoreStage::Sync] {
        assert!(!admitted(stage));
    }
    for denied in [
        Operation::PodxtEditBufferWrite,
        Operation::PodxtAdditionalEditBufferWrite,
        Operation::PodxtChannelSwitch,
        Operation::PodxtLinkedVariaxModelEdit,
        Operation::VariaxStoreRestore,
    ] {
        assert!(!hardware_gates::PodxtStorePolicy.allows(denied));
    }
}

pub(in crate::editor::podxt_panel::live_panel) fn assert_store_blocked(pending: &AtomicBool) {
    let root = tempfile::tempdir().unwrap();
    let (plan, _, _) = fixture(root.path());
    let result = store_transaction(
        plan.confirm("STORE PODXT 17A").unwrap(),
        &StoreControl::default(),
        pending,
        || panic!("quarantined store must not acquire the rig lock"),
        |_: &(), _| panic!("quarantined store must not open MIDI"),
        None,
    );
    assert_eq!(result.unwrap_err(), PENDING_REPLY);
}
