mod common;

use common::workbench_command;
use std::{fs, path::Path};

#[test]
fn cargo_binary_launches_use_the_isolated_command_helper() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    check_binary_references(&tests, &tests.join("common/mod.rs"));
}

fn check_binary_references(directory: &Path, helper: &Path) {
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            check_binary_references(&path, helper);
        } else if kind.is_file()
            && path.extension().is_some_and(|ext| ext == "rs")
            && path != helper
        {
            let source = fs::read_to_string(&path).unwrap();
            assert!(
                !source.contains(concat!("CARGO_BIN_", "EXE_")),
                "{} must launch Cargo-built binaries with workbench_command!",
                path.display()
            );
        }
    }
}

#[test]
fn spawned_cli_resolves_and_writes_logs_inside_the_fixture() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("app-data");
    let fallback_home = fixture.path().join("fallback-home");
    let command = || {
        let command = workbench_command!("variax-workbench", &root);
        // Also redirect the final HOME fallback on Linux. A path resolution
        // regression in this test must land somewhere inside the fixture.
        #[cfg(not(target_os = "macos"))]
        let command = {
            let mut command = command;
            command.env("HOME", &fallback_home);
            command
        };
        command
    };

    let output = command()
        .args(["diagnostics", "log-folder"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let folder = root.join("logs");
    let reported = std::str::from_utf8(&output.stdout).unwrap().trim_end();
    assert_eq!(Path::new(reported), folder);
    assert!(!folder.exists());

    let output = command()
        .args(["device", "download", "podxt", "--skip", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    assert!(!root.join("platform-data").exists());
    assert!(!fallback_home.exists());
}
