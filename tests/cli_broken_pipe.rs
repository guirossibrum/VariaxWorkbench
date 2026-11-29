use std::{
    io,
    process::{Command, Stdio},
};

#[test]
fn offline_help_and_coverage_exit_quietly_on_closed_stdout() {
    for args in [&["device", "--help"][..], &["--help"], &["coverage"]] {
        assert_closed_stdout(args);
    }
}

#[test]
fn offline_json_exits_quietly_on_closed_stdout() {
    assert_closed_stdout(&["device", "download", "podxt", "--skip", "--json"]);
    assert_closed_stdout(&["diagnostics", "repository", "--json"]);
}

#[cfg(feature = "gui")]
#[test]
fn gui_metadata_exits_quietly_on_closed_stdout() {
    for flag in ["--version", "--help", "--log-default-level"] {
        assert_closed_stdout(&["gui", flag]);
    }
}

fn assert_closed_stdout(args: &[&str]) {
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let root = tempfile::tempdir().unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_variax-workbench"))
        .args(args)
        .env("VARIAX_WORKBENCH_DATA_DIR", root.path())
        .stdout(Stdio::from(writer))
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        result.stderr.is_empty(),
        "{args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}
