use crate::common;

use std::{fs, path::Path, process::Output};

use common::workbench_command;
use serde_json::Value;
use variax_workbench::session_log::{DEFAULT_LEVEL, Severity};

#[test]
fn disconnected_dialog_views_have_cli_navigation() {
    let temp = tempfile::tempdir().unwrap();
    for (argument, expected) in [
        ("pickups", "Pickup controls"),
        ("strings", "Strings:"),
        ("levels", "String Levels:"),
        ("tunings", "Alternate Tunings:"),
        ("close", "Dialog closed"),
    ] {
        assert!(success(cli(temp.path(), &["dialog-view", argument])).contains(expected));
    }
    assert!(
        !cli(temp.path(), &["dialog-view", "unknown"])
            .status
            .success()
    );
}

#[test]
fn simulated_level_dialog_uses_offline_frames_and_rejects_invalid_edits() {
    let temp = tempfile::tempdir().unwrap();
    let output = success(cli(
        temp.path(),
        &["simulate-levels", "--set", "0", "-6", "--cancel"],
    ));
    let lines: Vec<_> = output.lines().collect();
    assert!(lines[0].contains("Synthetic only"));
    assert_eq!(lines[1], "F0 00 01 0C 07 05 57 F7");
    assert!(lines[2].starts_with("F0 00 01 0C 07 05 54 "));
    assert!(lines[3].starts_with("F0 00 01 0C 07 05 54 "));
    assert_eq!(lines.len(), 4);
    let output = success(cli(temp.path(), &["simulate-levels", "--store"]));
    assert!(output.contains("F0 00 01 0C 07 05 56 F7"));
    assert!(
        !cli(
            temp.path(),
            &["simulate-levels", "--set", "6", "-6", "--store"]
        )
        .status
        .success()
    );
    assert!(
        !cli(temp.path(), &["simulate-levels", "--set", "0", "-6"])
            .status
            .success()
    );
}

#[test]
fn tuning_collection_cli_preserves_source_and_refuses_existing_destination() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let initial = cli(
        dir,
        &[
            "simulate-tunings",
            "--guitar",
            "0",
            "--copy",
            "--save-as",
            "source.dat",
            "--close",
        ],
    );
    assert!(initial.status.success(), "{initial:?}");
    let source = fs::read(dir.join("source.dat")).unwrap();
    let edit = cli(
        dir,
        &[
            "simulate-tunings",
            "--source",
            "source.dat",
            "--user",
            "0",
            "--begin-rename",
            "--rename",
            "Custom",
            "--save-as",
            "edited.dat",
            "--close",
        ],
    );
    assert!(edit.status.success(), "{edit:?}");
    assert!(String::from_utf8_lossy(&edit.stdout).contains("user\t0\tCustom"));
    assert_eq!(fs::read(dir.join("source.dat")).unwrap(), source);
    let collision = cli(
        dir,
        &[
            "simulate-tunings",
            "--source",
            "source.dat",
            "--save-as",
            "source.dat",
            "--close",
        ],
    );
    assert!(!collision.status.success());
    assert_eq!(fs::read(dir.join("source.dat")).unwrap(), source);
}

