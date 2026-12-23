use super::*;
use crate::cli_device::locker::{Locker, Output};
use crate::pod_preset::PodTone;
use line6_devices::family::podxt::{BankKind, Location as Slot, PodxtRequest};
use std::path::Path as FilePath;

fn slot(index: u16) -> Slot {
    Slot::new(BankKind::Tones, index).unwrap()
}

fn renamed(name: &str) -> Vec<u8> {
    let mut dump = store::tone();
    // The original name occupies twelve bytes. Staging preserves the raw
    // padding beyond those bytes when the canonical file values are equal.
    dump[7..19].fill(b' ');
    dump[7..7 + name.len()].copy_from_slice(name.as_bytes());
    dump
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

#[test]
fn device_bank_drop_rejects_mismatched_types_and_accepts_self_drop() {
    let temp = tempfile::tempdir().unwrap();
    let backup = store::backup(temp.path());
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    cmd(
        &mut locker,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    assert!(
        cmd(&mut locker, &trace, &["drop-device-bank", "tones", "tones"]).contains("unchanged")
    );
    assert!(
        command(
            &mut locker,
            &trace,
            &["drop-device-bank", "tones", "fx-setups"]
        )
        .is_err()
    );
    assert!(!locker.dirty());
}

fn command(locker: &mut Locker, trace: &Trace, args: &[&str]) -> Result<String, String> {
    locker
        .command(&words(args), || panic!("unexpected editor tone"), trace)
        .map(|output| {
            let Output::Text(text) = output else {
                panic!("unexpected open")
            };
            text
        })
}

fn cmd(locker: &mut Locker, trace: &Trace, args: &[&str]) -> String {
    command(locker, trace, args).unwrap()
}

fn queue(locker: &mut Locker, trace: &Trace, backup: &FilePath) {
    cmd(locker, trace, &["load-backup", backup.to_str().unwrap()]);
    cmd(locker, trace, &["rename", "1B", "Second"]);
    cmd(locker, trace, &["rename", "1A", "First"]);
    assert!(cmd(locker, trace, &["queue", "sync"]).contains("Next: 1A"));
}

const COMMIT: [u8; 7] = [0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7];
const ACK: [u8; 7] = [0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7];

#[test]
fn locker_rename_rejects_empty_submissions_without_changing_staged_edits() {
    let root = tempfile::tempdir().unwrap();
    let backup = store::backup(root.path());
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    cmd(
        &mut locker,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    cmd(&mut locker, &trace, &["rename", "1A", "First"]);
    assert!(command(&mut locker, &trace, &["rename", "1A", ""]).is_err());
    cmd(&mut locker, &trace, &["queue", "sync"]);
    let prepared = cmd(&mut locker, &trace, &["prepare", "1A"]);
    assert!(prepared.contains("First"));
    assert!(cmd(&mut locker, &trace, &["cancel"]).contains("Staged edits retained"));
}

fn addressed_write(slot: Slot, name: &str) -> Vec<u8> {
    let mut write = vec![
        0xf0,
        0,
        1,
        0x0c,
        3,
        0x71,
        0x0a,
        (slot.address() >> 7) as u8,
        (slot.address() & 0x7f) as u8,
    ];
    write.extend_from_slice(&renamed(name)[7..]);
    write
}

fn identity() -> (Vec<u8>, Option<Vec<u8>>) {
    (
        PodxtRequest::Identity.bytes(),
        Some(crate::identity_stage::bridge_reply()),
    )
}

fn stored(mut dump: Vec<u8>) -> Vec<u8> {
    dump.extend_from_slice(&COMMIT);
    dump
}

fn script(fake: &Fake, entries: &[(Slot, &str)], reply: Option<Vec<u8>>) {
    let mut steps = vec![identity()];
    steps.extend(
        entries
            .iter()
            .map(|(slot, name)| (addressed_write(*slot, name), None)),
    );
    steps.push((COMMIT.to_vec(), reply));
    *fake.pod_script.borrow_mut() = Some(steps);
}

#[test]
fn sync_acknowledges_one_ordered_block_then_reselects_the_current_stored_patch() {
    for route in [RouteClass::LinuxPodxtRawMidi, RouteClass::WindowsPodxtUsb] {
        check_sync_transcript(route);
    }
}

fn check_sync_transcript(route: RouteClass) {
    use crate::session_log::{SessionLog, Severity};
    let root = tempfile::tempdir().unwrap();
    let backup = store::backup(root.path());
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().into()), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Podxt);
    let mut locker = Locker::default();
    let fake = Fake {
        pod_route: Some(route),
        ..Fake::default()
    };
    queue(&mut locker, &trace, &backup);
    assert!(command(&mut locker, &trace, &["prepare", "1B"]).is_err());
    cmd(&mut locker, &trace, &["prepare", "batch"]);
    script(
        &fake,
        &[(slot(0), "First"), (slot(1), "Second")],
        Some(ACK.to_vec()),
    );
    fake.pod_script
        .borrow_mut()
        .as_mut()
        .unwrap()
        .push((PodxtRequest::Program(slot(0)).bytes(), None));
    let text = locker
        .store_with(None, Some(slot(0)), None, &trace, || Ok(fixture()), &fake)
        .unwrap();
    assert!(text.contains("2 slots acknowledged"));
    for (index, label, name) in [(0, "1A", "First"), (1, "1B", "Second")] {
        let Output::Open(location, tone) = locker
            .command(&words(&["open", label]), || unreachable!(), &trace)
            .unwrap()
        else {
            panic!("expected editor copy")
        };
        assert_eq!(location, slot(index));
        assert_eq!(tone.name(), name);
    }
    assert!(!locker.dirty());
    assert_eq!(fake.closed.get(), 1);
    drop(guard);
    let content = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!content.contains("private-backup"));
    let rows: Vec<serde_json::Value> = content
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let stores: Vec<_> = rows
        .iter()
        .filter(|row| row["category"] == "podxt_store")
        .collect();
    assert_eq!(stores.len(), 2);
    assert!(stores.iter().all(|store| store["outcome"] == "acknowledged"
        && rows.iter().any(|row| {
            row["category"] == "checked_release"
                && row["success"] == true
                && row["operation_id"] == store["operation_id"]
        })));
}

