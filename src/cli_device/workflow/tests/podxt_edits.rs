use super::*;
use crate::cli_device::podxt_edit as command;
use crate::hardware_gates::PodxtEditorRead;
use podxt::{Control, Global, LiveTarget, PodxtRequest, Target, Value};

const YES: &[&str] = &["podxt", "drive", "64", "--yes", "--confirm"];

fn attempt(
    command_id: W,
    args: &[&str],
    trace: &Trace,
    fake: &Fake,
    inventory: impl FnOnce() -> Vec<Bridge>,
) -> Report {
    let request = parse(
        command_id,
        &args.iter().map(OsString::from).collect::<Vec<_>>(),
    )
    .unwrap();
    let Action::PodxtEdit(edit) = request.action else {
        panic!("expected PODxt edit command");
    };
    command::run_with(&request, edit, trace, |target, staged, trace| {
        podxt_edit::run(&request, target, staged, trace, || Ok(inventory()), fake)
    })
}

fn invoke_edit(command_id: W, args: &[&str], fake: &Fake) -> Report {
    attempt(
        command_id,
        args,
        &Trace::begin(Endpoint::Workbench),
        fake,
        fixture,
    )
}

pub(super) fn fake(script: Vec<Exchange>) -> Fake {
    Fake {
        pod_script: RefCell::new(Some(script)),
        ..Fake::default()
    }
}

pub(super) fn identity() -> Exchange {
    (
        PodxtRequest::Identity.bytes(),
        Some(crate::identity_stage::bridge_reply()),
    )
}

pub(super) fn channel() -> Exchange {
    (
        PodxtRequest::QueryGlobal(Global::CurrentChannel).bytes(),
        Some(vec![0xf0, 0, 1, 0x0c, 3, 0x56, 17, 0, 0, 1, 1, 0xf7]),
    )
}

pub(super) fn dump(drive: u8, delay_note: u8) -> Exchange {
    let mut frame = vec![0; 168];
    frame[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    frame[7..19].copy_from_slice(b"Private Tone");
    frame[39 + 13] = drive;
    frame[39 + 31] = delay_note;
    frame[167] = 0xf7;
    (PodxtRequest::EditBuffer.bytes(), Some(frame))
}

pub(super) fn snapshot(delay_note: u8) -> Vec<Exchange> {
    vec![
        identity(),
        channel(),
        dump(40, delay_note),
        (
            PodxtRequest::InstalledPacks.bytes(),
            Some(vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0x0a, 4, 0xf7]),
        ),
        channel(),
    ]
}

fn write_script(readback: u8) -> Vec<Exchange> {
    let mut script = snapshot(0);
    script.extend([
        identity(),
        channel(),
        dump(40, 0),
        channel(),
        (vec![0xb0, 13, 64], None),
        dump(readback, 0),
        channel(),
    ]);
    script
}

#[test]
fn stage_previews_without_sending_or_marking_device_unsaved() {
    let fake = fake(snapshot(0));
    let report = invoke_edit(W::DevicePodxtStage, YES, &fake);
    assert!(report.error.is_none(), "{report:?}");
    assert_eq!(fake.closed.get(), 1);
    let row = &report.units[0];
    assert_eq!(row.state, State::Staged);
    let edit = serde_json::to_value(row.edit.as_ref().unwrap()).unwrap();
    assert_eq!(edit["before"], 40);
    assert_eq!(edit["requested"], 64);
    assert!(edit["observed"].is_null());
    assert_eq!(edit["unsaved"], false);
}

#[test]
fn verified_send_records_unsaved_draft_and_correlates_release() {
    use crate::session_log::{SessionLog, Severity};
    let folder = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Workbench);
    let fake = fake(write_script(64));
    let report = attempt(W::DevicePodxtEdit, YES, &trace, &fake, fixture);
    assert!(report.error.is_none(), "{report:?}");
    assert_eq!(report.units[0].state, State::Verified);
    let row = &report.units[0];
    let edit = serde_json::to_value(row.edit.as_ref().unwrap()).unwrap();
    assert_eq!(edit["observed"], 64);
    assert_eq!(edit["unsaved"], true);
    assert!(
        report
            .render(false)
            .unwrap()
            .contains("Unsaved working-buffer edit")
    );
    assert_eq!(fake.closed.get(), 1);

    drop(guard);
    let log = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    assert!(!log.contains("Private Tone"));
    assert!(!log.contains("8-2.1"));
    let rows: Vec<serde_json::Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let applied = rows
        .iter()
        .find(|row| row["disposition"] == "applied")
        .unwrap();
    let release = rows
        .iter()
        .find(|row| row["category"] == "checked_release")
        .unwrap();
    assert_eq!(release["success"], true);
    assert_eq!(applied["operation"], release["operation"]);
    assert!(!applied["operation"].is_null());
}

#[test]
fn consent_and_cancel_stop_before_discovery() {
    let fake = Fake::default();
    let trace = Trace::begin(Endpoint::Workbench);
    for args in [
        &["podxt", "drive", "64", "--yes"][..],
        &["podxt", "drive", "64", "--confirm"],
        &["--cancel"],
    ] {
        let report = attempt(W::DevicePodxtEdit, args, &trace, &fake, || {
            panic!("must not scan");
        });
        let error = report.error.unwrap();
        assert!(error.contains(if args == ["--cancel"] {
            "cancelled"
        } else {
            "both"
        }));
    }
    assert!(fake.opened.borrow().is_empty());
}

