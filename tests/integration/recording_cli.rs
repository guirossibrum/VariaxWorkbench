use crate::common;

use common::workbench_command;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

use serde_json::Value;
use variax_workbench::recording::{FEED_FRAMES, aiff, parse_wav, sidecar_path, write_wav};

const SYNTHETIC_TAKE: &str = "route 2\nclock 44100\ninput synthetic\nstart\nfeed\nstop\n";

fn cli(root: &Path, args: &[&str]) -> Command {
    let mut command = workbench_command!("variax-workbench", root.join("app-data"));
    command.args(args);
    command
}

fn session(directory: &Path, script: &str) -> Output {
    let mut child = cli(directory, &["recording", "session"])
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).unwrap()
}

fn sidecar(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(sidecar_path(path).unwrap()).unwrap()).unwrap()
}

#[test]
fn synthetic_capture_saves_stereo_wav_and_offline_provenance() {
    let dir = tempfile::tempdir().unwrap();
    let output = session(
        dir.path(),
        &format!("{SYNTHETIC_TAKE}save wav synthetic take.wav\nquit\n"),
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("Offline synthetic recording armed"));
    assert!(stdout(&output).contains("Left peak 1000  Right peak 2000"));

    let path = dir.path().join("synthetic take.wav");
    let wav = parse_wav(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(wav.sample_rate_hz, 44_100);
    assert_eq!(
        wav.data,
        [0xe8, 0x03, 0x30, 0xf8].repeat(FEED_FRAMES as usize)
    );
    let json = sidecar(&path);
    assert_eq!(json["input"], "synthetic");
    assert_eq!(json["frames"], FEED_FRAMES);
    assert_eq!(json["mode_number"], 2);
    assert_eq!(json["device_recording"], false);
    assert_eq!(json["device_opened"], false);
    assert_eq!(json["outbound_bytes"], 0);
}

#[test]
fn wav_capture_preserves_source_pcm_and_labels_file_input() {
    let dir = tempfile::tempdir().unwrap();
    let pcm = [1, 0, 2, 0, 3, 0, 4, 0];
    let source = write_wav(48_000, &pcm).unwrap();
    let input = dir.path().join("source tone.wav");
    fs::write(&input, &source).unwrap();
    let output = session(
        dir.path(),
        "route 1\nclock 48000\nload source tone.wav\nstart\nfeed\nstop\nsave wav take.wav\nquit\n",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let path = dir.path().join("take.wav");
    assert_eq!(fs::read(&path).unwrap(), source);
    assert_eq!(fs::read(input).unwrap(), source);
    let json = sidecar(&path);
    assert_eq!(json["input"], "file");
    assert_eq!(json["file_label"], "source tone.wav");
    assert_eq!(json["sample_rate_hz"], 48_000);
    assert_eq!(json["frames"], 2);
}

#[test]
fn rational_synthetic_take_refuses_wav_and_saves_exact_clock_aiff() {
    let dir = tempfile::tempdir().unwrap();
    let output = session(
        dir.path(),
        "route 3\nclock podxt\ninput synthetic\nstart\nfeed\nstop\nsave wav wrong.wav\nsave aiff exact.aiff\nquit\n",
    );
    assert!(!output.status.success());
    assert!(stderr(&output).contains("PCM WAV cannot store the source clock 78125/2"));
    assert!(!dir.path().join("wrong.wav").exists());
    let path = dir.path().join("exact.aiff");
    let pcm = aiff::decode(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(pcm.len(), FEED_FRAMES as usize * 6);
    let json = sidecar(&path);
    assert_eq!(json["input"], "synthetic");
    assert_eq!(json["device_recording"], false);
    assert_eq!(json["source_clock"]["numerator"], 78_125);
    assert_eq!(json["source_clock"]["denominator"], 2);
    assert_eq!(json["resampled"], false);
}

#[test]
fn collision_preserves_both_existing_paths_and_take_can_be_saved_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let audio_collision = dir.path().join("existing.wav");
    let sidecar_collision = dir.path().join("with-sidecar.wav.recording.json");
    fs::write(&audio_collision, b"old audio").unwrap();
    fs::write(&sidecar_collision, b"old sidecar").unwrap();

    let output = session(
        dir.path(),
        &format!(
            "{SYNTHETIC_TAKE}save wav existing.wav\nsave wav with-sidecar.wav\nquit\nsave wav retry.wav\nquit\n"
        ),
    );
    assert!(!output.status.success());
    assert_eq!(stderr(&output).matches("does not overwrite").count(), 2);
    assert!(stderr(&output).contains("Unsaved offline take"));
    assert_eq!(fs::read(&audio_collision).unwrap(), b"old audio");
    assert_eq!(fs::read(sidecar_collision).unwrap(), b"old sidecar");
    assert!(!sidecar_path(&audio_collision).unwrap().exists());
    assert!(!dir.path().join("with-sidecar.wav").exists());
    assert_eq!(
        sidecar(&dir.path().join("retry.wav"))["frames"],
        FEED_FRAMES
    );
}

#[test]
fn cancel_requires_confirmation_and_creates_no_files() {
    let dir = tempfile::tempdir().unwrap();
    let output = session(
        dir.path(),
        "route 4\nclock 44100\ninput synthetic\nstart\nfeed\ncancel\nquit\ncancel --confirm-discard\nquit\n",
    );
    assert!(!output.status.success());
    assert!(stderr(&output).contains("Use 'cancel --confirm-discard'"));
    assert!(stderr(&output).contains("Unsaved offline take"));
    assert!(stdout(&output).contains("The in-memory take was discarded"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

    let output = session(
        dir.path(),
        &format!("{SYNTHETIC_TAKE}quit --confirm-discard\n"),
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn close_keeps_take_and_quit_refuses_unsaved_audio() {
    let dir = tempfile::tempdir().unwrap();
    let output = session(
        dir.path(),
        &format!("{SYNTHETIC_TAKE}close\nquit\nopen\nsave wav retained.wav\nquit\n"),
    );
    assert!(!output.status.success());
    assert!(stderr(&output).contains("Unsaved offline take"));
    assert_eq!(
        sidecar(&dir.path().join("retained.wav"))["frames"],
        FEED_FRAMES
    );
}

#[test]
fn eof_with_even_an_empty_armed_take_fails_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let output = session(dir.path(), "route 1\nclock 44100\ninput synthetic\nstart\n");
    assert!(!output.status.success());
    assert!(stderr(&output).contains("End of input with an unsaved offline take"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn help_and_inventory_point_to_the_session_and_plan_reports_stay_offline() {
    let dir = tempfile::tempdir().unwrap();
    let help = cli(dir.path(), &["recording", "--help"]).output().unwrap();
    assert!(help.status.success());
    assert!(stdout(&help).contains("variax-workbench recording session"));
    assert!(stdout(&help).contains("save wav|aiff NEW_PATH"));

    let coverage = cli(dir.path(), &["coverage"]).output().unwrap();
    assert!(coverage.status.success());
    let rows: Vec<_> = stdout(&coverage)
        .lines()
        .filter(|line| line.contains("`RecordingAction::") || line.contains("`RecordingFormat::"))
        .collect();
    assert_eq!(rows.len(), 16);
    assert!(rows.iter().all(|row| row.contains("`recording session`")));

    let plan = session(dir.path(), "route 3\nplan\nstatus\nquit\n");
    assert!(stdout(&plan).contains("mode 3"));
    assert!(stdout(&plan).contains("Idle. Device capture is locked."));
    if cfg!(target_os = "linux") {
        assert!(plan.status.success(), "{}", stderr(&plan));
        assert!(stdout(&plan).contains("Prepared declaration only"));
        assert!(stdout(&plan).contains("exact source clock 78125/2 Hz"));
        assert!(stdout(&plan).contains("2 channels mapped 0→L, 1→R"));
    } else {
        assert!(!plan.status.success());
        assert!(stderr(&plan).contains("UnverifiedPlatform"));
    }
    let external = session(dir.path(), "check-external\nquit\n");
    assert!(!external.status.success());
    assert!(stderr(&external).contains("no independently admitted interface record"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn callback_and_static_plan_inputs_are_generated_and_native_input_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let callback = session(
        dir.path(),
        "route 2\nclock 44100\ninput simulated-callback\nstart\nfeed\nstop\nsave wav callback.wav\nquit\n",
    );
    assert!(callback.status.success(), "{}", stderr(&callback));
    assert!(stdout(&callback).contains("Generated software test data"));
    assert_eq!(
        sidecar(&dir.path().join("callback.wav"))["input"],
        "synthetic"
    );

    let static_plan = session(
        dir.path(),
        "route 2\nclock podxt\ninput static-podxt-synthetic\nstart\nfeed\nstop\nsave aiff static.aiff\nquit\n",
    );
    let path = dir.path().join("static.aiff");
    if cfg!(target_os = "linux") {
        assert!(static_plan.status.success(), "{}", stderr(&static_plan));
        assert!(stdout(&static_plan).contains("Generated test PCM"));
        let json = sidecar(&path);
        assert_eq!(json["input"], "synthetic");
        assert_eq!(json["device_opened"], false);
    } else {
        assert!(!static_plan.status.success());
        assert!(stderr(&static_plan).contains("available only on Linux"));
        assert!(!path.exists());
    }

    let native = session(
        dir.path(),
        "route 2\nclock podxt\ninput native\nstart\nquit\n",
    );
    assert!(!native.status.success());
    assert!(stderr(&native).contains("select an input before starting"));
}
