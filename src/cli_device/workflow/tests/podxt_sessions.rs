use super::podxt_edits::{channel, dump, fake, identity, snapshot};
use super::*;
use crate::cli_device::podxt_session::Session as EditSession;
use podxt::PodxtRequest;

fn attempt(
    editor: &mut EditSession,
    words: &[&str],
    unit: Option<&str>,
    trace: &Trace,
    inventory: impl FnOnce() -> Vec<Bridge>,
    fake: &Fake,
) -> Result<String, (Disposition, String)> {
    editor.command(words, trace, |editor, send, trace| {
        podxt_session::send(editor, send, unit, trace, || Ok(inventory()), fake)
    })
}

fn local(editor: &mut EditSession, words: &[&str]) -> Result<String, (Disposition, String)> {
    editor.command(words, &Trace::begin(Endpoint::Podxt), |_, _, _| {
        panic!("Local decision opened the device");
    })
}

fn stage(editor: &mut EditSession) {
    local(editor, &["stage", "drive", "50"]).unwrap();
    local(editor, &["stage", "drive", "64", "bass", "55"]).unwrap();
    assert_eq!(editor.targets.len(), 2);
}

fn tone(drive: u8, bass: u8) -> Exchange {
    let (request, mut reply) = dump(drive, 0);
    reply.as_mut().unwrap()[39 + 14] = bass;
    (request, reply)
}

fn read_playing(drive: u8, bass: u8) -> Vec<Exchange> {
    let mut steps = snapshot(0);
    steps[2] = tone(drive, bass);
    steps
}

pub(super) fn apply_script(drive: u8, bass: u8) -> Vec<Exchange> {
    let mut steps = read_playing(40, 0);
    let packs = steps[3].clone();
    steps.extend([identity(), channel(), tone(40, 0), packs, channel()]);
    let payload = tone(64, 55).1.unwrap();
    steps.push((payload[..7].to_vec(), None));
    steps.extend(
        payload[7..167]
            .chunks(32)
            .map(|bytes| (bytes.to_vec(), None)),
    );
    steps.extend([(vec![0xf7], None), tone(drive, bass), channel()]);
    steps
}

fn restore_script(drive: u8, bass: u8) -> Vec<Exchange> {
    let mut steps = vec![identity(), channel(), tone(drive, bass), channel()];
    if drive != 40 {
        steps.push((vec![0xb0, 13, 40], None));
    }
    if bass != 0 {
        steps.push((vec![0xb0, 14, 0], None));
    }
    steps.extend([tone(40, 0), channel()]);
    steps
}

const APPLY: &[&str] = &["apply", "--yes", "--confirm"];
const UNDO: &[&str] = &["undo", "--yes", "--confirm"];

#[test]
fn multi_control_apply_verifies_the_transfer_and_undo_restores_the_snapshot() {
    use crate::session_log::{SessionLog, Severity};

    let folder = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Podxt);
    let mut editor = EditSession::default();
    stage(&mut editor);
    let apply = fake(apply_script(64, 55));
    let result = attempt(&mut editor, APPLY, None, &trace, fixture, &apply).unwrap();
    assert!(result.contains("verified by read-back"));
    assert!(
        local(&mut editor, &["pending"])
            .unwrap()
            .contains("1 unsaved PODxt channel drafts")
    );
    assert!(editor.targets.is_empty());
    assert_eq!(apply.closed.get(), 1);

    let mut script = read_playing(64, 55);
    script.extend(restore_script(64, 55));
    let undo = fake(script);
    let result = attempt(&mut editor, UNDO, None, &trace, fixture, &undo).unwrap();
    assert!(result.contains("snapshot verified byte for byte"));
    assert_eq!(editor.drafts.counts(), (0, 0));
    assert_eq!(undo.closed.get(), 1);

    drop(guard);
    let log = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!log.contains("Private Tone"));
    assert!(!log.contains("8-2.1"));
    let rows: Vec<serde_json::Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let releases: Vec<_> = rows
        .iter()
        .filter(|row| row["category"] == "checked_release")
        .collect();
    assert_eq!(releases.len(), 2);
    for release in releases {
        assert_eq!(release["success"], true);
        assert!(
            rows.iter()
                .any(|row| row["disposition"] == "applied"
                    && row["operation"] == release["operation"])
        );
    }
}

