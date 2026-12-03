mod common;

use std::{fs, path::Path, process::Output};

use common::workbench_command;
use serde_json::Value;
use variax_workbench::session_log::{DEFAULT_LEVEL, Severity};

fn cli(dir: &Path, args: &[&str]) -> Output {
    workbench_command!("variax-workbench", dir.join("app-data"))
        .current_dir(dir)
        .arg("workbench-hd")
        .args(args)
        .output()
        .unwrap()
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
    dir.join("app-data/test-home/Documents/Rig Check/log")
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

#[test]
fn cli_save_as_publishes_retained_edits_and_preserves_other_bundle_bytes() {
    use variax_workbench::workbench_hd_bank_bundle::{Wb2Bank, Wb2Bundle, Wb2PresetRecord};

    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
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
