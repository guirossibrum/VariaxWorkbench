use crate::common;

use common::workbench_command;
use std::{fs, path::Path};

#[test]
fn helper_rejects_paths_outside_temporary_fixtures() {
    let outside = std::env::temp_dir()
        .parent()
        .unwrap()
        .join("outside-test-fixture");
    assert!(std::panic::catch_unwind(|| common::isolated_command("unused", outside)).is_err());
}

#[cfg(all(unix, debug_assertions))]
#[test]
fn spawned_cli_rejects_a_symlinked_documents_directory() {
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().join("data");
    let outside = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.join("test-home")).unwrap();
    symlink(outside.path(), root.join("test-home/Documents")).unwrap();
    let output = workbench_command!("variax-workbench", &root)
        .args(["diagnostics", "log-folder"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("resolved test output escapes fixture")
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[cfg(debug_assertions)]
#[test]
fn spawned_cli_rejects_a_later_data_directory_override() {
    let fixture = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let output = workbench_command!("variax-workbench", fixture.path())
        .env("VARIAX_WORKBENCH_DATA_DIR", outside.path())
        .args(["podxt", "preferences", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("resolved test output escapes fixture")
    );
}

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
    let command = || workbench_command!("variax-workbench", &root);

    let output = command()
        .args(["diagnostics", "log-folder"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let folder = root.join("test-home/Documents/Rig Check/log");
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
    assert!(!root.join("logs").exists());
}

#[test]
fn rig_check_practice_creates_its_report_and_log_in_the_shared_output_tree() {
    let fixture = tempfile::tempdir().unwrap();
    let state = fixture.path().join("app-data");
    let output = workbench_command!("rig-check", &state)
        .args(["--practice", "--text"])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let visible = state.join("test-home/Documents/Rig Check");
    let reported = String::from_utf8_lossy(&output.stdout);
    let report = reported
        .lines()
        .find_map(|line| line.strip_prefix("Working report: "))
        .map(Path::new)
        .expect("Practice prints its report path");
    assert_eq!(report.parent().unwrap(), visible.join("report"));
    assert!(report.is_file());
    assert_eq!(
        fs::read_dir(visible.join("log/rig-check")).unwrap().count(),
        1
    );
    assert!(!state.join("rig-check").exists());
}