#[test]
fn uncertain_block_stops_later_device_commands_and_retains_staging() {
    let root = tempfile::tempdir().unwrap();
    let trace = Trace::begin(Endpoint::Podxt);
    let fake = Fake::default();
    let mut locker = Locker::default();
    queue(&mut locker, &trace, &store::backup(root.path()));
    cmd(&mut locker, &trace, &["prepare", "batch"]);
    script(&fake, &[(slot(0), "First"), (slot(1), "Second")], None);
    let error = locker
        .store_with(None, Some(slot(0)), None, &trace, || Ok(fixture()), &fake)
        .unwrap_err();
    assert!(error.contains("state unknown"));
    assert!(error.contains("2 unverified slots remain staged"));
    assert!(locker.device_blocker().is_some());
    cmd(&mut locker, &trace, &["queue", "sync"]);
    cmd(&mut locker, &trace, &["prepare", "batch"]);
    assert!(
        locker
            .store_with(
                None,
                Some(slot(0)),
                None,
                &trace,
                || panic!("discovery after uncertainty"),
                &fake
            )
            .is_err()
    );
    assert!(
        locker
            .read_with(
                &[slot(1)],
                None,
                &trace,
                || panic!("read after uncertainty"),
                &fake
            )
            .is_err()
    );
    assert_eq!(fake.closed.get(), 1);
    cmd(&mut locker, &trace, &["cancel"]);
    cmd(&mut locker, &trace, &["discard", "staged", "--confirm"]);
    assert!(!locker.dirty());
    assert!(locker.device_blocker().is_some());
}

