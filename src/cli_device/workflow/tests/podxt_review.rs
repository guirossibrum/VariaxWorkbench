use super::{
    recall::{channel, playing, step, tone},
    *,
};
use podxt::PodxtRequest;

const REVIEW: &[&str] = &["podxt", "--yes", "--confirm"];
const LOCKER: &[&str] = &["podxt", "1B", "--yes", "--confirm"];

fn fake(script: Vec<Exchange>) -> Fake {
    Fake {
        pod_script: RefCell::new(Some(script)),
        ..Fake::default()
    }
}

fn identity() -> Exchange {
    step(
        PodxtRequest::Identity,
        crate::identity_stage::bridge_reply(),
    )
}

fn packs() -> Exchange {
    step(
        PodxtRequest::InstalledPacks,
        vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 4, 0xf7],
    )
}

pub(super) fn snapshot(raw: Vec<u8>) -> Vec<Exchange> {
    let channel = channel("17B");
    vec![
        identity(),
        playing(channel),
        step(PodxtRequest::EditBuffer, raw),
        packs(),
        playing(channel),
    ]
}

fn two_units() -> Vec<Bridge> {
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
}

#[test]
fn current_store_review_shows_the_playing_tone_without_a_store() {
    let fake = fake(snapshot(tone(b"Playing", 10)));
    let report = invoke(W::DeviceReviewCurrentStore, REVIEW, &fake, fixture);
    assert!(report.error.is_none(), "{report:?}");
    let row = &report.units[0];
    assert_eq!(row.state, State::Verified);
    let detail = row.detail.as_deref().unwrap();
    assert!(detail.contains("17B") && detail.contains("Playing"));
    assert!(row.stored_slot.is_none());
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn store_and_reviews_require_both_confirmations() {
    let fake = Fake::default();
    for (command, positionals) in [
        (W::DeviceReviewCurrentStore, &["podxt"][..]),
        (W::DeviceReviewLockerChannel, &["podxt", "1B"]),
        (W::DeviceVerifyWholeToneBackup, &["podxt", "missing"]),
        (W::DeviceVerifyCurrentStoreBackup, &["podxt", "missing"]),
        (W::DeviceStoreCurrent, &["podxt", "17B", "missing"]),
    ] {
        for flags in [&["--yes"][..], &["--confirm"]] {
            let args = [positionals, flags].concat();
            let report = invoke(command, &args, &fake, || panic!("discovery before consent"));
            assert_eq!(report.error.as_deref(), Some(PODXT_REVIEW_CONSENT));
        }
    }
    assert!(fake.opened.borrow().is_empty());
}

#[test]
fn backup_verification_checks_the_complete_manifest_for_each_workflow() {
    let temp = tempfile::tempdir().unwrap();
    let valid = store::backup(temp.path());
    let corrupt_root = temp.path().join("corrupt");
    std::fs::create_dir(&corrupt_root).unwrap();
    let corrupt = store::backup(&corrupt_root);
    let unrelated = podxt::backup::podxt_entry_name(channel("1A"));
    let unrelated = corrupt.join(unrelated);
    std::fs::remove_file(&unrelated).unwrap();
    std::fs::write(&unrelated, b"corrupt tone").unwrap();
    for (command, label) in [
        (W::DeviceVerifyCurrentStoreBackup, "Current-store backup"),
        (W::DeviceVerifyWholeToneBackup, "Whole-tone backup"),
    ] {
        for (path, wanted) in [(&valid, State::Verified), (&corrupt, State::Refused)] {
            let fake = fake(snapshot(tone(b"Playing", 10)));
            let report = invoke(
                command,
                &["podxt", path.to_str().unwrap(), "--yes", "--confirm"],
                &fake,
                fixture,
            );
            let row = &report.units[0];
            assert_eq!(row.state, wanted, "{report:?}");
            assert_eq!(fake.closed.get(), 1);
            assert!(row.stored_slot.is_none());
            if wanted == State::Verified {
                let detail = row.detail.as_deref().unwrap();
                assert!(report.error.is_none());
                assert!(
                    detail.contains(label)
                        && detail.contains("17B")
                        && detail.contains("Private tone")
                );
                assert_eq!(
                    detail.contains("Playing"),
                    command == W::DeviceVerifyCurrentStoreBackup
                );
            } else {
                assert!(report.error.is_some());
                assert!(row.detail.as_deref().unwrap().contains("does not match"));
            }
        }
    }
}

#[test]
fn locker_review_reads_the_requested_unit_and_uses_the_gui_link_warning() {
    let mut active = tone(b"Playing", 10);
    active[39 + 120] = 127;
    let mut script = snapshot(active);
    script.push(step(
        PodxtRequest::Stored(channel("1B")),
        tone(b"Stored", 20),
    ));
    let fake = fake(script);
    let ambiguous = invoke(W::DeviceReviewLockerChannel, LOCKER, &fake, two_units);
    assert!(ambiguous.error.unwrap().contains("--unit ID"));
    let wrong_family = invoke(
        W::DeviceReviewLockerChannel,
        &[LOCKER, &["--unit", "variax:8-3"]].concat(),
        &fake,
        two_units,
    );
    assert!(wrong_family.error.is_some());
    assert!(fake.opened.borrow().is_empty());

    let report = invoke(
        W::DeviceReviewLockerChannel,
        &[LOCKER, &["--unit", "podxt:8-3"]].concat(),
        &fake,
        two_units,
    );
    assert!(report.error.is_none(), "{report:?}");
    let row = &report.units[0];
    assert_eq!(row.id, "podxt:8-3");
    assert!(row.recall.is_none());
    let detail = row.detail.as_deref().unwrap();
    assert!(detail.contains("Select 1B") && detail.contains("can recall F-T-Model - 1"));
    assert!(detail.contains("Switch channel is not approved"));
    assert_eq!(
        *fake.opened.borrow(),
        [("8-3".into(), ProductProfile::PodxtLive)]
    );
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn close_dismiss_and_cancel_skip_discovery_and_interrupted_read_releases() {
    let unused = Fake::default();
    for command in [
        W::DeviceReviewCurrentStore,
        W::DeviceStoreCurrent,
        W::DeviceReviewLockerChannel,
        W::DeviceRecall,
    ] {
        let result = invoke(command, &["--cancel"], &unused, || {
            panic!("discovery on cancel")
        });
        assert!(result.error.is_none() && result.units.is_empty());
    }
    let fake = Fake {
        cancel_on: Some(PodxtRequest::EditBuffer.bytes()),
        ..fake(snapshot(tone(b"Playing", 10)).into_iter().take(3).collect())
    };
    let report = invoke(W::DeviceReviewCurrentStore, REVIEW, &fake, fixture);
    assert_eq!(report.units[0].state, State::Cancelled);
    assert_eq!(fake.closed.get(), 1);
}

fn admitted_store(fake: &Fake, slot: &str) -> Report {
    invoke(
        W::DeviceStoreCurrent,
        &["podxt", slot, "--yes", "--confirm"],
        fake,
        fixture,
    )
}

pub(super) fn current_store_script(candidate: Vec<u8>) -> Vec<Exchange> {
    let slot = channel("17B");
    let mut script = snapshot(candidate.clone());
    script.extend(snapshot(candidate.clone()));
    let mut write = vec![0xf0, 0, 1, 0x0c, 3, 0x71, 0x0a, 1, 65];
    write.extend_from_slice(&candidate[7..]);
    script.extend([
        identity(),
        (write, None),
        (
            vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7],
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7]),
        ),
        step(PodxtRequest::Stored(slot), candidate),
    ]);
    script
}