#[test]
fn simulated_tuning_lists_use_local_multiselect_and_checked_fake_release() {
    let temp = tempfile::tempdir().unwrap();
    let output = success(cli(
        temp.path(),
        &[
            "simulate-tunings",
            "--guitar",
            "1",
            "--toggle-guitar",
            "0",
            "--copy",
            "--user",
            "0",
            "--begin-rename",
            "--rename",
            "Custom",
            "--close",
        ],
    ));
    assert!(output.contains("Synthetic only; checked fake release completed."));
    assert!(output.contains("user\t0\tCustom"));
    assert!(output.contains("user\t1\tFixture B"));
    assert!(output.contains("F0 00 01 0C 07 05 1B 01 F7"));
    assert!(output.contains("F0 00 01 0C 07 05 1B 02 F7"));
    assert!(!output.contains("F0 00 01 0C 07 05 3D"));
    let range = success(cli(
        temp.path(),
        &[
            "simulate-tunings",
            "--guitar",
            "0",
            "--range-guitar",
            "1",
            "--copy",
            "--close",
        ],
    ));
    assert!(range.contains("user\t0\tFixture A"));
    assert!(range.contains("user\t1\tFixture B"));
    let deleted = success(cli(
        temp.path(),
        &[
            "simulate-tunings",
            "--guitar",
            "0",
            "--copy",
            "--user",
            "0",
            "--delete",
            "--confirm",
            "--close",
        ],
    ));
    assert!(!deleted.contains("user\t0\t"));
    assert!(
        !cli(
            temp.path(),
            &[
                "simulate-tunings",
                "--guitar",
                "0",
                "--copy",
                "--user",
                "0",
                "--delete",
                "--close"
            ]
        )
        .status
        .success()
    );
    assert!(
        !cli(
            temp.path(),
            &["simulate-tunings", "--guitar", "0", "--copy"]
        )
        .status
        .success()
    );
    assert!(
        !cli(temp.path(), &["simulate-tunings", "--user", "9", "--close"])
            .status
            .success()
    );
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    workbench_command!("variax-workbench", dir.join("app-data"))
        .current_dir(dir)
        .arg("workbench-hd")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn device_info_without_a_route_reports_unavailable_without_scanning() {
    let dir = tempfile::tempdir().unwrap();
    let output = success(cli(dir.path(), &["device-info"]));
    assert_eq!(
        output,
        "Device: Unavailable\nVersion: Unavailable\nInterface: Unavailable\n"
    );
    assert!(!cli(dir.path(), &["device-info", "extra"]).status.success());
}

fn chunk(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut chunk = tag.to_vec();
    chunk.extend((bytes.len() as u32).to_be_bytes());
    chunk.extend_from_slice(bytes);
    if !bytes.len().is_multiple_of(2) {
        chunk.push(0);
    }
    chunk
}

fn container(tag: &[u8; 4], kind: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = kind.to_vec();
    data.extend(children.iter().flatten());
    chunk(tag, &data)
}

fn record(index: u32, type_tag: u32, bits: u32) -> Vec<u8> {
    let payload: Vec<_> = [index, type_tag, bits]
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect();
    chunk(b"PARM", &payload)
}

fn fixture(dir: &Path) -> Vec<u8> {
    let original = container(
        b"FORM",
        b"WB2P",
        &[
            chunk(b"PINF", &[0, 0, 0, 4, 1, 2, 3, 4, 5, 6, 7, 8]),
            container(
                b"LIST",
                b"PRST",
                &[
                    container(
                        b"LIST",
                        b"BODY",
                        &[record(5, 1, 0.5_f32.to_bits()), record(6, 0, 1)],
                    ),
                    container(b"LIST", b"SYST", &[record(0, 0, 0x12345678)]),
                ],
            ),
            container(b"LIST", b"META", &[chunk(b"INAM", b"Private name\0")]),
            // Match the size accepted by the desktop WB2P preview.
            chunk(b"JUNK", &vec![0; 1024 * 1024]),
        ],
    );
    fs::write(dir.join("private.whd"), &original).unwrap();
    original
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn session_logs(dir: &Path) -> Vec<String> {
    dir.join("app-data/test-home/Documents/Variax Workbench/log")
        .read_dir()
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .map(|entry| fs::read_to_string(entry.path()).unwrap())
        .collect()
}

#[test]
fn registered_cli_runs_ordered_edits_and_history_without_writing_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let original = fixture(dir);
    let help = success(cli(dir, &["--help"]));
    for flag in [
        "--slot",
        "--set",
        "--undo",
        "--redo",
        "--revert-to-original",
        "--save-as OUTPUT",
    ] {
        assert!(help.contains(flag), "{help}");
    }

    let output = success(cli(
        dir,
        &[
            "edit",
            "private.whd",
            "--set",
            "BODY",
            "5",
            "float",
            "0.25",
            "--set",
            "BODY",
            "6",
            "uint",
            "0x0",
            "--undo",
            "--redo",
            "--undo",
        ],
    ));
    assert_eq!(
        output,
        "BODY\t5\t1\t0x3e800000\nBODY\t6\t0\t0x00000001\nSYST\t0\t0\t0x12345678\n"
    );
    let output = success(cli(
        dir,
        &[
            "edit",
            "private.whd",
            "--set",
            "BODY",
            "5",
            "float",
            "0.25",
            "--revert-to-original",
        ],
    ));
    assert!(output.contains("BODY\t5\t1\t0x3f000000"));
    let output = success(cli(
        dir,
        &[
            "edit",
            "private.whd",
            "--set",
            "BODY",
            "5",
            "float",
            "0.25",
            "--revert-to-original",
            "--undo",
        ],
    ));
    assert!(output.contains("BODY\t5\t1\t0x3e800000"));
    assert_eq!(fs::read(dir.join("private.whd")).unwrap(), original);
}

#[test]
fn cli_logs_only_the_typed_address_and_disposition() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let original = fixture(dir);
    success(cli(
        dir,
        &[
            "edit",
            "private.whd",
            "--undo",
            "--set",
            "BODY",
            "5",
            "float",
            "0.123456",
            "--undo",
            "--redo",
            "--revert-to-original",
        ],
    ));
    let output = cli(
        dir,
        &[
            "edit",
            "private.whd",
            "--set",
            "BODY",
            "5",
            "uint",
            "987654",
        ],
    );
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("unexpected type"));
    assert_eq!(fs::read(dir.join("private.whd")).unwrap(), original);

    let logs = session_logs(dir);
    let log = logs.join("");
    for private in [
        "private.whd",
        "Private name",
        "0.123456",
        "987654",
        "12345678",
        "--set",
    ] {
        assert!(!log.contains(private), "{log}");
    }
    let rows: Vec<Value> = logs
        .iter()
        .flat_map(|log| log.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        rows.iter()
            .any(|row| row["endpoint"] == "workbench_hd" && row["success"] == false)
    );
    if DEFAULT_LEVEL <= Severity::Warn {
        assert!(
            rows.iter().any(|row| row["severity"] == "WARN"
                && row["disposition"] == "failed"
                && row["action"]["intent"] == "set_parameter"
                && row["action"]["group"] == "BODY"
                && row["action"]["index"] == 5),
            "{log}"
        );
    }
    if DEFAULT_LEVEL == Severity::Trace {
        for (intent, disposition) in [
            ("undo", "no_op"),
            ("set_parameter", "applied"),
            ("undo", "applied"),
            ("redo", "applied"),
            ("revert_to_original", "applied"),
        ] {
            assert!(
                rows.iter()
                    .any(|row| row["action"]["kind"] == "workbench_hd_editor"
                        && row["action"]["intent"] == intent
                        && row["disposition"] == disposition),
                "{log}"
            );
        }
    }
}

