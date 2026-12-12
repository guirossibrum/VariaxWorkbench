use crate::common;

use common::workbench_command;
use std::{fs, path::Path, process::Command};

use serde_json::Value;
use variax_workbench::{
    edit::{BODY, PICKUP1, PICKUP2, WIRING},
    firmware::{
        PODXT_LIVE_PRODUCT_ID, PODXT_LIVE_VERSION, VARIAX_300_600_PRODUCT_ID,
        VARIAX_300_600_VERSION, synthetic::synthetic_container,
    },
    preset::PresetFile,
    probe_report::{self, OpenGates, ReportMode, SanitizedFacts},
    session_log::HelpLink,
    variax_preferences,
};

fn cli(root: &Path, args: &[&str]) -> Command {
    let mut command = workbench_command!("variax-workbench", root);
    command.args(args);
    command
}

fn ok(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn reject(command: &mut Command, expected: &str) {
    let output = command.output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(expected),
        "{output:?}"
    );
}

fn json(command: &mut Command) -> Value {
    serde_json::from_str(&ok(command)).unwrap()
}

#[test]
fn help_lists_desktop_targets_and_screenshot_routes_through_the_launcher() {
    let directory = tempfile::tempdir().unwrap();
    let links = ok(&mut cli(directory.path(), &["diagnostics", "help-links"]));
    assert_eq!(links.lines().count(), HelpLink::ALL.len());
    for link in HelpLink::ALL {
        let (label, url) = link.details();
        assert!(links.lines().any(|line| line == format!("{label}\t{url}")));
    }
    let inventory = ok(&mut cli(directory.path(), &["coverage"]));
    assert!(inventory.contains("Desktop screenshot output` | Implemented · `gui`"));
    #[cfg(feature = "gui")]
    assert!(ok(&mut cli(directory.path(), &["gui", "--help"])).contains("--screenshot OUTPUT.png"));
    #[cfg(not(feature = "gui"))]
    reject(
        &mut cli(directory.path(), &["gui", "--help"]),
        "GUI unavailable",
    );
}

#[test]
fn repository_refresh_reports_local_changes_and_hides_remote_credentials() {
    let directory = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(directory.path())
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        ["init", "-b", "local-fixture"].as_slice(),
        [
            "remote",
            "add",
            "origin",
            "https://user:private@example.invalid/project?token=private",
        ]
        .as_slice(),
    ] {
        let output = git(args);
        assert!(output.status.success(), "{output:?}");
    }
    let status = || {
        json(
            cli(directory.path(), &["diagnostics", "repository"])
                .arg(directory.path())
                .arg("--json"),
        )
    };
    let before = status();
    assert_eq!(before["commit"], "(initial)");
    assert_eq!(before["branch"], "local-fixture");
    assert_eq!(before["origin"], "https://example.invalid/project");
    assert_eq!(before["changed_files"], 0);
    fs::write(directory.path().join("new"), b"fixture").unwrap();
    assert_eq!(status()["changed_files"], 1);
}

#[test]
fn preferences_share_author_validation_folder_choices_and_cancel() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("not-created-yet");
    let preference_cli = || {
        let mut command = cli(directory.path(), &["variax", "preferences", "--data-dir"]);
        command.arg(&root);
        command
    };
    let folder_cli = |kind| {
        let mut command = cli(directory.path(), &["variax", "folder", kind, "--data-dir"]);
        command.arg(&root);
        command
    };
    assert_eq!(json(preference_cli().arg("--json"))["default_author"], "");
    reject(
        folder_cli("body-definitions").arg("--open"),
        "No override folder",
    );
    reject(preference_cli().arg("--cancel"), "Cancelled.");
    assert!(!root.exists());
    reject(preference_cli().args(["--author", "Ana 🎸"]), "18");
    assert!(!root.exists());

    ok(preference_cli().args(["--author", "Ana"]));
    let settings = variax_preferences::settings_path(&root.join("editor-preferences.txt"));
    assert_eq!(
        variax_preferences::load(&settings).unwrap().default_author,
        "Ana"
    );

    let artwork = directory.path().join("artist artwork");
    let definitions = directory.path().join("body definitions");
    for (kind, folder) in [("artwork", &artwork), ("body-definitions", &definitions)] {
        reject(folder_cli(kind).arg("--set").arg(folder), "folder");
        fs::create_dir(folder).unwrap();
        ok(folder_cli(kind).arg("--set").arg(folder));
        assert_eq!(
            ok(&mut folder_cli(kind)).trim_end(),
            folder.to_str().unwrap()
        );
    }
    assert_eq!(
        variax_preferences::load(&settings).unwrap().default_author,
        "Ana"
    );

    fs::write(&settings, b"{broken").unwrap();
    reject(
        preference_cli().args(["--author", "Existing"]),
        "Could not read",
    );
    assert_eq!(fs::read(settings).unwrap(), b"{broken");
    let packs = ok(&mut cli(directory.path(), &["podxt", "model-packs"]));
    assert_eq!(
        packs,
        "1\tMetal Shop\n2\tCollector Classics\n4\tFX Junkie\n8\tBass Expansion\n"
    );
}