#[test]
fn live_reads_require_explicit_selection_with_two_units_and_bind_staging() {
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    let fake = Fake::default();
    let inventory = || {
        let mut bridges = fixture();
        bridges.push(Bridge {
            standalone_variax: false,
            id: "8-2.2".into(),
            location: Some(Location {
                standalone_variax: false,
                path: "8-2.2".into(),
                address: 8,
            }),
            detail: None,
        });
        Ok(bridges)
    };
    let error = locker
        .read_with(&[slot(0)], None, &trace, inventory, &fake)
        .unwrap_err();
    assert!(error.contains("--unit ID"));
    assert!(fake.opened.borrow().is_empty());
    *fake.pod_script.borrow_mut() = Some(vec![
        (
            PodxtRequest::Identity.bytes(),
            Some(crate::identity_stage::bridge_reply()),
        ),
        (
            PodxtRequest::Stored(slot(0)).bytes(),
            Some(stored(store::tone())),
        ),
    ]);
    locker
        .read_with(&[slot(0)], Some("podxt:8-2.2"), &trace, inventory, &fake)
        .unwrap();
    assert_eq!(&fake.opened.borrow()[0].0, "8-2.2");
    let error = locker
        .read_with(&[slot(0)], Some("podxt:8-2.1"), &trace, inventory, &fake)
        .unwrap_err();
    assert!(error.contains("different attachment"));
    assert_eq!(fake.closed.get(), 1);

    cmd(&mut locker, &trace, &["rename", "1A", "Edited"]);
    *fake.pod_script.borrow_mut() = Some(vec![
        (
            PodxtRequest::Identity.bytes(),
            Some(crate::identity_stage::bridge_reply()),
        ),
        (
            PodxtRequest::Stored(slot(0)).bytes(),
            Some(stored(renamed("Changed"))),
        ),
    ]);
    locker
        .read_with(&[slot(0)], Some("podxt:8-2.2"), &trace, inventory, &fake)
        .unwrap();
    cmd(&mut locker, &trace, &["queue", "sync"]);
    let error = command(&mut locker, &trace, &["prepare", "1A"]).unwrap_err();
    assert!(error.contains("slot baseline changed"));
}