#[test]
fn bank_selection_retains_each_presets_draft_and_history() {
    use variax_workbench::workbench_hd_bank_bundle::{Wb2Bank, Wb2PresetRecord};

    let dir = tempfile::tempdir().unwrap();
    let original = fixture(dir.path());
    let bank = Wb2Bank::new(
        &[0; 12],
        std::array::from_fn(|_| Wb2PresetRecord::parse(&original).unwrap()),
    )
    .unwrap()
    .to_bytes()
    .unwrap();
    fs::write(dir.path().join("fixture.bnk"), &bank).unwrap();

    let output = success(cli(
        dir.path(),
        &[
            "edit",
            "fixture.bnk",
            "--set",
            "BODY",
            "5",
            "float",
            "0.25",
            "--slot",
            "0",
            "1",
            "--set",
            "BODY",
            "5",
            "float",
            "0.75",
            "--slot",
            "0",
            "0",
            "--undo",
            "--redo",
        ],
    ));
    assert!(output.contains("BODY\t5\t1\t0x3e800000"));
    assert_eq!(fs::read(dir.path().join("fixture.bnk")).unwrap(), bank);

    let missing = cli(dir.path(), &["edit", "fixture.bnk", "--slot", "1", "0"]);
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("outside the loaded file"));
}

fn synthetic_bundle() -> (Vec<u8>, [[Vec<u8>; 5]; 12]) {
    use variax_workbench::workbench_hd_bank_bundle::{Wb2Bank, Wb2Bundle, Wb2PresetRecord};

    let named = |name: &str| {
        container(
            b"FORM",
            b"WB2P",
            &[
                chunk(b"PINF", &[0, 0, 0, 4, 1, 2, 3, 4, 5, 6, 7, 8]),
                container(
                    b"LIST",
                    b"PRST",
                    &[container(
                        b"LIST",
                        b"BODY",
                        &[record(5, 1, 0.5_f32.to_bits())],
                    )],
                ),
                container(
                    b"LIST",
                    b"META",
                    &[chunk(b"INAM", format!("{name}\0").as_bytes())],
                ),
                chunk(b"JUNK", b"odd"),
            ],
        )
    };
    let presets: [[_; 5]; 12] =
        std::array::from_fn(|bank| std::array::from_fn(|slot| named(&format!("{bank}:{slot}"))));
    let head = [0x2f; 13];
    let banks = std::array::from_fn(|bank| {
        Wb2Bank::new(
            &head,
            std::array::from_fn(|slot| Wb2PresetRecord::parse(&presets[bank][slot]).unwrap()),
        )
        .unwrap()
    });
    let bundle = Wb2Bundle::new(&head, banks).unwrap().to_bytes().unwrap();
    (bundle, presets)
}