#[test]
fn inspector_views_use_real_panel_slots_and_preserve_the_model() {
    let directory = tempfile::tempdir().unwrap();
    let model = directory.path().join("guitar.vwm");
    let mut preset = PresetFile::default_legacy_model().unwrap();
    fs::write(&model, preset.as_bytes()).unwrap();

    for (panel, expected) in [
        ("body", &[BODY][..]),
        ("pickups", &[PICKUP1, PICKUP2][..]),
        ("controls", &[WIRING][..]),
    ] {
        let inspect = || {
            let mut command = cli(directory.path(), &["variax", "panel", panel]);
            command.arg(&model);
            command
        };
        assert!(ok(&mut inspect()).contains(panel));
        let view = json(inspect().arg("--json"));
        assert_eq!(view["panel"], panel);
        if panel == "controls" {
            let parameter = &view["models"][0]["parameters"][0];
            assert_eq!(parameter["label"], "Volume resistance");
            assert_eq!(parameter["unit"], "kΩ");
        }
        let models = view["models"].as_array().unwrap();
        assert_eq!(
            models
                .iter()
                .map(|row| row["slot"].as_u64().unwrap() as u32)
                .collect::<Vec<_>>(),
            expected
        );
    }
    assert_eq!(fs::read(&model).unwrap(), preset.as_bytes());

    let acoustic = variax_workbench::variax_models::load_catalog()
        .into_iter()
        .find(|entry| entry.kind == "body" && variax_workbench::edit::is_acoustic(entry.id))
        .unwrap();
    preset.select_model(BODY, acoustic.id).unwrap();
    fs::write(&model, preset.as_bytes()).unwrap();
    let output = json(
        cli(directory.path(), &["variax", "panel", "pickups"])
            .arg(&model)
            .arg("--json"),
    );
    assert!(output["unavailable"].as_str().unwrap().contains("acoustic"));
}

#[test]
fn factory_archive_refuses_unverified_bytes_and_leaves_preferences_alone() {
    let directory = tempfile::tempdir().unwrap();
    let data = directory.path().join("preferences");
    let archive = directory.path().join("synthetic.vxf");
    let bytes = synthetic_container(
        VARIAX_300_600_PRODUCT_ID,
        VARIAX_300_600_VERSION,
        b"synthetic image",
    );
    fs::write(&archive, &bytes).unwrap();
    let archive_command = || {
        let mut command = cli(
            directory.path(),
            &["variax", "factory-archive", "--data-dir"],
        );
        command.arg(&data);
        command
    };
    reject(archive_command().arg("--cancel"), "Cancelled.");
    reject(archive_command().arg("--set").arg(&archive), "SHA-256");
    assert!(!data.exists());
    let error = cli(
        directory.path(),
        &["variax", "factory-reference", "1", "--archive"],
    )
    .arg(&archive)
    .arg("--json")
    .output()
    .unwrap();
    assert_eq!(error.status.code(), Some(1));
    assert!(error.stderr.is_empty());
    let value: Value = serde_json::from_slice(&error.stdout).unwrap();
    assert!(value["error"].as_str().unwrap().contains("SHA-256"));
    reject(
        cli(
            directory.path(),
            &["variax", "factory-reference", "0", "--archive"],
        )
        .arg(&archive),
        "from 1 through 10",
    );
    assert_eq!(fs::read(archive).unwrap(), bytes);
}