#[test]
fn admitted_store_binds_the_destination_and_rechecks_the_playing_bytes() {
    let candidate = tone(b"Playing", 10);
    let fake_wrong_slot = fake(snapshot(candidate.clone()));
    let result = admitted_store(&fake_wrong_slot, "17C");
    assert_eq!(result.units[0].state, State::Refused);
    assert!(
        result.units[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("must match")
    );
    assert_eq!(fake_wrong_slot.closed.get(), 1);

    let mut script = snapshot(candidate.clone());
    script.extend(snapshot(tone(b"Playing", 11)));
    let fake_stale = fake(script);
    let result = admitted_store(&fake_stale, "17B");
    assert_eq!(result.units[0].state, State::Refused);
    assert!(
        result.units[0]
            .detail
            .as_deref()
            .unwrap()
            .contains("channel or tone changed")
    );
    assert_eq!(fake_stale.closed.get(), 1);

    let fake_verified = fake(current_store_script(candidate));
    let result = admitted_store(&fake_verified, "17B");
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(result.units[0].stored_slot.as_deref(), Some("17B"));
    assert_eq!(fake_verified.closed.get(), 1);
}

#[test]
fn explicit_discard_uses_the_gui_confirmation_and_refuses_stale_evidence() {
    let source = channel("1A");
    let target = channel("1B");
    let dirty = tone(b"Playing draft", 22);
    let saved = tone(b"Saved target", 30);
    let args = [
        "podxt",
        "1B",
        "--yes",
        "--confirm",
        "--discard-playing-edits",
    ];
    for stale in [false, true] {
        let mut script = recall::Scenario::Dirty.steps(crate::identity_stage::bridge_reply());
        script.extend([
            identity(),
            playing(source),
            step(PodxtRequest::EditBuffer, tone(b"Private source", 22)),
            step(PodxtRequest::Stored(target), saved.clone()),
            packs(),
            step(
                PodxtRequest::EditBuffer,
                if stale {
                    dirty.clone()
                } else {
                    tone(b"Private source", 22)
                },
            ),
            playing(source),
        ]);
        if !stale {
            script.extend([
                step(PodxtRequest::Program(target), None),
                step(PodxtRequest::EditBuffer, saved.clone()),
                playing(target),
            ]);
        }
        let fake = fake(script);
        let report = invoke(W::DeviceRecall, &args, &fake, fixture);
        let row = &report.units[0];
        assert_eq!(fake.closed.get(), 1);
        if stale {
            assert_eq!(row.state, State::Refused, "{report:?}");
            assert!(
                row.detail
                    .as_deref()
                    .unwrap()
                    .contains("recall choice expired")
            );
        } else {
            assert_eq!(row.recall.as_ref().unwrap().channel, "1B");
            assert!(report.error.is_none(), "{report:?}");
        }
    }
}

#[test]
fn backup_verification_logs_a_typed_result_with_checked_release() {
    use crate::session_log::{SessionLog, Severity};
    let temp = tempfile::tempdir().unwrap();
    let backup = store::backup(temp.path());
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(temp.path().into()), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Workbench);
    let request = parse(
        W::DeviceVerifyCurrentStoreBackup,
        &[
            "podxt".into(),
            backup.into(),
            "--yes".into(),
            "--confirm".into(),
        ],
    )
    .unwrap();
    let fake = fake(snapshot(tone(b"Private playing", 10)));
    let report = run(&request, &trace, || Ok(fixture()), &fake);
    assert!(report.error.is_none(), "{report:?}");
    drop(guard);
    let content = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    for private in ["private-backup", "Private playing", "Private tone", "8-2.1"] {
        assert!(!content.contains(private), "{content}");
    }
    let rows: Vec<serde_json::Value> = content
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let released = rows
        .iter()
        .find(|row| row["category"] == "checked_release")
        .unwrap();
    let action = rows
        .iter()
        .find(|row| {
            row["podxt_action"] == "verify_current_store_backup" && row["disposition"] == "applied"
        })
        .unwrap_or_else(|| panic!("missing verification action: {content}"));
    assert_eq!(released["success"], true);
    assert_eq!(released["operation_id"], action["operation_id"]);
}

