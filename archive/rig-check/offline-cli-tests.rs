use super::{cli, failure, success};
use crate::common::workbench_command;
use std::{
    ffi::OsStr,
    fs,
    io::Write,
    path::Path,
    process::{Output, Stdio},
    time::{Duration, UNIX_EPOCH},
};
use variax_workbench::rig_check::{record, report};

fn run<I, S>(args: I, input: &str) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let data = tempfile::tempdir().unwrap();
    let mut child = workbench_command!("variax-workbench", data.path())
        .arg("rig-check")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn practice(path: &Path, input: &str) -> Output {
    run(["practice".as_ref(), path.as_os_str()], input)
}

fn stopped(output: Output) -> String {
    assert_eq!(output.status.code(), Some(130), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn rig_check_help_and_command_boundary() {
    assert!(success(cli(["--help"])).contains("rig-check --help"));
    let help = success(cli(["rig-check", "--help"]));
    for command in [
        "practice",
        "run",
        "continue",
        "report-show",
        "report-last",
        "report-copy",
    ] {
        assert!(help.contains(&format!("rig-check {command}")));
        assert!(
            success(cli(["rig-check", command, "--help"]))
                .contains(&format!("rig-check {command}"))
        );
    }
    assert!(help.contains("run skipped"));
    assert!(help.contains("exact typed confirmation"));
    failure(cli(["rig-check", "run", "--accept"]), "Usage:");
    failure(cli(["rig-check", "continue", "--accept"]), "Usage:");
    for args in [
        ["rig-check", "real"],
        ["rig-check", "resume"],
        ["rig-check", "practice"],
        ["rig-check", "continue"],
    ] {
        failure(cli(args), "rig-check practice NEW_REPORT.txt");
    }
    failure(
        cli(["rig-check", "practice", "--real"]),
        "rig-check practice NEW_REPORT.txt",
    );
}

#[test]
fn practice_recovers_a_skipped_result_and_returns_to_the_pending_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("practice.txt");
    let output = stopped(practice(&path, "accept\ns\nb\nrun skipped\no\nr\nc\nq\n"));
    assert!(output.contains("Reviewing step 0.1 · current step 0.2"));
    assert!(output.contains("Recover step 0.1?"));
    assert!(
        output
            .split_once("Computer and operating system — PASSED")
            .unwrap()
            .1
            .contains("=== Step 0.2:")
    );
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(
        success(cli([
            "rig-check".as_ref(),
            "report-show".as_ref(),
            path.as_os_str()
        ])),
        text
    );
    assert!(text.contains(&format!("Mode: {}", record::Mode::Practice.label())));
    assert!(text.contains("You stopped the run at step 0.2."));
    let (results, attempts) = text.split_once("EARLIER ATTEMPTS").unwrap();
    assert!(results.contains("[0.1] Computer and operating system — PASSED"));
    assert!(results.contains("Messages: 0 · Retries: 0 · Missing bytes in retried replies: 0"));
    assert!(attempts.contains("[0.1] Computer and operating system — SKIPPED (by you)"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn practice_can_cancel_start_or_keep_a_check_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("practice.txt");
    for input in ["decline\n", ""] {
        let result = practice(&path, input);
        assert_eq!(result.status.code(), Some(3), "{result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("The start notice was not accepted.")
        );
        let output = String::from_utf8(result.stdout).unwrap();
        assert!(!output.contains("=== Step"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    let output = stopped(practice(&path, "accept\ns\nb\nrun skipped\no\n\nq\n"));
    assert!(output.contains("Recover step 0.1?"));
    assert!(!output.contains("Computer and operating system — PASSED"));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("SKIPPED (by you)"));
    assert!(!text.contains("EARLIER ATTEMPTS"));
    failure(practice(&path, ""), "already exists");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}

#[test]
fn previous_reports_can_be_reviewed_and_copied_without_a_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("practice.txt");
    let latest = dir.path().join("real.txt");
    let invalid = dir.path().join("unrelated.txt");
    let copy = dir.path().join("copy.txt");
    let script = |name: &'static str| [OsStr::new(name), latest.as_os_str()];
    let last = || run(["report-last".as_ref(), dir.path().as_os_str()], "");
    failure(last(), "No valid Rig Check report");
    for (index, (path, mode)) in [
        (&old, record::Mode::Practice),
        (&latest, record::Mode::Real),
    ]
    .into_iter()
    .enumerate()
    {
        let time = "2026-11-28 12:34:56 UTC";
        let mut record = record::RunRecord::new(mode, time.into());
        record.finished = true;
        let text = report::render_plain(&record, time);
        fs::write(path, text).unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1_765_000_000 + 10 * index as u64))
            .unwrap();
    }
    fs::write(&invalid, "plain text").unwrap();
    failure(
        run(["continue".as_ref(), invalid.as_os_str()], ""),
        "No complete Rig Check report",
    );
    failure(
        run(["continue".as_ref(), latest.as_os_str()], ""),
        "companion checkpoint is missing or invalid",
    );
    let text = fs::read_to_string(&latest).unwrap();
    assert_eq!(success(last()), text);
    assert_eq!(success(run(script("report-show"), "")), text);

    assert!(stopped(run(script("report-copy"), "\n")).contains("file path, Enter to skip"));
    stopped(run(script("report-copy"), ""));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    let copy_args = ["report-copy".as_ref(), latest.as_os_str(), copy.as_os_str()];
    success(run(copy_args, ""));
    assert_eq!(fs::read_to_string(&copy).unwrap(), text);
    failure(run(copy_args, ""), "copy.txt");
    failure(
        run(
            [
                "report-copy".as_ref(),
                latest.as_os_str(),
                latest.as_os_str(),
            ],
            "",
        ),
        "real.txt",
    );
    failure(
        run(["report-show".as_ref(), invalid.as_os_str()], ""),
        "No complete Rig Check report",
    );
    failure(
        run(
            [
                "report-copy".as_ref(),
                invalid.as_os_str(),
                copy.as_os_str(),
            ],
            "",
        ),
        "No complete Rig Check report",
    );
    assert_eq!(fs::read_to_string(&copy).unwrap(), text);
    assert_eq!(fs::read_to_string(&latest).unwrap(), text);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4);
}