#[test]
fn device_check_report_copies_only_the_shared_sanitized_report_format() {
    use probe_report::{
        ReportCleanup, ReportDecision, ReportGate, ReportIdentity, ReportStatus, ReportStop,
        StageFact,
    };

    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("report.txt");
    let output = directory.path().join("copy.txt");
    let stages = [ReportGate::OsDiscovery, ReportGate::IdentityRequest].map(|gate| StageFact {
        stage: if gate == ReportGate::OsDiscovery {
            1
        } else {
            2
        },
        gate,
        decision: ReportDecision::None,
        status: ReportStatus::NotRun,
        stop: ReportStop::None,
        cleanup: ReportCleanup::NotRun,
        bridge: ReportIdentity::None,
        guitar: ReportIdentity::None,
    });
    let text = probe_report::render(&SanitizedFacts {
        mode: ReportMode::Simulation,
        gates: OpenGates::None,
        stages,
    });
    probe_report::save_sanitized_report(&input, &text).unwrap();
    let report = |path: &Path| {
        let mut command = cli(directory.path(), &["diagnostics", "device-check-report"]);
        command.arg(path);
        command
    };
    assert_eq!(ok(&mut report(&input)), text);
    ok(report(&input).arg("--output").arg(&output));
    reject(
        report(&input).arg("--output").arg(&output),
        "already exists",
    );
    assert_eq!(fs::read_to_string(&output).unwrap(), text);
    fs::write(&input, format!("{text} /private/identifier")).unwrap();
    reject(&mut report(&input), "sanitized Device Check report");
    fs::write(&input, "device-check schema=2 writes=none").unwrap();
    reject(&mut report(&input), "sanitized Device Check report");
    reject(
        &mut cli(
            directory.path(),
            &["diagnostics", "device-check-report", "--cancel"],
        ),
        "Cancelled.",
    );
}

#[test]
fn firmware_and_descriptor_inspect_only_local_fixture_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let archive = directory.path().join("file.vxf");
    for (family, product, version) in [
        ("variax", VARIAX_300_600_PRODUCT_ID, VARIAX_300_600_VERSION),
        ("podxt", PODXT_LIVE_PRODUCT_ID, PODXT_LIVE_VERSION),
    ] {
        fs::write(&archive, synthetic_container(product, version, b"fixture")).unwrap();
        let output = ok(cli(directory.path(), &["device", "firmware", family]).arg(&archive));
        assert!(output.contains(&format!("Product: 0x{product:08x}")));
        assert!(output.contains(&format!("Version word: 0x{version:08x}")));
    }
    reject(
        cli(directory.path(), &["device", "firmware", "variax"]).arg(&archive),
        "WrongProduct",
    );
    let output = ok(cli(directory.path(), &["device", "firmware", "hd500x"]).arg(&archive));
    assert!(output.contains("Physical target: Unknown"));

    let descriptor = directory.path().join("descriptor.bin");
    let bytes = [
        18, 1, 0, 2, 0, 0, 0, 64, 0x41, 0x0e, 0x59, 0x41, 0, 1, 1, 2, 0, 1,
    ];
    fs::write(&descriptor, bytes).unwrap();
    let output = ok(cli(directory.path(), &["hd500x", "device-descriptor"]).arg(&descriptor));
    assert!(output.contains("PID: 0x4159"));
    assert!(output.contains("Preflight: IdentityMatchesInf"));
    assert!(output.contains("Hardware status: UnverifiedAndLocked"));
    fs::write(&descriptor, &bytes[..17]).unwrap();
    reject(
        cli(directory.path(), &["hd500x", "device-descriptor"]).arg(&descriptor),
        "IncompleteDescriptor",
    );
}

