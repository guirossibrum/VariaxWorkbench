use crate::common;

use common::workbench_command;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::Path,
    process::{Command, Output},
};
use variax_workbench::{
    cli_actions::WorkbenchCommand,
    cli_output::{Envelope, Status},
    firmware::{VARIAX_300_600_PRODUCT_ID, VARIAX_300_600_VERSION, synthetic::synthetic_container},
    variax_inspection::FactoryBankView,
};

fn cli(root: &Path, args: &[&str]) -> Output {
    workbench_command!("variax-workbench", root)
        .current_dir(root)
        .env("TMPDIR", root)
        .env("TEMP", root)
        .env("TMP", root)
        .args(args)
        .output()
        .unwrap()
}

fn json(root: &Path, args: &[&str], code: i32) -> Value {
    let out = cli(root, args);
    assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    assert!(out.stderr.is_empty(), "{args:?}: {out:?}");
    let text = std::str::from_utf8(&out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1, "{args:?}: {text}");
    serde_json::from_str(text).unwrap()
}

#[test]
fn every_registered_json_command_has_a_golden_result_from_the_binary() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    let git = |args: &[&str]| {
        let result = Command::new("git")
            .current_dir(path)
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    };
    git(&["init", "-b", "json-fixture"]);
    git(&["remote", "add", "origin", "https://example.invalid/project"]);

    let mut results = BTreeMap::new();
    let mut add = |command: WorkbenchCommand, args: &[&str], code| {
        let command = command.spec().path;
        let invocation: Vec<_> = command.iter().chain(args).copied().collect();
        assert!(
            results
                .insert(command.join(" "), json(path, &invocation, code))
                .is_none()
        );
    };

    use WorkbenchCommand as W;
    add(W::RepositoryStatus, &[".", "--json"], 0);
    std::fs::write(
        path.join("model.vwm"),
        variax_workbench::preset::PresetFile::default_legacy_model()
            .unwrap()
            .as_bytes(),
    )
    .unwrap();
    add(W::VariaxPreferences, &["--json"], 0);
    add(W::PodxtPreferences, &["--json"], 0);
    add(W::VariaxPanel, &["controls", "model.vwm", "--json"], 0);
    std::fs::write(
        path.join("synthetic.vxf"),
        synthetic_container(
            VARIAX_300_600_PRODUCT_ID,
            VARIAX_300_600_VERSION,
            b"fixture",
        ),
    )
    .unwrap();
    add(
        W::VariaxFactory,
        &["1", "--archive", "synthetic.vxf", "--json"],
        1,
    );

    // Device commands stop in argument validation, default-No consent, or
    // explicit cancellation. Successful payloads are covered by fake reports.
    add(W::DeviceList, &["--json", "--json"], 2);
    let refusals: &[(W, &[&str])] = &[
        (W::DeviceStatus, &["--json"][..]),
        (W::DeviceDownload, &["podxt", "--json"]),
        (W::DeviceReadCurrent, &["variax", "--json"]),
        (W::DevicePodxtDiagnostic, &["packs", "--json"]),
        (W::DeviceBackup, &["podxt", "--output", "backup", "--json"]),
        (W::DeviceRecall, &["podxt", "1B", "--json"]),
        (W::DeviceStore, &["podxt", "1B", "backup", "--json"]),
        (W::DeviceReviewLockerChannel, &["podxt", "1B", "--json"]),
        (W::DeviceReviewCurrentStore, &["podxt", "--json"]),
        (
            W::DeviceVerifyCurrentStoreBackup,
            &["podxt", "backup", "--json"],
        ),
        (
            W::DeviceVerifyWholeToneBackup,
            &["podxt", "backup", "--json"],
        ),
        (W::DeviceStoreCurrent, &["podxt", "1B", "backup", "--json"]),
        (W::DeviceRecallVariax, &["Spank", "1", "--json"]),
        (W::DeviceSelectPodxt, &["1B", "--json"]),
        (W::DeviceSelectVariax, &["Spank", "1", "--json"]),
        (W::DeviceRecallLinked, &["1B", "--json"]),
        (W::DevicePodxtStage, &["podxt", "drive", "12", "--json"]),
        (W::DevicePodxtEdit, &["podxt", "drive", "12", "--json"]),
        (W::DeviceFollow, &["variax", "--json"]),
        (W::DeviceTuner, &["podxt", "--json"]),
    ];
    for &(command, args) in refusals {
        add(command, args, 3);
    }
    for command in [
        W::DeviceVariaxWrite,
        W::DeviceVariaxReadUnmodified,
        W::DeviceVariaxRevert,
        W::DeviceVariaxSync,
    ] {
        add(command, &["--cancel", "--json"], 130);
    }
    let registered: std::collections::BTreeSet<_> = W::ALL
        .iter()
        .map(|command| command.spec())
        .filter(|spec| spec.arguments.contains("--json"))
        .map(|spec| spec.path.join(" "))
        .collect();
    assert_eq!(registered, results.keys().cloned().collect());
    assert_eq!(
        results,
        serde_json::from_str(include_str!("../fixtures/cli-json/commands-v1.json")).unwrap()
    );
}

#[test]
fn diagnostic_cancel_has_a_single_schema_one_envelope() {
    let root = tempfile::tempdir().unwrap();
    let actual = json(
        root.path(),
        &["device", "podxt-diagnostic", "--cancel", "--json"],
        130,
    );
    assert_eq!(
        actual,
        serde_json::from_str::<Value>(include_str!(
            "../fixtures/cli-json/podxt-diagnostic-cancel-v1.json"
        ))
        .unwrap()
    );
}

#[test]
fn factory_bank_success_has_the_versioned_shape_without_a_vendor_archive() {
    let positions = ["Bridge", "Middle", "Neck"].map(str::to_owned);
    let fields = FactoryBankView {
        bank: 1,
        name: "Fixture",
        positions: &positions,
    };
    let actual = serde_json::to_value(Envelope::new(Status::Ok, None, fields)).unwrap();
    assert_eq!(
        actual,
        serde_json::from_str::<Value>(include_str!("../fixtures/cli-json/factory-v1.json"))
            .unwrap()
    );
}

#[test]
fn exit_codes_are_independent_of_the_output_format() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    for (args, code) in [
        (&["version"][..], 0),
        (&["preset", "inspect", "missing.vwm"][..], 1),
        (&["unrecognized-command"][..], 2),
        (&["file", "copy"][..], 2),
        (&["device", "recall", "podxt", "99Z"][..], 2),
        (&["podxt", "remove", "missing.l6c", "new.l6c", "1:1"][..], 3),
        (&["device", "status"][..], 3),
        (&["file", "copy", "missing", "--cancel"][..], 130),
        (&["device", "recall", "--cancel"][..], 130),
        (&["device", "podxt-diagnostic", "--cancel"][..], 130),
        (&["device", "string-volume", "--cancel"][..], 130),
        (
            &[
                "device",
                "string-volume",
                "preview",
                "1",
                "1",
                "1",
                "1",
                "1",
                "1",
            ][..],
            3,
        ),
        (&["device", "string-volume", "preview"][..], 2),
    ] {
        let out = cli(path, args);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {out:?}");
    }
    let script = path.join("session.txt");
    std::fs::write(&script, "open variax model.vwm\nvariax edit --name Draft\n").unwrap();
    std::fs::write(
        path.join("model.vwm"),
        variax_workbench::preset::PresetFile::default_legacy_model()
            .unwrap()
            .as_bytes(),
    )
    .unwrap();
    let out = cli(path, &["session", "session.txt"]);
    assert_eq!(out.status.code(), Some(4), "{out:?}");
}