#[test]
fn partially_applied_transfer_restores_the_pre_apply_tone_and_keeps_staged_controls() {
    let mut script = apply_script(64, 0);
    script.extend(restore_script(64, 0));
    let fake = fake(script);
    let mut editor = EditSession::default();
    stage(&mut editor);
    let result = attempt(
        &mut editor,
        APPLY,
        None,
        &Trace::begin(Endpoint::Podxt),
        fixture,
        &fake,
    );
    let (disposition, error) = result.unwrap_err();
    assert_eq!(disposition, Disposition::Failed);
    assert!(
        error.contains("bass") && error.contains("Restored and verified"),
        "{error}"
    );
    assert_eq!(editor.targets.len(), 2);
    assert_eq!(editor.drafts.counts(), (0, 0));
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn cancellation_and_missing_consent_stop_before_open_or_during_snapshot() {
    let mut editor = EditSession::default();
    stage(&mut editor);
    let fake = Fake::default();
    for words in [
        &["apply", "--yes"][..],
        &["undo", "--confirm"],
        &["apply", "--cancel"],
        &["undo", "--cancel"],
    ] {
        assert!(
            attempt(
                &mut editor,
                words,
                None,
                &Trace::begin(Endpoint::Podxt),
                || panic!("Unexpected discovery"),
                &fake
            )
            .is_err()
        );
    }
    assert!(fake.opened.borrow().is_empty());
    let mut script = read_playing(40, 0);
    script.truncate(3);
    let cancelled = Fake {
        cancel_on: Some(PodxtRequest::EditBuffer.bytes()),
        pod_script: RefCell::new(Some(script)),
        ..Fake::default()
    };
    let result = attempt(
        &mut editor,
        APPLY,
        None,
        &Trace::begin(Endpoint::Podxt),
        fixture,
        &cancelled,
    );
    assert_eq!(result.unwrap_err().0, Disposition::Cancelled);
    assert_eq!(editor.targets.len(), 2);
    assert_eq!(cancelled.closed.get(), 1);
}

#[test]
fn unit_selection_refuses_ambiguity_and_binds_the_snapshot_to_the_opened_attachment() {
    let inventory = || {
        let mut bridges = fixture();
        bridges.push(Bridge {
            standalone_variax: false,
            id: "8-3".into(),
            location: Some(Location {
                standalone_variax: false,
                path: "8-3".into(),
                address: 8,
            }),
            detail: None,
        });
        bridges
    };
    let mut editor = EditSession::default();
    stage(&mut editor);
    let trace = Trace::begin(Endpoint::Podxt);
    let fake = fake(apply_script(64, 55));
    let (_, error) = attempt(&mut editor, APPLY, None, &trace, inventory, &fake).unwrap_err();
    assert!(error.contains("--unit"));
    assert!(fake.opened.borrow().is_empty());
    attempt(
        &mut editor,
        APPLY,
        Some("podxt:8-3"),
        &trace,
        inventory,
        &fake,
    )
    .unwrap();
    let (_, error) = attempt(
        &mut editor,
        UNDO,
        Some("podxt:8-2.1"),
        &trace,
        inventory,
        &fake,
    )
    .unwrap_err();
    assert!(error.contains("attachment changed"));
    assert_eq!(
        &*fake.opened.borrow(),
        &[("8-3".into(), ProductProfile::PodxtLive)]
    );
}

#[test]
fn discard_confirmation_preserves_then_drops_only_the_named_local_draft() {
    use crate::pod_preset::pod_bundle_from_tones;
    use crate::podxt_live_drafts::decode;
    use podxt::{BankKind, TonePayload};

    let mut editor = EditSession::default();
    stage(&mut editor);
    let trace = Trace::begin(Endpoint::Podxt);
    let fake = fake(apply_script(64, 55));
    attempt(&mut editor, APPLY, None, &trace, fixture, &fake).unwrap();
    stage(&mut editor);

    let folder = tempfile::tempdir().unwrap();
    let backup = super::store::backup(folder.path());
    let banks = BankKind::ALL.map(|bank| {
        let entries = podxt::Location::all(&[bank])
            .map(|slot| {
                let raw = podxt::EditBuffer::parse(super::store::tone()).unwrap();
                decode(&TonePayload::from_dump(&raw).unwrap(), slot).unwrap()
            })
            .collect();
        (bank.name(), entries)
    });
    let mut bundle = pod_bundle_from_tones(true, &banks).unwrap();
    bundle
        .edit_tone(0, 0, |tone| tone.rename("Fixture"))
        .unwrap();
    bundle
        .edit_tone(1, 0, |tone| tone.rename("Changed amp"))
        .unwrap();
    let path = folder.path().join("locker.l6b");
    std::fs::write(&path, bundle.as_bytes()).unwrap();
    local(
        &mut editor,
        &[
            "locker-stage",
            path.to_str().unwrap(),
            backup.to_str().unwrap(),
        ],
    )
    .unwrap();

    assert!(local(&mut editor, &["discard", "locker-slot", "AMP 1"]).is_err());
    local(
        &mut editor,
        &["discard", "locker-slot", "AMP 1", "--confirm"],
    )
    .unwrap();
    assert!(
        local(
            &mut editor,
            &["discard", "locker-slot", "AMP 1", "--confirm"]
        )
        .is_err()
    );

    for (scope, evidence) in [
        ("drafts", "unsaved PODxt channel drafts"),
        ("locker", "Staged Tone Locker"),
        ("staged", "Staged PODxt working-buffer controls"),
    ] {
        assert!(local(&mut editor, &["quit"]).is_err());
        assert!(local(&mut editor, &["discard", scope]).is_err());
        assert!(local(&mut editor, &["discard", scope, "--cancel"]).is_err());
        assert!(local(&mut editor, &["pending"]).unwrap().contains(evidence));
        local(&mut editor, &["discard", scope, "--confirm"]).unwrap();
        assert!(!local(&mut editor, &["pending"]).unwrap().contains(evidence));
    }
    assert_eq!(
        local(&mut editor, &["pending"]).unwrap(),
        "No pending PODxt changes."
    );
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn cancellation_during_transfer_terminates_the_frame_and_skips_restore() {
    let mut editor = EditSession::default();
    stage(&mut editor);
    let mut script = apply_script(64, 55);
    let header = vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a];
    let dispatch = script
        .iter()
        .position(|(message, _)| message == &header)
        .unwrap();
    script.truncate(dispatch + 1);
    script.push((vec![0xf7], None));
    let fake = Fake {
        cancel_on: Some(header),
        ..fake(script)
    };
    let result = attempt(
        &mut editor,
        APPLY,
        None,
        &Trace::begin(Endpoint::Podxt),
        fixture,
        &fake,
    );
    assert_eq!(result.unwrap_err().0, Disposition::Cancelled);
    assert_eq!(editor.targets.len(), 2);
    assert_eq!(editor.drafts.counts(), (0, 0));
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn live_read_tap_and_recovery_use_checked_release_and_end_rotates_drafts() {
    let trace = Trace::begin(Endpoint::Podxt);
    let mut editor = EditSession::default();
    let unused = || panic!("operation must stop before discovery");
    local(&mut editor, &["tap-tempo", "500"]).unwrap();
    assert_eq!(
        editor.targets,
        [podxt::LiveTarget::Additional(podxt::Setting::Tempo, 1200)]
    );
    assert!(
        attempt(
            &mut editor,
            &["enter-live", "--yes"],
            None,
            &trace,
            unused,
            &Fake::default()
        )
        .unwrap_err()
        .1
        .contains("staged edits")
    );
    local(&mut editor, &["discard", "staged", "--confirm"]).unwrap();
    let mut start = read_playing(40, 0);
    let frame = start[2].1.as_mut().unwrap();
    frame[39 + 89] = 7;
    frame[39 + 90] = 104;
    let live = fake(start.clone());
    attempt(
        &mut editor,
        &["enter-live", "--yes"],
        None,
        &trace,
        fixture,
        &live,
    )
    .unwrap();
    assert_eq!(live.closed.get(), 1);
    let tap = &["tap-tempo", "500", "--yes", "--confirm"];
    assert!(
        attempt(
            &mut editor,
            &tap[..3],
            None,
            &trace,
            unused,
            &Fake::default()
        )
        .unwrap_err()
        .1
        .contains("--confirm")
    );
    let before = start[2].clone();
    let mut steps = start;
    let (_, mut played) = tone(40, 0);
    let frame = played.as_mut().unwrap();
    frame[39 + 89] = 9;
    frame[39 + 90] = 48;
    steps.extend([
        identity(),
        channel(),
        before,
        channel(),
        (vec![0xb0, 89, 9], None),
        (vec![0xb0, 90, 48], None),
        (PodxtRequest::EditBuffer.bytes(), played),
        channel(),
    ]);
    let tapped = fake(steps);
    let result = attempt(&mut editor, tap, None, &trace, fixture, &tapped).unwrap();
    assert!(result.contains("read-back 1200"));
    assert_eq!(tapped.closed.get(), 1);
    assert_eq!(editor.drafts.counts(), (1, 0));

    local(&mut editor, &["enter-edit"]).unwrap();
    let mut failed = fake(read_playing(42, 0));
    failed.release_fails = Some(ProductProfile::PodxtLive);
    assert!(
        attempt(
            &mut editor,
            &["recover", "--yes"],
            None,
            &trace,
            fixture,
            &failed
        )
        .is_err()
    );
    let changed = fake(read_playing(42, 0));
    assert!(
        attempt(&mut editor, UNDO, None, &trace, fixture, &changed)
            .unwrap_err()
            .1
            .contains("outside this session")
    );
    let recover = fake(read_playing(42, 0));
    attempt(
        &mut editor,
        &["recover", "--yes"],
        None,
        &trace,
        fixture,
        &recover,
    )
    .unwrap();
    assert_eq!(recover.closed.get(), 1);
    local(&mut editor, &["end-edit-session", "--confirm"]).unwrap();
    assert_eq!(editor.drafts.counts(), (0, 1));
    assert!(editor.playing.is_none());
    assert!(attempt(&mut editor, UNDO, None, &trace, unused, &Fake::default()).is_err());
}

#[test]
fn linked_variax_panel_is_local_and_sends_require_live_mode() {
    let mut editor = EditSession::default();
    for (panel, label) in [
        ("none", "(no Variax)"),
        ("electric", "Variax 300/500/700"),
        ("acoustic", "Variax Acoustic"),
        ("bass", "Variax Bass"),
    ] {
        assert!(
            local(&mut editor, &["linked-variax", "panel", panel])
                .unwrap()
                .contains(label)
        );
    }
    assert!(local(&mut editor, &["linked-variax", "panel", "3"]).is_err());
    for (control, value) in [("model", "15"), ("tone", "92")] {
        let result = local(
            &mut editor,
            &["linked-variax", control, value, "--yes", "--confirm"],
        );
        let (disposition, reason) = result.unwrap_err();
        assert_eq!(disposition, Disposition::Blocked);
        assert!(reason.contains("Enter Live"));
    }
}

#[test]
fn linked_edit_rejects_a_replacement_attachment_before_opening_it() {
    use crate::cli_device::podxt_session::{DirectInput, Send};
    use podxt::linked_variax::ElectricControl;

    let mut editor = EditSession::default();
    let trace = Trace::begin(Endpoint::Podxt);
    let playing = fake(read_playing(40, 55));
    attempt(
        &mut editor,
        &["enter-live", "--yes"],
        None,
        &trace,
        fixture,
        &playing,
    )
    .unwrap();
    let replacement = fake(vec![]);
    let result = podxt_session::send(
        &mut editor,
        Send::Direct(DirectInput::LinkedVariax(ElectricControl::Model, 15)),
        None,
        &trace,
        || {
            let mut bridges = fixture();
            bridges[0].location.as_mut().unwrap().address += 1;
            Ok(bridges)
        },
        &replacement,
    );
    assert_eq!(result.as_ref().unwrap_err().0, Disposition::Blocked);
    assert!(result.unwrap_err().1.contains("attachment changed"));
    assert!(replacement.opened.borrow().is_empty());
}

#[test]
fn whole_tone_subcommands_refuse_before_backup_or_discovery_when_switches_are_closed() {
    use crate::podxt_live_actions::whole_tone_admission;
    let mut editor = EditSession::default();
    for (verb, replay) in [("resend-whole-tone", false), ("replay-draft", true)] {
        assert_eq!(
            local(&mut editor, &[verb, "absent", "--yes", "--confirm"]).unwrap_err(),
            (
                Disposition::Blocked,
                whole_tone_admission(replay).unwrap_err().into()
            )
        );
        assert_eq!(
            local(&mut editor, &[verb, "--cancel"]).unwrap_err().0,
            Disposition::Cancelled
        );
    }
}

#[test]
fn whole_tone_transport_verifies_saved_snapshot_and_reads_back_resend_or_replay() {
    use crate::cli_device::podxt_session::Send;
    use crate::podxt_live_drafts::SessionDraft;

    let folder = tempfile::tempdir().unwrap();
    let backup = super::store::backup(folder.path());
    let trace = Trace::begin(Endpoint::Podxt);
    let mut editor = EditSession::default();
    let start = fake(read_playing(40, 0));
    attempt(
        &mut editor,
        &["enter-live", "--yes"],
        None,
        &trace,
        fixture,
        &start,
    )
    .unwrap();
    let slot = crate::families::podxt::parse_channel("5B").unwrap();
    let draft = podxt::EditBuffer::parse(tone(64, 0).1.unwrap()).unwrap();
    editor.drafts.attached.insert(
        slot.address(),
        SessionDraft {
            payload: podxt::TonePayload::from_dump(&draft).unwrap(),
            imported: false,
        },
    );

    // The CLI's command admission is tested separately above. Exercise the
    // transport with injected evidence for both sources.
    for (replay, value) in [(false, 40), (true, 64)] {
        let mut script = read_playing(40, 0);
        let packs = script[3].clone();
        let candidate = tone(value, 0).1.unwrap();
        script.extend([
            identity(),
            channel(),
            tone(40, 0),
            packs,
            (
                PodxtRequest::Stored(slot).bytes(),
                Some(super::store::tone()),
            ),
            channel(),
            (candidate, None),
            tone(value, 0),
            channel(),
        ]);
        let fake = fake(script);
        let result = podxt_session::send(
            &mut editor,
            Send::WholeTone {
                backup: backup.to_str().unwrap(),
                replay,
            },
            None,
            &trace,
            || Ok(fixture()),
            &fake,
        )
        .unwrap();
        assert!(result.contains("read back"));
        assert_eq!(fake.closed.get(), 1);
    }
}

#[test]
fn direct_gestures_require_live_mode_and_send_only_the_original_control_message() {
    let mut editor = EditSession::default();
    assert!(!editor.keep_amp_settings);
    local(&mut editor, &["load-amp-defaults", "off"]).unwrap();
    assert!(editor.keep_amp_settings);

    for words in [
        &["direct", "set", "DRIVE", "60"][..],
        &["direct", "choice", "MIC_MODEL", "3"],
        &["direct", "tap", "2399"],
        &["direct", "eq-band", "2", "600", "3"],
        &["direct", "reset-eq"],
    ] {
        let mut command = words.to_vec();
        command.extend(["--yes", "--confirm"]);
        let (disposition, detail) = local(&mut editor, &command).unwrap_err();
        assert_eq!(disposition, Disposition::Blocked);
        assert!(detail.contains("Enter Live"), "{detail}");
    }

    let trace = Trace::begin(Endpoint::Podxt);
    let enter = fake(read_playing(40, 0));
    attempt(
        &mut editor,
        &["enter-live", "--yes"],
        None,
        &trace,
        fixture,
        &enter,
    )
    .unwrap();

    let edit = fake(vec![identity(), (vec![0xb0, 13, 64], None)]);
    let command = ["direct", "set", "DRIVE", "50", "--yes", "--confirm"];
    let result = attempt(&mut editor, &command, None, &trace, fixture, &edit).unwrap();
    assert!(result.contains("direct edit sent"));
    assert_eq!(editor.drafts.counts(), (1, 0));
    assert_eq!(edit.closed.get(), 1);
}

#[test]
fn stage_history_restores_only_the_changed_controllers() {
    let trace = Trace::begin(Endpoint::Podxt);
    let mut editor = EditSession::default();
    attempt(
        &mut editor,
        &["enter-live", "--yes"],
        None,
        &trace,
        fixture,
        &fake(read_playing(40, 0)),
    )
    .unwrap();
    assert_eq!(
        attempt(
            &mut editor,
            &["history", "undo", "--yes", "--confirm"],
            None,
            &trace,
            || panic!("Empty history entered discovery"),
            &Fake::default()
        )
        .unwrap_err()
        .0,
        Disposition::NoOp,
    );
    for (key, percent, cc, bits) in [("DRIVE", "50", 13, 64), ("BASS", "25", 14, 32)] {
        let wire = fake(vec![identity(), (vec![0xb0, cc, bits], None)]);
        attempt(
            &mut editor,
            &["direct", "set", key, percent, "--yes", "--confirm"],
            None,
            &trace,
            fixture,
            &wire,
        )
        .unwrap();
        assert_eq!(wire.closed.get(), 1);
    }

    for (action, messages, drive, bass, drafts) in [
        ("undo", vec![(14, 0)], 64, 0, 1),
        ("undo", vec![(13, 40)], 40, 0, 0),
        ("redo", vec![(13, 64)], 64, 0, 1),
        ("redo", vec![(14, 32)], 64, 32, 1),
        ("revert-to-original", vec![(13, 40), (14, 0)], 40, 0, 0),
    ] {
        let wire = fake(
            std::iter::once(identity())
                .chain(
                    messages
                        .into_iter()
                        .map(|(cc, value)| (vec![0xb0, cc, value], None)),
                )
                .collect(),
        );
        attempt(
            &mut editor,
            &["history", action, "--yes", "--confirm"],
            None,
            &trace,
            fixture,
            &wire,
        )
        .unwrap();
        let current = editor
            .current_patch()
            .unwrap()
            .unwrap()
            .to_podxt_payload()
            .unwrap();
        assert_eq!((current[32 + 13], current[32 + 14]), (drive, bass));
        assert_eq!(editor.drafts.counts(), (drafts, 0));
        assert_eq!(wire.closed.get(), 1);
    }
}

#[test]
fn stage_history_restores_a_model_then_its_changed_companions() {
    let trace = Trace::begin(Endpoint::Podxt);
    let mut editor = EditSession::default();
    attempt(
        &mut editor,
        &["enter-live", "--yes"],
        None,
        &trace,
        fixture,
        &fake(read_playing(40, 0)),
    )
    .unwrap();
    let amp = editor
        .current_patch()
        .unwrap()
        .unwrap()
        .editor_control("AMP_MODEL", 0)
        .unwrap();
    let model = amp
        .choices
        .iter()
        .find(|(id, _)| {
            amp.direct_change(*id)
                .is_some_and(|change| change.value == 22)
        })
        .unwrap()
        .0
        .to_string();

    let mut merged = tone(68, 0);
    merged.1.as_mut().unwrap()[39 + 12] = 22;
    let wire = fake(vec![identity(), (vec![0xb0, 11, 22], None), merged]);
    attempt(
        &mut editor,
        &[
            "direct",
            "choice",
            "AMP_MODEL",
            &model,
            "--yes",
            "--confirm",
        ],
        None,
        &trace,
        fixture,
        &wire,
    )
    .unwrap();
    let wire = fake(vec![
        identity(),
        (vec![0xb0, 12, 0], None),
        tone(90, 0),
        (vec![0xb0, 13, 40], None),
    ]);
    attempt(
        &mut editor,
        &["history", "undo", "--yes", "--confirm"],
        None,
        &trace,
        fixture,
        &wire,
    )
    .unwrap();
    let current = editor
        .current_patch()
        .unwrap()
        .unwrap()
        .to_podxt_payload()
        .unwrap();
    assert_eq!((current[32 + 12], current[32 + 13]), (0, 40));
    assert_eq!(editor.drafts.counts(), (0, 0));
    assert_eq!(wire.closed.get(), 1);
}

#[test]
fn merge_is_reached_through_original_events_and_has_no_manual_command() {
    let mut editor = EditSession::default();
    let (disposition, _) = local(&mut editor, &["merge-edit-buffer", "--yes"]).unwrap_err();
    assert_eq!(disposition, Disposition::Blocked);
}

#[test]
fn parity_send_commands_require_confirmation_and_copy_stays_local() {
    let mut editor = EditSession::default();
    editor.manual = Some(crate::pod_preset::PodTone::new_podxt_tone("Manual").unwrap());
    let trace = Trace::begin(Endpoint::Podxt);
    local(&mut editor, &["copy-to-swap"]).unwrap();
    let unavailable = Fake::default();
    for action in [
        "send-edit-buffer",
        "get-edit-buffer",
        "paste-from-swap",
        "exchange-swap",
    ] {
        let result = attempt(
            &mut editor,
            &[action, "--yes"],
            None,
            &trace,
            || panic!("Unconfirmed editor send entered discovery"),
            &unavailable,
        );
        let (disposition, message) = result.unwrap_err();
        assert_eq!(disposition, Disposition::Blocked);
        assert!(message.contains("--confirm"));
    }
    assert!(unavailable.opened.borrow().is_empty());
    assert_eq!(editor.current_patch().unwrap().unwrap().name(), "Manual");
}