#[test]
fn cancelling_after_first_send_commits_only_the_dispatched_prefix() {
    let temp = tempfile::tempdir().unwrap();
    let trace = Trace::begin(Endpoint::Podxt);
    let fake = Fake {
        cancel_on: Some(addressed_write(slot(0), "First")),
        ..Fake::default()
    };
    let mut locker = Locker::default();
    queue(&mut locker, &trace, &store::backup(temp.path()));
    cmd(&mut locker, &trace, &["prepare", "batch"]);
    script(&fake, &[(slot(0), "First")], Some(ACK.to_vec()));
    fake.pod_script
        .borrow_mut()
        .as_mut()
        .unwrap()
        .push((renamed("Second"), None));
    let result = locker
        .store_with(None, Some(slot(1)), None, &trace, || Ok(fixture()), &fake)
        .unwrap();
    assert!(result.contains("1 slots acknowledged"));
    assert!(cmd(&mut locker, &trace, &["status"]).contains("1 staged, 0 queued."));
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn device_revert_adopts_fresh_data_only_for_the_requested_slots() {
    let root = tempfile::tempdir().unwrap();
    let trace = Trace::begin(Endpoint::Podxt);
    let fake = Fake::default();
    let mut locker = Locker::default();
    queue(&mut locker, &trace, &store::backup(root.path()));
    cmd(&mut locker, &trace, &["cancel"]);
    *fake.pod_script.borrow_mut() = Some(vec![
        identity(),
        (
            PodxtRequest::Stored(slot(1)).bytes(),
            Some(stored(renamed("Fresh 1B"))),
        ),
    ]);
    locker
        .read_slots_with(
            &[slot(1)],
            Some(crate::session_log::PodxtAction::RevertSelectedSlot),
            None,
            &trace,
            || Ok(fixture()),
            &fake,
        )
        .unwrap();
    assert!(cmd(&mut locker, &trace, &["status"]).contains("1 staged, 0 queued."));
    let Output::Open(_, tone) = locker
        .command(&words(&["open", "1B"]), || unreachable!(), &trace)
        .unwrap()
    else {
        panic!("expected fresh device copy")
    };
    assert_eq!(tone.name(), "Fresh 1B");
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn identical_single_drag_marks_destinations_and_self_drop_is_noop() {
    let temp = tempfile::tempdir().unwrap();
    let backup = store::backup(temp.path());
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    cmd(
        &mut locker,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    cmd(&mut locker, &trace, &["drop-device", "1A", "1A"]);
    assert!(cmd(&mut locker, &trace, &["status"]).contains("0 staged, 0 queued."));
    cmd(&mut locker, &trace, &["drop-device", "1A", "1B"]);
    assert!(cmd(&mut locker, &trace, &["status"]).contains("2 staged, 0 queued."));
    let mut file_drop = Locker::default();
    cmd(
        &mut file_drop,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    let Output::Open(_, tone) = file_drop
        .command(&words(&["open", "1A"]), || unreachable!(), &trace)
        .unwrap()
    else {
        panic!("expected tone")
    };
    let path = temp.path().join("copy.l6t");
    tone.save_copy(&path).unwrap();
    cmd(
        &mut file_drop,
        &trace,
        &["drop-file", path.to_str().unwrap(), "1B"],
    );
    assert!(cmd(&mut file_drop, &trace, &["status"]).contains("1 staged, 0 queued."));
}

#[test]
fn grouped_device_drag_commands_preserve_supplied_source_order() {
    let temp = tempfile::tempdir().unwrap();
    let backup = store::backup(temp.path());
    let trace = Trace::begin(Endpoint::Podxt);
    for operation in [
        "drop-device-group",
        "drop-device-copy",
        "drop-device-reorder",
    ] {
        let mut locker = Locker::default();
        cmd(
            &mut locker,
            &trace,
            &["load-backup", backup.to_str().unwrap()],
        );
        cmd(&mut locker, &trace, &["rename", "1A", "Selected A"]);
        cmd(&mut locker, &trace, &["rename", "1C", "Selected C"]);
        if operation == "drop-device-reorder" {
            cmd(&mut locker, &trace, &[operation, "after", "2A", "1C", "1A"]);
        } else {
            cmd(&mut locker, &trace, &[operation, "1D", "1C", "1A"]);
        }
        for (slot, expected) in [("1D", "Selected C"), ("2A", "Selected A")] {
            let Output::Open(_, tone) = locker
                .command(&words(&["open", slot]), || unreachable!(), &trace)
                .unwrap()
            else {
                panic!("expected tone")
            };
            assert_eq!(tone.name(), expected, "{operation} {slot}");
        }
    }
}

#[test]
fn clipboard_multi_selection_uses_first_slot_and_marks_equal_pastes() {
    let temp = tempfile::tempdir().unwrap();
    let backup = store::backup(temp.path());
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    cmd(
        &mut locker,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    cmd(&mut locker, &trace, &["rename", "1B", "First copied"]);
    assert!(cmd(&mut locker, &trace, &["copy", "1B", "1A"]).contains("Copied 1B"));
    cmd(&mut locker, &trace, &["stage-clipboard", "1A", "1C"]);
    let Output::Open(_, first) = locker
        .command(&words(&["open", "1A"]), || unreachable!(), &trace)
        .unwrap()
    else {
        panic!("expected tone")
    };
    assert_eq!(first.name(), "First copied");
    let Output::Open(_, untouched) = locker
        .command(&words(&["open", "1C"]), || unreachable!(), &trace)
        .unwrap()
    else {
        panic!("expected tone")
    };
    assert_ne!(untouched.name(), "First copied");
    assert!(command(&mut locker, &trace, &["copy", "1A", "invalid"]).is_err());
    let mut equal = Locker::default();
    cmd(
        &mut equal,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    cmd(&mut equal, &trace, &["copy", "1A", "1B"]);
    cmd(&mut equal, &trace, &["stage-clipboard", "1A", "1B"]);
    assert!(cmd(&mut equal, &trace, &["status"]).contains("1 staged, 0 queued."));
}

#[test]
fn stage_editor_file_clipboard_and_device_copy_then_revert_and_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    let backup = store::backup(temp.path());
    cmd(
        &mut locker,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    let tone = PodTone::new_podxt_tone("Edited").unwrap();
    locker
        .command(&words(&["stage-editor", "1A"]), || Ok(tone.clone()), &trace)
        .unwrap();
    cmd(&mut locker, &trace, &["copy", "1A"]);
    cmd(&mut locker, &trace, &["stage-clipboard", "1B"]);
    cmd(&mut locker, &trace, &["drop-device", "1B", "1C"]);
    let path = temp.path().join("file.l6t");
    tone.save_copy(&path).unwrap();
    cmd(
        &mut locker,
        &trace,
        &["drop-file", path.to_str().unwrap(), "1D"],
    );
    assert!(cmd(&mut locker, &trace, &["status"]).contains("4 staged, 0 queued."));
    cmd(&mut locker, &trace, &["select", "1C"]);
    assert!(cmd(&mut locker, &trace, &["queue", "selected"]).contains("Next: 1C"));
    assert!(command(&mut locker, &trace, &["discard", "selected", "--confirm"]).is_err());
    cmd(&mut locker, &trace, &["cancel"]);
    cmd(&mut locker, &trace, &["discard", "selected", "--confirm"]);
    assert!(cmd(&mut locker, &trace, &["status"]).contains("3 staged, 0 queued."));
    cmd(&mut locker, &trace, &["bank", "fx-setups"]);
    cmd(&mut locker, &trace, &["rename", "2", "FX setup"]);
    assert!(cmd(&mut locker, &trace, &["status"]).contains("FX 2 · staged"));
    cmd(&mut locker, &trace, &["discard", "staged", "--confirm"]);
    assert!(!locker.dirty());
}

#[test]
fn fixed_device_bundle_stages_every_slot_in_topology_order() {
    use crate::pod_preset::{ContainerKind, pod_bundle_from_tones};
    use line6_devices::family::podxt::{EditBuffer, TonePayload};

    let temp = tempfile::tempdir().unwrap();
    let trace = Trace::begin(Endpoint::Podxt);
    let mut locker = Locker::default();
    let backup = store::backup(temp.path());
    cmd(
        &mut locker,
        &trace,
        &["load-backup", backup.to_str().unwrap()],
    );
    let original = TonePayload::from_dump(&EditBuffer::parse(store::tone()).unwrap()).unwrap();
    let banks: Vec<_> = BankKind::ALL
        .into_iter()
        .zip([
            ContainerKind::L6pa,
            ContainerKind::L6as,
            ContainerKind::L6fs,
        ])
        .map(|(kind, container)| {
            let tone = PodTone::from_podxt_payload(original.as_bytes(), container).unwrap();
            (kind.name(), vec![tone; usize::from(kind.size())])
        })
        .collect();
    let mut bundle = pod_bundle_from_tones(true, &banks).unwrap();
    bundle
        .edit_tone(2, 1, |tone| tone.rename("Bundle FX"))
        .unwrap();
    let path = temp.path().join("edits.l6b");
    bundle.save_copy(&path).unwrap();
    assert_eq!(
        cmd(
            &mut locker,
            &trace,
            &["stage-bundle", path.to_str().unwrap(), "--confirm"]
        ),
        "299 slots staged.\n"
    );
    assert!(cmd(&mut locker, &trace, &["queue", "sync"]).contains("Next: 1A"));
    assert!(cmd(&mut locker, &trace, &["status"]).contains("FX 2 · staged · \"Bundle FX\""));
    cmd(&mut locker, &trace, &["prepare", "batch"]);
    let wrong = locker
        .store_with(
            Some(slot(0)),
            None,
            None,
            &trace,
            || panic!("discovery for another slot"),
            &Fake::default(),
        )
        .unwrap_err();
    assert!(wrong.contains("confirm that same target"));
    cmd(&mut locker, &trace, &["cancel"]);
}