#[test]
fn cli_save_as_publishes_retained_edits_and_preserves_other_bundle_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let (bundle, presets) = synthetic_bundle();
    fs::write(dir.join("private.bun"), &bundle).unwrap();
    let args = [
        "edit",
        "private.bun",
        "--slot",
        "11",
        "4",
        "--set",
        "BODY",
        "5",
        "float",
        "0.25",
        "--slot",
        "0",
        "1",
        "--set",
        "BODY",
        "5",
        "float",
        "0.75",
        "--undo",
        "--save-as",
        "saved.bun",
    ];
    success(cli(dir, &args));
    let target = &presets[11][4];
    let absolute = bundle
        .windows(target.len())
        .position(|span| span == target)
        .unwrap();
    let relative = target
        .windows(4)
        .position(|span| span == 0.5_f32.to_bits().to_be_bytes())
        .unwrap();
    let mut expected = bundle.clone();
    expected[absolute + relative..absolute + relative + 4]
        .copy_from_slice(&0.25_f32.to_bits().to_be_bytes());
    assert_eq!(fs::read(dir.join("saved.bun")).unwrap(), expected);
    assert!(!cli(dir, &args).status.success());
    assert_eq!(fs::read(dir.join("saved.bun")).unwrap(), expected);
    assert_eq!(fs::read(dir.join("private.bun")).unwrap(), bundle);
    let log = session_logs(dir).join("");
    assert!(!log.contains("private.bun") && !log.contains("saved.bun"));
    let rows: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    if DEFAULT_LEVEL == Severity::Trace {
        for disposition in ["applied", "failed"] {
            assert!(
                rows.iter()
                    .any(|row| row["action"]["id"] == "save_wb2_bundle_as"
                        && row["action"]["input"] == "cli"
                        && row["disposition"] == disposition)
            );
        }
    }
    assert!(
        rows.iter()
            .any(|row| row["category"] == "operation_finished"
                && row["endpoint"] == "workbench_hd"
                && row["severity"] == "ERROR"
                && row["success"] == false)
    );
}