#[test]
fn a_closed_write_policy_prevents_even_the_first_exchange() {
    let fake = fake(vec![]);
    let trace = Trace::begin(Endpoint::Workbench);
    let target = LiveTarget::Basic(Control::Drive, Target::Value(Value::new(64).unwrap()));
    let location = fixture().pop().unwrap().location.unwrap();
    let result = fake.with_link(&(), &location, ProductProfile::PodxtLive, &trace, |link| {
        podxt_edit::on_link(
            link,
            &PodxtEditorRead,
            target,
            false,
            &|| false,
            |_, _| panic!("closed operation validated"),
            &trace,
        )
    });
    assert_eq!(result.unwrap_err().state, State::Refused);
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn incorrect_identity_and_invalid_targets_stop_without_a_write() {
    let mut wrong_identity = identity();
    wrong_identity.1.as_mut().unwrap()[15] = 2;
    let unsupported = fake(vec![wrong_identity]);
    let report = invoke_edit(W::DevicePodxtEdit, YES, &unsupported);
    assert!(report.units[0].detail.as_ref().unwrap().contains("3.01"));
    assert!(report.units[0].edit.is_none());
    assert_eq!(unsupported.closed.get(), 1);

    let fake = fake(snapshot(1));
    let report = invoke_edit(
        W::DevicePodxtEdit,
        &["podxt", "delay-time", "500", "--yes", "--confirm"],
        &fake,
    );
    assert_eq!(report.units[0].state, State::Refused);
    assert!(
        report.units[0]
            .detail
            .as_ref()
            .unwrap()
            .contains("delay-note")
    );
    assert_eq!(fake.closed.get(), 1);

    for (name, invalid) in [("drive", "128"), ("tempo", "29"), ("amp", "127")] {
        let args = ["podxt", name, invalid, "--yes", "--confirm"].map(OsString::from);
        assert!(parse(W::DevicePodxtEdit, &args).is_err());
    }
}

#[test]
fn cancellation_during_the_snapshot_stops_before_edit_and_releases() {
    let mut script = snapshot(0);
    script.truncate(3);
    let fake = Fake {
        cancel_on: Some(PodxtRequest::EditBuffer.bytes()),
        ..fake(script)
    };
    let report = invoke_edit(W::DevicePodxtEdit, YES, &fake);
    assert_eq!(report.units[0].state, State::Cancelled);
    assert!(report.units[0].edit.is_none());
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn cancellation_after_send_releases_without_resending_or_restoring() {
    let fake = Fake {
        cancel_on: Some(vec![0xb0, 13, 64]),
        ..fake(write_script(64))
    };
    let report = invoke_edit(W::DevicePodxtEdit, YES, &fake);
    let row = &report.units[0];
    assert_eq!(row.state, State::Cancelled);
    assert!(row.edit.is_none());
    assert!(row.detail.as_ref().unwrap().contains("may be unsaved"));
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn a_verified_no_op_does_not_create_a_draft() {
    let mut script = write_script(40);
    script.remove(9); // The shared editor suppresses an unchanged controller write.
    let fake = fake(script);
    let report = invoke_edit(
        W::DevicePodxtEdit,
        &["podxt", "drive", "40", "--yes", "--confirm"],
        &fake,
    );
    assert!(report.error.is_none(), "{report:?}");
    let edit = serde_json::to_value(report.units[0].edit.as_ref().unwrap()).unwrap();
    assert_eq!(edit["observed"], 40);
    assert_eq!(edit["unsaved"], false);
}

#[test]
fn a_mismatch_or_failed_release_never_publishes_verified_draft_evidence() {
    for (readback, release_fails, wanted) in [
        (40, None, State::Incomplete),
        (64, Some(ProductProfile::PodxtLive), State::CleanupFailed),
    ] {
        let fake = Fake {
            release_fails,
            ..fake(write_script(readback))
        };
        let report = invoke_edit(W::DevicePodxtEdit, YES, &fake);
        let row = &report.units[0];
        assert_eq!(row.state, wanted, "{report:?}");
        assert!(row.edit.is_none());
        let detail = row.detail.as_ref().unwrap();
        assert!(detail.contains(if release_fails.is_some() {
            "Checked release"
        } else {
            "read back as"
        }));
        assert!(detail.contains("Read the buffer before retrying or restoring"));
        assert_eq!(fake.closed.get(), 1);
    }
}

#[test]
fn explicit_unit_selects_only_the_intended_podxt_attachment() {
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
    let trace = Trace::begin(Endpoint::Workbench);
    let fake = fake(write_script(64));
    assert!(
        attempt(W::DevicePodxtEdit, YES, &trace, &fake, inventory)
            .error
            .unwrap()
            .contains("--unit")
    );
    assert!(fake.opened.borrow().is_empty());
    let mut args = YES.to_vec();
    args.extend(["--unit", "podxt:8-3"]);
    let report = attempt(W::DevicePodxtEdit, &args, &trace, &fake, inventory);
    assert!(report.error.is_none(), "{report:?}");
    assert_eq!(
        &*fake.opened.borrow(),
        &[("8-3".into(), ProductProfile::PodxtLive)]
    );
}