#[test]
fn podxt_general_preferences_drive_new_tones_and_offline_editor_windows() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    assert!(
        json(&mut cli(root, &["podxt", "preferences", "--json"]))["double_click_opens_editor"]
            .as_bool()
            .unwrap()
    );
    ok(&mut cli(
        root,
        &["podxt", "preferences", "--double-click-opens", "off"],
    ));
    ok(&mut cli(
        root,
        &["podxt", "preferences", "--author", "New author"],
    ));
    ok(cli(root, &["podxt", "preferences", "--home"]).arg(root));
    ok(&mut cli(
        root,
        &["podxt", "preferences", "--clear-optional-dialogs"],
    ));

    let persisted = json(&mut cli(root, &["podxt", "preferences", "--json"]));
    assert_eq!(persisted["double_click_opens_editor"], false);
    assert_eq!(persisted["default_author"], "New author");
    assert_eq!(persisted["library_home"], root.to_string_lossy().as_ref());
    assert_eq!(
        json(&mut cli(root, &["variax", "preferences", "--json"]))["default_author"],
        ""
    );

    fs::write(
        root.join("variax-preferences.json"),
        br#"{"show_help_on_startup":false,"last_help_version":"0.1.0"}"#,
    )
    .unwrap();
    for family in ["variax", "podxt"] {
        let output = ok(&mut cli(root, &[family, "preferences"]));
        assert!(!output.contains("Show help on startup"));
        reject(
            &mut cli(root, &[family, "preferences", "--startup-help", "on"]),
            &format!("Usage: variax-workbench {family} preferences"),
        );
    }
    let variax_general = json(&mut cli(
        root,
        &["variax", "preferences", "--general", "--json"],
    ));
    assert_eq!(variax_general["show_help_on_startup"], false);
    assert_eq!(variax_general["double_click_opens_editor"], true);
    assert_eq!(variax_general["library_home"], Value::Null);

    let tone = root.join("new.l6t");
    ok(cli(root, &["podxt", "new-tone"]).arg(&tone));
    let parsed = variax_workbench::pod_preset::PodTone::parse(fs::read(&tone).unwrap()).unwrap();
    assert_eq!(
        parsed
            .metadata(variax_workbench::pod_preset::PodMetadata::Author)
            .unwrap()
            .as_deref(),
        Some("New author")
    );

    let script = root.join("windows.txt");
    fs::write(
        &script,
        format!(
            "open podxt \"{}\"\nwindow librarian\nwindow editor\nwindow hide-librarian\nquit\n",
            tone.display()
        ),
    )
    .unwrap();
    let output = ok(cli(root, &["session"]).arg(script));
    assert_eq!(output.matches("Tone Locker shown.").count(), 2);
    assert_eq!(output.matches("Tone Locker hidden.").count(), 1);
}

#[test]
fn editor_help_lists_local_family_topics_without_an_online_action() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let pod = ok(&mut cli(
        root,
        &["editor-help", "podxt", "--topic", "Tone Locker"],
    ));
    assert!(pod.contains("PODxt Live banks"));
    let guitar = ok(&mut cli(root, &["editor-help", "variax"]));
    assert!(guitar.contains("Tuning editor"));
    assert!(!guitar.contains("Tips"));
    let tuning = ok(&mut cli(
        root,
        &["editor-help", "variax", "--topic", "Tuning editor"],
    ));
    for expected in [
        "Alternate tuning card below the guitar",
        "choose a tuning from Presets",
        "Changing offsets or applying a preset preserves the Enable setting.",
        "Saved offsets stay inactive while Enable is off.",
        "Twelve-string controls set the shifted string's pitch, detune and mix on models that support them.",
    ] {
        assert!(
            tuning.contains(expected),
            "missing {expected:?} in {tuning}"
        );
    }
    let online = ok(&mut cli(
        root,
        &["editor-help", "podxt", "--topic", "Online"],
    ));
    assert_eq!(
        online.trim(),
        "Online\nCustomTone and online support are unavailable in this version. You can open downloaded tone and bundle files from your computer."
    );
    reject(
        &mut cli(root, &["editor-help", "variax", "--online"]),
        "Usage: variax-workbench editor-help variax|podxt [--topic TOPIC]",
    );
}