#[test]
fn librarian_cli_keeps_selection_clipboard_history_and_lossless_draft_saves() {
    use variax_workbench::workbench_hd_bank_bundle::Wb2Bundle;

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let (bundle, presets) = synthetic_bundle();
    fs::write(dir.join("private.bun"), &bundle).unwrap();

    let help = success(cli(dir, &["edit", "--help"]));
    for flag in [
        "--slot BANK SLOT",
        "--select-all",
        "--copy",
        "--paste",
        "--list",
    ] {
        assert!(help.contains(flag), "{help}");
    }

    let selected = success(cli(
        dir,
        &[
            "edit",
            "private.bun",
            "--slot",
            "11",
            "4",
            "--select-all",
            "--list",
        ],
    ));
    let rows: Vec<_> = selected.lines().skip(1).collect();
    assert_eq!(rows.len(), 60);
    for (index, row) in rows.iter().enumerate() {
        let bank = index / 5;
        let slot = index % 5;
        assert_eq!(
            *row,
            format!(
                "{bank}\t{slot}\ttrue\t{}\tfalse\tfalse\t\"{bank}:{slot}\"",
                index == 59
            )
        );
    }
    // Preserve the selection evidence before later CLI sessions prune it.
    let selection_logs = session_logs(dir);

    let mut paste = vec![
        "edit",
        "private.bun",
        "--slot",
        "11",
        "4",
        "--set",
        "BODY",
        "5",
        "float",
        "0.25",
        "--copy",
        "--set",
        "BODY",
        "5",
        "float",
        "0.75",
        "--slot",
        "0",
        "1",
        "--set",
        "BODY",
        "5",
        "float",
        "1.25",
        "--paste",
    ];
    let print = |suffix: &[&str]| {
        let mut command = paste.clone();
        command.extend_from_slice(suffix);
        success(cli(dir, &command))
    };
    assert!(print(&[]).contains("BODY\t5\t1\t0x3e800000"));
    assert!(print(&["--undo"]).contains("BODY\t5\t1\t0x3fa00000"));
    assert!(print(&["--undo", "--redo"]).contains("BODY\t5\t1\t0x3e800000"));
    assert!(print(&["--revert-to-original"]).contains("BODY\t5\t1\t0x3f000000"));
    assert!(print(&["--list"]).contains("0\t1\ttrue\ttrue\ttrue\ttrue\t\"11:4\""));
    paste.extend(["--save-as", "pasted.bun"]);
    success(cli(dir, &paste));
    let saved = fs::read(dir.join("pasted.bun")).unwrap();
    let saved = Wb2Bundle::parse(&saved).unwrap();
    let mut expected_copy = presets[11][4].clone();
    let value = expected_copy
        .windows(4)
        .position(|bytes| bytes == 0.5_f32.to_be_bytes())
        .unwrap();
    expected_copy[value..value + 4].copy_from_slice(&0.25_f32.to_be_bytes());
    let mut expected_source = expected_copy.clone();
    expected_source[value..value + 4].copy_from_slice(&0.75_f32.to_be_bytes());
    for (bank, presets) in presets.iter().enumerate() {
        for (slot, original) in presets.iter().enumerate() {
            let expected = match (bank, slot) {
                (0, 1) => &expected_copy,
                (11, 4) => &expected_source,
                _ => original,
            };
            assert_eq!(saved.banks()[bank].presets()[slot].as_bytes(), expected);
        }
    }
    assert_eq!(fs::read(dir.join("private.bun")).unwrap(), bundle);
    let log = selection_logs
        .into_iter()
        .chain(session_logs(dir))
        .collect::<String>();
    assert!(!log.contains("private.bun") && !log.contains("pasted.bun") && !log.contains("11:4"));
    let rows: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(rows.iter().all(|row| row["category"] != "transport"));
    if DEFAULT_LEVEL == Severity::Trace {
        let has_applied = |intent, check: fn(&Value) -> bool| {
            rows.iter().any(|row| {
                row["action"]["intent"] == intent
                    && row["disposition"] == "applied"
                    && check(&row["action"])
            })
        };
        assert!(has_applied("select_all", |_| true));
        assert!(has_applied("copy_presets", |action| action["count"] == 1));
        assert!(has_applied("paste_presets", |action| {
            action["count"] == 1
                && action["start"]["bank_index"] == 0
                && action["start"]["slot_index"] == 1
        }));
    }
}

#[test]
fn librarian_requires_a_copy_and_a_complete_destination_range() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let (bundle, _) = synthetic_bundle();
    fs::write(dir.join("fixture.bun"), &bundle).unwrap();

    let missing = cli(dir, &["edit", "fixture.bun", "--paste"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("before pasting"));
    let overflow = cli(
        dir,
        &[
            "edit",
            "fixture.bun",
            "--select-all",
            "--copy",
            "--slot",
            "0",
            "1",
            "--paste",
            "--save-as",
            "overflow.bun",
        ],
    );
    assert!(!overflow.status.success());
    assert!(String::from_utf8_lossy(&overflow.stderr).contains("do not fit"));
    assert!(!dir.join("overflow.bun").exists());
    // Both failed paste sessions precede two successful sessions below.
    let mut logs = session_logs(dir);

    let no_op = success(cli(
        dir,
        &[
            "edit",
            "fixture.bun",
            "--select-all",
            "--copy",
            "--paste",
            "--list",
        ],
    ));
    for row in no_op.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields[2], "true");
        assert_eq!(&fields[4..6], &["false", "false"]);
    }

    let restored = success(cli(
        dir,
        &[
            "edit",
            "fixture.bun",
            "--slot",
            "11",
            "4",
            "--set",
            "BODY",
            "5",
            "float",
            "0.25",
            "--select-all",
            "--copy",
            "--revert-to-original",
            "--slot",
            "0",
            "0",
            "--paste",
            "--slot",
            "11",
            "4",
        ],
    ));
    assert!(restored.contains("BODY\t5\t1\t0x3e800000"));
    assert_eq!(fs::read(dir.join("fixture.bun")).unwrap(), bundle);
    logs.extend(session_logs(dir));
    assert!(
        logs.iter()
            .flat_map(|log| log.lines())
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .all(|row| row["category"] != "transport")
    );
    if DEFAULT_LEVEL <= Severity::Warn {
        let count = logs
            .iter()
            .flat_map(|log| log.lines())
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|row| {
                row["action"]["intent"] == "paste_presets"
                    && row["severity"] == "WARN"
                    && row["disposition"] == "failed"
            })
            .count();
        assert_eq!(count, 2);
    }
}