#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
#[test]
fn verified_review_and_recall_offer_only_after_checked_release() {
    use crate::{
        cli_device::startup_backup,
        session_log::{SessionLog, Severity},
    };

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(root.join("logs")), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Workbench);
    for (command, args, backend) in [
        (
            W::DeviceReviewCurrentStore,
            REVIEW,
            fake(snapshot(tone(b"Playing", 10))),
        ),
        (
            W::DeviceRecall,
            LOCKER,
            Fake {
                recall: Some(recall::Scenario::Clean),
                ..Fake::default()
            },
        ),
    ] {
        let args: Vec<_> = args.iter().map(OsString::from).collect();
        let report = startup_backup::run(
            &parse(command, &args).unwrap(),
            &trace,
            || Ok(fixture()),
            &backend,
            Some(root),
            |unit| {
                assert_eq!(unit.id, "podxt:8-2.1");
                assert_eq!(backend.closed.get(), 1);
                Ok(None)
            },
        )
        .unwrap();
        assert!(report.error.is_none(), "{report:?}");
        assert_eq!(report.units[0].state, State::Verified);
        assert_eq!(backend.opened.borrow().len(), 1);
        assert!(!crate::startup_backup_decided(root, "podxt"));
    }
    drop(guard);
    let rows = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert_eq!(rows.matches(r#""phase":"startup_offer""#).count(), 2);
    assert!(!rows.contains(r#""phase":"startup_choice""#));
}

#[test]
fn startup_options_cover_only_the_admitted_one_shot_commands() {
    use crate::cli_device::startup_backup::Choice;
    for (command, args, admitted) in [
        (W::DeviceReviewCurrentStore, &["podxt"][..], true),
        (W::DeviceReviewLockerChannel, &["podxt", "1B"], true),
        (
            W::DeviceVerifyCurrentStoreBackup,
            &["podxt", "backup"],
            true,
        ),
        (W::DeviceVerifyWholeToneBackup, &["podxt", "backup"], true),
        (W::DeviceSelectPodxt, &["1B"], true),
        (W::DeviceSelectVariax, &["Custom 1", "3"], false),
        (W::DeviceRecall, &["podxt", "1B"], true),
        (W::DeviceRecallVariax, &["T-Model", "1"], false),
        (W::DeviceRecallLinked, &["1B"], false),
        (W::DeviceStore, &["podxt", "1B"], true),
        (W::DeviceStoreCurrent, &["podxt", "1B"], true),
        (W::DevicePodxtEdit, &["podxt", "treble", "10"], true),
        (W::DevicePodxtStage, &["podxt", "treble", "10"], true),
        (W::DeviceRecall, &["--cancel"], false),
        (W::DevicePodxtEdit, &["--cancel"], false),
        (W::DevicePodxtStage, &["--cancel"], false),
        (W::DeviceStoreCurrent, &["--cancel"], false),
    ] {
        let baseline: Vec<_> = args.iter().map(OsString::from).collect();
        assert!(parse(command, &baseline).is_ok(), "{command:?}");
        for (flag, expected) in [
            ("--skip-startup-backup", Choice::Skip),
            ("--startup-backup", Choice::Backup(None)),
        ] {
            let args: Vec<_> = args
                .iter()
                .copied()
                .chain([flag])
                .map(OsString::from)
                .collect();
            let parsed = parse(command, &args);
            if admitted {
                assert_eq!(parsed.unwrap().startup_backup, Some(expected));
            } else {
                assert!(parsed.is_err());
            }
        }
    }
}