#[test]
fn librarian_save_refuses_a_copy_larger_than_the_open_limit() {
    use variax_workbench::workbench_hd_bank_bundle::{Wb2Bank, Wb2PresetRecord};

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let (_, presets) = synthetic_bundle();
    let large = container(
        b"FORM",
        b"WB2P",
        &[
            chunk(b"PINF", &[0, 0, 0, 4, 1, 2, 3, 4, 5, 6, 7, 8]),
            container(b"LIST", b"PRST", &[]),
            chunk(b"JUNK", &vec![0; 4 * 1024 * 1024]),
        ],
    );
    let bank = Wb2Bank::new(
        &[0; 12],
        std::array::from_fn(|slot| {
            Wb2PresetRecord::parse(if slot == 0 { &large } else { &presets[0][slot] }).unwrap()
        }),
    )
    .unwrap()
    .to_bytes()
    .unwrap();
    fs::write(dir.join("fixture.bnk"), &bank).unwrap();

    let output = cli(
        dir,
        &[
            "edit",
            "fixture.bnk",
            "--copy",
            "--slot",
            "0",
            "1",
            "--paste",
            "--slot",
            "0",
            "2",
            "--paste",
            "--slot",
            "0",
            "3",
            "--paste",
            "--save-as",
            "too-large.bnk",
        ],
    );
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("offline file size limit"));
    assert!(!dir.join("too-large.bnk").exists());
    assert_eq!(fs::read(dir.join("fixture.bnk")).unwrap(), bank);
}

#[test]
fn pitch_fx_simulation_uses_typed_controls_and_separate_sends() {
    let temp = tempfile::tempdir().unwrap();
    let output = cli(
        temp.path(),
        &[
            "simulate-pitch-fx",
            "--cents",
            "0",
            "-20",
            "--octave",
            "0",
            "on",
            "--mix-lock",
            "on",
            "--mix",
            "1",
            "50",
            "--preset",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
            "0",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("synthetic Pitch"), "{text}");
    assert!(text.contains("synthetic Mix"), "{text}");
    assert!(
        text.contains("string 0: +12=false cents=0 mix=0%"),
        "{text}"
    );
    let bad = cli(
        temp.path(),
        &["simulate-pitch-fx", "--cents", "0", "2147483647"],
    );
    assert!(!bad.status.success());
}

#[test]
fn upload_commands_require_confirmation_and_refuse_native_route() {
    let temp = tempfile::tempdir().unwrap();
    for command in ["write-to-slot", "upload-all"] {
        let missing = cli(temp.path(), &[command]);
        assert!(!missing.status.success());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("--confirm"));
        let confirmed = cli(temp.path(), &[command, "--confirm"]);
        assert!(!confirmed.status.success());
        assert!(
            String::from_utf8_lossy(&confirmed.stderr).contains("unavailable on native routes")
        );
    }
    let edit = cli(temp.path(), &["send-to-guitar"]);
    assert!(!edit.status.success());
    assert!(String::from_utf8_lossy(&edit.stderr).contains("unavailable on native routes"));
}

#[test]
fn backup_command_is_listed_and_records_blocked_native_admission() {
    let temp = tempfile::tempdir().unwrap();
    let help = cli(temp.path(), &["--help"]);
    assert!(help.status.success(), "{help:?}");
    assert!(String::from_utf8_lossy(&help.stdout).contains("backup"));

    let output = cli(temp.path(), &["backup"]);
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("unavailable until a verified native download route exists (#560)")
    );

    let logs = session_logs(temp.path());
    let rows: Vec<Value> = logs
        .iter()
        .flat_map(|log| log.lines())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        rows.iter().any(|row| {
            row["category"] == "device_check_aux"
                && row["action"] == "workbench_hd_backup"
                && row["phase"] == "worker_admission"
                && row["disposition"] == "blocked"
        }),
        "{rows:#?}"
    );
}
