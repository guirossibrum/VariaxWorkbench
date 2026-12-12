use crate::common;

use common::workbench_command;
use std::{fs, path::Path, process::Output};

use variax_workbench::pod_preset::{
    H5EB_HEADER_BYTES, H5EB_SETLIST_COUNT, H5EP_MIN_BYTES, H5ES_HEADER_BYTES, H5ES_PRESET_COUNT,
    HD_BUNDLE_BYTES_CEILING,
};

use variax_workbench::session_log::{DEFAULT_LEVEL, Severity};

const EFFECT: usize = 0x450;
const ROW: usize = EFFECT + 0x10;
const SLOT_FIVE_FUZZ: &[u8] =
    include_bytes!("../fixtures/hd500x-next-fx-defaults-v1/before-ocfz-file-slot5-be.h5e");
const TYPE12_SOURCE: &[u8] = include_bytes!("../fixtures/type12-source.h5ep");

fn cli(directory: &Path, args: &[&str]) -> Output {
    workbench_command!("variax-workbench", directory.join("app-data"))
        .current_dir(directory)
        .arg("hd500x")
        .args(args)
        .output()
        .unwrap()
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn failure(output: Output, message: &str) {
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(message), "{stderr}");
}

fn h5ep(model: u32, key: u32, word: u32) -> Vec<u8> {
    let mut bytes = vec![0; H5EP_MIN_BYTES];
    bytes[..8].copy_from_slice(b"H5EP\0\0\0\x01");
    bytes[0x10..0x18].copy_from_slice(b"\x12\x34\xff\x00\xff\x00\x12\x34");
    for offset in [0x250, 0x350] {
        bytes[offset..offset + 4].copy_from_slice(&0x0100_0000u32.to_be_bytes());
    }
    for slot in 0..8 {
        let offset = EFFECT + slot * 0x100;
        bytes[offset..offset + 4].copy_from_slice(&0x0200_0000u32.to_be_bytes());
    }
    bytes[EFFECT..EFFECT + 4].copy_from_slice(&model.to_be_bytes());
    bytes[EFFECT + 0x0b] = 1;
    bytes[EFFECT + 0x0f] = 1;
    bytes[ROW..ROW + 4].copy_from_slice(&key.to_be_bytes());
    bytes[ROW + 4..ROW + 8].copy_from_slice(&word.to_be_bytes());
    bytes
}

fn h5es() -> Vec<u8> {
    let mut bytes = vec![0x71; H5ES_HEADER_BYTES];
    bytes[..8].copy_from_slice(b"H5ES\0\0\0\x01");
    for index in 0..H5ES_PRESET_COUNT {
        let mut preset = h5ep(0x0205_000c, 0x3f10_0001, 0x3e80_0000);
        preset[8] = index as u8;
        bytes.extend(preset);
    }
    bytes
}

#[test]
fn hd500x_help_exposes_the_registered_commands_and_confirmation_syntax() {
    let dir = tempfile::tempdir().unwrap();
    let help = success(cli(dir.path(), &["--help"]));
    for command in [
        "inspect",
        "controls",
        "extract",
        "save-copy",
        "edit",
        "choice",
    ] {
        assert!(help.contains(&format!("hd500x {command}")), "{help}");
        let command_help = success(cli(dir.path(), &[command, "--help"]));
        assert!(command_help.contains(&format!("Usage: variax-workbench hd500x {command}")));
    }
    for flag in ["--confirm-reset", "--confirm-discard", "--cancel"] {
        assert!(help.contains(flag), "{help}");
    }
}

#[test]
fn hd500x_open_and_save_copy_preserve_the_input_and_opaque_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut source = h5ep(0x0205_000c, 0x3f10_0001, 0x3e80_0000);
    source.extend(b"opaque suffix");
    fs::write(path.join("source.data"), &source).unwrap();

    let metadata = success(cli(path, &["inspect", "source.data"]));
    assert!(metadata.contains("format\tH5EP preset"), "{metadata}");
    assert!(metadata.contains("physical-target\tunknown"), "{metadata}");
    assert!(metadata.contains("header-words-10-14\t0x1234ff00\t0xff001234"));
    success(cli(path, &["save-copy", "source.data", "new.5xe"]));
    failure(
        cli(path, &["save-copy", "source.data", "source.data"]),
        "source.data",
    );
    failure(
        cli(path, &["save-copy", "source.data", "new.5xe"]),
        "new.5xe",
    );
    assert_eq!(fs::read(path.join("source.data")).unwrap(), source);
    assert_eq!(fs::read(path.join("new.5xe")).unwrap(), source);
    assert_eq!(path.read_dir().unwrap().count(), 2);
}

#[test]
fn hd500x_setlist_and_bundle_export_select_the_child_and_preserve_the_parent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut setlist = h5es();
    setlist.extend(b"opaque setlist suffix");
    let mut bundle = vec![0x64; H5EB_HEADER_BYTES];
    bundle[..8].copy_from_slice(b"H5EB\0\0\0\x01");
    for index in 0..H5EB_SETLIST_COUNT {
        let mut child = h5es();
        for preset in child[H5ES_HEADER_BYTES..]
            .as_chunks_mut::<H5EP_MIN_BYTES>()
            .0
        {
            preset[9] = index as u8;
        }
        bundle.extend(child);
    }
    bundle.extend(b"opaque bundle suffix");
    fs::write(path.join("file.5xs"), &setlist).unwrap();
    fs::write(path.join("file.5xb"), &bundle).unwrap();

    for (input, set, format, count, parent) in [
        ("file.5xs", "0", "H5ES setlist", "presets\t64", &setlist),
        ("file.5xb", "7", "H5EB bundle", "setlists\t8", &bundle),
    ] {
        let inspected = success(cli(path, &["inspect", input]));
        assert!(inspected.contains(format) && inspected.contains(count));
        let output = format!("child-{set}.5xe");
        success(cli(path, &["extract", input, &output, set, "63"]));
        let mut expected = h5ep(0x0205_000c, 0x3f10_0001, 0x3e80_0000);
        expected[8] = 63;
        expected[9] = set.parse().unwrap();
        assert_eq!(fs::read(path.join(output)).unwrap(), expected);

        failure(
            cli(path, &["extract", input, "invalid.5xe", set, "64"]),
            "outside the file",
        );
        failure(
            cli(path, &["edit", input, "invalid.5xe", "0", "enabled", "off"]),
            "requires a standalone H5EP",
        );
        assert!(!path.join("invalid.5xe").exists());
        let copied = format!("copy-{input}");
        success(cli(path, &["save-copy", input, &copied]));
        assert_eq!(&fs::read(path.join(copied)).unwrap(), parent);
        assert_eq!(&fs::read(path.join(input)).unwrap(), parent);
    }
}

#[test]
fn hd500x_edits_apply_enable_type1_mapped_and_numeric_with_byte_exact_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut source = h5ep(0x0205_000c, 0x3f10_0001, 0x3e80_0000);
    source.extend(b"effect suffix");
    fs::write(path.join("fuzz.5xe"), &source).unwrap();
    let listed = success(cli(path, &["controls", "fuzz.5xe", "0"]));
    for expected in [
        "enabled\toff",
        "type1\t10\tDRIVE\t25%",
        "mapped\t0\tDRIVE\t25%",
    ] {
        assert!(listed.contains(expected), "{listed}");
    }
    success(cli(
        path,
        &["edit", "fuzz.5xe", "enabled.5xe", "0", "enabled", "on"],
    ));
    success(cli(
        path,
        &["edit", "fuzz.5xe", "type1.5xe", "0", "type1", "10", "50"],
    ));
    success(cli(
        path,
        &["edit", "fuzz.5xe", "mapped.5xe", "0", "mapped", "0", "100"],
    ));

    let mut enabled = source.clone();
    enabled[EFFECT + 8] = 1;
    assert_eq!(fs::read(path.join("enabled.5xe")).unwrap(), enabled);
    for (file, word) in [("type1.5xe", 0x3f00_0000u32), ("mapped.5xe", 0x3f80_0000)] {
        let mut expected = source.clone();
        expected[ROW + 4..ROW + 8].copy_from_slice(&word.to_be_bytes());
        assert_eq!(fs::read(path.join(file)).unwrap(), expected);
    }
    assert_eq!(fs::read(path.join("fuzz.5xe")).unwrap(), source);

    let eq = h5ep(0x020c_0009, 0x3f10_0001, 0x3e80_0000);
    fs::write(path.join("eq.5xe"), &eq).unwrap();
    let listed = success(cli(path, &["controls", "eq.5xe", "0"]));
    assert!(listed.contains("numeric\t0\t80Hz\t60\t0..=240"), "{listed}");
    success(cli(
        path,
        &["edit", "eq.5xe", "numeric.5xe", "0", "numeric", "0", "120"],
    ));
    let mut expected = eq.clone();
    expected[ROW + 4..ROW + 8].copy_from_slice(&0x3f00_0000u32.to_be_bytes());
    assert_eq!(fs::read(path.join("numeric.5xe")).unwrap(), expected);
    assert_eq!(fs::read(path.join("eq.5xe")).unwrap(), eq);
}

#[test]
fn hd500x_defaults_use_explicit_confirmation_and_the_shared_catalogues() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("fuzz.5xe"), SLOT_FIVE_FUZZ).unwrap();
    let listed = success(cli(path, &["controls", "fuzz.5xe", "5"]));

    failure(
        cli(
            path,
            &[
                "edit",
                "fuzz.5xe",
                "hall.5xe",
                "5",
                "defaults",
                "reverb",
                "0x02040021",
            ],
        ),
        "--confirm-reset",
    );
    assert!(!path.join("hall.5xe").exists());
    for (group, model, label) in [
        ("fixed", "0x020c000e", "Vintage Pre"),
        ("distortion", "0x0205000a", "Jet Fuzz"),
        ("reverb", "0x02040021", "Hall"),
    ] {
        assert!(listed.contains(&format!("defaults\t{group}\t{model}\t{label}")));
        let output = format!("{group}.5xe");
        success(cli(
            path,
            &[
                "edit",
                "fuzz.5xe",
                &output,
                "5",
                "defaults",
                group,
                model,
                "--confirm-reset",
            ],
        ));
        let controls = success(cli(path, &["controls", &output, "5"]));
        assert!(controls.contains(&format!("model\t{model}")), "{controls}");
    }
    assert_eq!(
        fs::read(path.join("reverb.5xe")).unwrap(),
        include_bytes!("../fixtures/hd500x-next-fx-defaults-v1/after-hall-slot5.expected.h5e"),
    );
    let dynamics_source =
        include_bytes!("../fixtures/hd500x-dynamics-defaults-v2/before-ocfz-file-slot5-be.h5e");
    fs::write(path.join("dyn-fuzz.5xe"), dynamics_source).unwrap();
    assert!(listed.contains("defaults\tdynamics\t0x0200000c\tBlue Comp"));
    success(cli(
        path,
        &[
            "edit",
            "dyn-fuzz.5xe",
            "dynamics.5xe",
            "5",
            "defaults",
            "dynamics",
            "0x0200000c",
            "--confirm-reset",
        ],
    ));
    assert_eq!(
        fs::read(path.join("dynamics.5xe")).unwrap(),
        include_bytes!(
            "../fixtures/hd500x-dynamics-defaults-v2/after-blue-comp-slot5.expected.h5e"
        ),
    );
    assert_eq!(
        fs::read(path.join("dyn-fuzz.5xe")).unwrap(),
        dynamics_source
    );
    assert_eq!(fs::read(path.join("fuzz.5xe")).unwrap(), SLOT_FIVE_FUZZ);
}

#[test]
fn hd500x_all_seven_choice_families_are_routed_and_patch_only_the_selected_word() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    for (kind, model, key, choice, word) in [
        ("8", 0x020a_0013, 0x3f10_0004, "1", 0x3f80_0000u32),
        ("9", 0x020a_0014, 0x3f10_0004, "1", 0x3f00_0000),
        ("10", 0x020a_0010, 0x3f10_0003, "1", 0x3f80_0000),
        ("11", 0x020a_001d, 0x3f10_0002, "3", 0x3f40_0000),
        ("12", 0x020a_001e, 0x3f10_0004, "1", 0x3f80_0000),
        ("13", 0x020a_001d, 0x3f10_0003, "2", 0x3f2a_aaab),
        ("19", 0x020a_0011, 0x3f10_0003, "7", 0x3f60_0000),
    ] {
        // Include an unknown finite value and opaque data to catch normalization.
        let mut source = h5ep(model, key, 0x3eaa_aaaa);
        source.extend(b"opaque suffix");
        let model = format!("0x{model:08x}");
        let key = format!("0x{key:08x}");
        let input = format!("type{kind}.5xe");
        let output = format!("new-{input}");
        fs::write(path.join(&input), &source).unwrap();
        let listed = success(cli(path, &["controls", &input, "0"]));
        assert!(
            listed.contains(&format!("choice\t{kind}\t{model}\t{key}")),
            "{listed}"
        );
        success(cli(
            path,
            &[
                "choice", &input, "0", kind, &model, &key, choice, "--apply", &output,
            ],
        ));
        let mut expected = source.clone();
        expected[ROW + 4..ROW + 8].copy_from_slice(&word.to_be_bytes());
        assert_eq!(
            fs::read(path.join(output)).unwrap(),
            expected,
            "type {kind}"
        );
        assert_eq!(fs::read(path.join(input)).unwrap(), source, "type {kind}");
    }
}

#[test]
fn hd500x_choice_preview_discard_and_apply_are_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("type12.5xe"), TYPE12_SOURCE).unwrap();
    let request = [
        "choice",
        "type12.5xe",
        "4",
        "12",
        "0x020a001e",
        "0x3f100004",
        "1",
    ];
    assert!(success(cli(path, &request)).contains("Choice validated"));
    failure(
        cli(path, &[request.as_slice(), &["--discard"]].concat()),
        "--confirm-discard",
    );
    assert!(
        success(cli(
            path,
            &[request.as_slice(), &["--discard", "--confirm-discard"]].concat()
        ))
        .contains("Discarded staged choice")
    );
    assert_eq!(path.read_dir().unwrap().count(), 1);
    assert_eq!(fs::read(path.join("type12.5xe")).unwrap(), TYPE12_SOURCE);

    let apply = [request.as_slice(), &["--apply", "new.5xe"]].concat();
    success(cli(path, &apply));
    failure(cli(path, &apply), "new.5xe");
    assert_eq!(
        fs::read(path.join("new.5xe")).unwrap(),
        include_bytes!("../fixtures/type12-choice1.h5ep"),
    );
}

#[test]
fn hd500x_refusals_never_publish_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut source = h5ep(0x020a_0013, 0x3f10_0004, 0x7fc0_0000);
    source[EFFECT + 8] = 3;
    fs::write(path.join("bad.5xe"), &source).unwrap();
    let finite = h5ep(0x020a_0013, 0x3f10_0004, 0x3e80_0000);
    fs::write(path.join("finite.5xe"), &finite).unwrap();

    for (args, message) in [
        (
            &["edit", "bad.5xe", "new.5xe", "0", "enabled", "on"][..],
            "canonical",
        ),
        (
            &["edit", "bad.5xe", "new.5xe", "8", "enabled", "on"],
            "0..=7",
        ),
        (
            &["edit", "bad.5xe", "new.5xe", "0", "mapped", "364", "50"],
            "outside the catalogue",
        ),
        (
            &["edit", "bad.5xe", "new.5xe", "0", "type1", "0", "101"],
            "0..=100",
        ),
        (
            &[
                "choice",
                "finite.5xe",
                "0",
                "8",
                "0x020a0010",
                "0x3f100004",
                "1",
                "--apply",
                "new.5xe",
            ],
            "does not match the selected FX slot",
        ),
        (
            &[
                "choice",
                "finite.5xe",
                "0",
                "8",
                "0x020a0013",
                "0x3f100003",
                "1",
                "--apply",
                "new.5xe",
            ],
            "do not match an admitted control",
        ),
        (
            &[
                "choice",
                "finite.5xe",
                "0",
                "8",
                "0x020a0013",
                "0x3f100004",
                "2",
                "--apply",
                "new.5xe",
            ],
            "choice index",
        ),
        (
            &[
                "choice",
                "finite.5xe",
                "0",
                "8",
                "0x020a0013",
                "0x3f100004",
                "1",
                "--apply",
                "--discard",
            ],
            "Expected an output path",
        ),
        (
            &["extract", "finite.5xe", "new.5xe", "0", "0"],
            "requires an H5ES setlist or H5EB bundle",
        ),
    ] {
        failure(cli(path, args), message);
    }

    source[EFFECT + 8] = 0;
    fs::write(path.join("bad.5xe"), &source).unwrap();
    failure(
        cli(
            path,
            &[
                "choice",
                "bad.5xe",
                "0",
                "8",
                "0x020a0013",
                "0x3f100004",
                "1",
                "--apply",
                "new.5xe",
            ],
        ),
        "non-finite",
    );

    assert_eq!(path.read_dir().unwrap().count(), 2);
    assert_eq!(fs::read(path.join("bad.5xe")).unwrap(), source);
    assert_eq!(fs::read(path.join("finite.5xe")).unwrap(), finite);
}

#[test]
fn hd500x_malformed_oversized_and_nonregular_inputs_fail_before_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("broken.5xe"), b"H5EP\0\0\0\x01").unwrap();
    fs::File::create(path.join("too-large.5xb"))
        .unwrap()
        .set_len(HD_BUNDLE_BYTES_CEILING as u64 + 1)
        .unwrap();
    for (input, message) in [
        ("broken.5xe", "H5EP"),
        ("too-large.5xb", "offline file-size ceiling"),
        (".", "must be a regular file"),
    ] {
        failure(cli(path, &["save-copy", input, "new.5xe"]), message);
    }
    assert!(!path.join("new.5xe").exists());
}

#[test]
fn hd500x_cancel_skips_input_and_never_creates_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    for command in [
        "inspect",
        "controls",
        "extract",
        "save-copy",
        "edit",
        "choice",
    ] {
        let output = cli(path, &[command, "--cancel"]);
        assert_eq!(output.status.code(), Some(130), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "Cancelled HD Edit command.\n"
        );
    }
    assert_eq!(path.read_dir().unwrap().count(), 0);
}

fn session(directory: &Path, commands: &str) -> Output {
    let recovery = directory.join("recovery");
    fs::create_dir_all(&recovery).unwrap();
    fs::write(directory.join("commands.txt"), commands).unwrap();
    workbench_command!("variax-workbench", directory.join("app-data"))
        .current_dir(directory)
        .env("TMPDIR", &recovery)
        .env("TEMP", &recovery)
        .env("TMP", &recovery)
        .args(["session", "commands.txt"])
        .output()
        .unwrap()
}

fn session_failure(output: Output) -> (String, String) {
    assert!(matches!(output.status.code(), Some(1 | 4)), "{output:?}");
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn hd500x_session_exposes_stateful_inventory_and_help() {
    let data = tempfile::tempdir().unwrap();
    let output = |args: &[&str]| {
        success(
            workbench_command!("variax-workbench", data.path())
                .args(args)
                .output()
                .unwrap(),
        )
    };
    let help = output(&["session", "--help"]);
    for command in [
        "hd500x edit",
        "hd500x choice stage",
        "hd500x menu",
        "hd500x panel",
    ] {
        assert!(help.contains(command), "{help}");
    }
    let coverage = output(&["coverage"]);
    for row in [
        "Hd500xIntent::KeepEditing",
        "Hd500xIntent::DiscardUnsaved",
        "Hd500xFileCommand::SaveAndClose",
        "Hd500xEdit::ToggleMenu",
        "Hd500xEdit::KeepEditing",
        "Hd500xField::ReverbDefaultsPanel",
    ] {
        assert!(
            coverage.contains(&format!("| `{row}` | Implemented · `session` |")),
            "{row}"
        );
    }
}

#[test]
fn hd500x_session_keeps_simultaneous_choices_and_edits_across_tab_switches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("draft.5xe"), TYPE12_SOURCE).unwrap();
    fs::write(path.join("other.5xe"), TYPE12_SOURCE).unwrap();
    let output = success(session(
        path,
        "
open hd500x draft.5xe
hd500x slot 4
hd500x choice stage 11 0x020a001e 0x3f100002 1
hd500x choice stage 11 0x020a001e 0x3f100003 2
hd500x menu choice 12 0x020a001e 0x3f100004 on
open hd500x other.5xe
hd500x inspect
tab 1
hd500x inspect
hd500x choice keep-editing 11 0x020a001e 0x3f100002
hd500x choice discard 11 0x020a001e 0x3f100003 --confirm
hd500x choice stage 12 0x020a001e 0x3f100004 1
hd500x choice apply 12 0x020a001e 0x3f100004
hd500x choice discard 11 0x020a001e 0x3f100002 --confirm
undo
redo
quit --save-as 'saved draft.5xe'
",
    ));
    for expected in [
        "slot\t0\nmenu\tclosed",
        "slot\t4\nmenu\tChoice",
        "staged\t11 0x020a001e 0x3f100002\t1",
        "staged\t11 0x020a001e 0x3f100003\t2",
        "Kept the staged choice.",
        "Nothing to undo.",
        "Nothing to redo.",
        "Session closed.",
    ] {
        assert!(output.contains(expected), "{output}");
    }
    assert_eq!(
        fs::read(path.join("saved draft.5xe")).unwrap(),
        include_bytes!("../fixtures/type12-choice1.h5ep")
    );
    assert_eq!(fs::read(path.join("draft.5xe")).unwrap(), TYPE12_SOURCE);
    assert_eq!(fs::read(path.join("other.5xe")).unwrap(), TYPE12_SOURCE);
}

#[test]
fn hd500x_session_refuses_unsaved_close_then_keeps_or_discards_drafts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("draft.5xe"), TYPE12_SOURCE).unwrap();
    let (output, errors) = session_failure(session(
        path,
        "
open hd500x draft.5xe
hd500x slot 4
hd500x choice stage 12 0x020a001e 0x3f100004 1
hd500x choice apply 12 0x020a001e 0x3f100004
hd500x choice stage 11 0x020a001e 0x3f100002 1
close
close --save-as refused.5xe
close --cancel
quit --cancel
quit --save --confirm
close --discard
hd500x inspect
quit --discard --confirm
",
    ));
    for expected in [
        "Offline HD Edit H5EP preset (file 1)",
        "Staged HD Edit choices: 1",
        "before Save and Close",
        "Use --cancel, --discard --confirm",
    ] {
        assert!(errors.contains(expected), "{errors}");
    }
    for expected in [
        "Close cancelled.",
        "Quit cancelled.",
        ">* 0 H5EP preset",
        "staged\t11",
        "Session closed.",
    ] {
        assert!(output.contains(expected), "{output}");
    }
    assert!(!path.join("refused.5xe").exists());
    assert_eq!(fs::read(path.join("draft.5xe")).unwrap(), TYPE12_SOURCE);
    assert_eq!(path.join("recovery").read_dir().unwrap().count(), 0);
    if DEFAULT_LEVEL == Severity::Trace {
        let logs: String = path
            .join("app-data/test-home/Documents/Rig Check/log")
            .read_dir()
            .unwrap()
            .map(Result::unwrap)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
            .map(|entry| fs::read_to_string(entry.path()).unwrap())
            .collect();
        for action in [
            "\"edit\":\"keep_editing\"",
            "\"id\":\"discard_unsaved\"",
            "\"command\":\"save_and_close\"",
        ] {
            assert!(logs.contains(action), "{logs}");
        }
        assert!(!logs.contains("draft.5xe"), "{logs}");
    }
}

#[test]
fn hd500x_session_saves_independent_library_entries_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let source = h5es();
    fs::write(path.join("source.5xs"), &source).unwrap();
    fs::write(path.join("exists.5xe"), b"occupied").unwrap();
    let (output, errors) = session_failure(session(
        path,
        "
open hd500x source.5xs
hd500x extract 0 3
hd500x edit enabled on
hd500x edit type1 10 75
hd500x entry 0
hd500x extract 0 4
hd500x edit enabled on
close --save-as multiple.5xe
save --confirm
save-as exists.5xe
save-as second.5xe
hd500x entry 0
close --save-as first.5xe
quit
",
    ));
    for expected in [
        "save each pending HD Edit entry",
        "saves require a new copy path",
        "exists.5xe",
    ] {
        assert!(errors.contains(expected), "{errors}");
    }
    assert!(output.contains("Closed tab 1."), "{output}");
    assert!(!path.join("multiple.5xe").exists());
    assert_eq!(fs::read(path.join("exists.5xe")).unwrap(), b"occupied");
    assert_eq!(fs::read(path.join("source.5xs")).unwrap(), source);
    for (name, entry, word) in [
        ("first.5xe", 3, 0x3f40_0000u32),
        ("second.5xe", 4, 0x3e80_0000u32),
    ] {
        let start = H5ES_HEADER_BYTES + entry * H5EP_MIN_BYTES;
        let mut expected = source[start..start + H5EP_MIN_BYTES].to_vec();
        expected[EFFECT + 8] = 1;
        expected[ROW + 4..ROW + 8].copy_from_slice(&word.to_be_bytes());
        assert!(
            fs::read(path.join(name)).unwrap() == expected,
            "Byte mismatch for {name}"
        );
    }
}

#[test]
fn hd500x_session_retains_menu_and_panel_and_clears_choices_when_slot_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join("fuzz.5xe"), SLOT_FIVE_FUZZ).unwrap();
    fs::write(path.join("choices.5xe"), TYPE12_SOURCE).unwrap();
    let output = success(session(
        path,
        "
open hd500x fuzz.5xe
hd500x slot 5
hd500x menu reverb on
hd500x inspect
hd500x panel reverb-defaults off
open hd500x choices.5xe
hd500x slot 4
hd500x choice stage 12 0x020a001e 0x3f100004 1
hd500x slot 0
hd500x inspect
tab 1
hd500x inspect
hd500x panel reverb-defaults on
hd500x menu reverb on
hd500x inspect
",
    ));
    assert!(!output.contains("staged\t"), "{output}");
    assert_eq!(
        output
            .matches("menu\tDefaultModel { group: Reverb, slot: 5 }")
            .count(),
        2,
        "{output}"
    );
    assert!(
        output.contains("slot\t5\nmenu\tclosed\nreverb-defaults\toff"),
        "{output}"
    );
    assert!(
        output.contains("slot\t0\nmenu\tclosed\nreverb-defaults\ton"),
        "{output}"
    );
}

#[test]
fn hd500x_session_dirty_eof_recovers_multiple_entries_and_replays_staged_choices() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let source = h5es();
    fs::write(path.join("parent.5xs"), &source).unwrap();
    fs::write(path.join("choices.5xe"), TYPE12_SOURCE).unwrap();
    let (_, errors) = session_failure(session(
        path,
        "
open hd500x choices.5xe
hd500x slot 4
hd500x choice stage 12 0x020a001e 0x3f100004 1
hd500x choice apply 12 0x020a001e 0x3f100004
hd500x choice stage 11 0x020a001e 0x3f100002 1
hd500x choice stage 11 0x020a001e 0x3f100003 2
open hd500x parent.5xs
hd500x extract 0 3
hd500x edit enabled on
hd500x entry 0
hd500x extract 0 4
hd500x edit enabled on
hd500x entry 0
",
    ));
    for expected in [
        "End of input.",
        "Staged HD Edit choices: 2",
        "H5EP preset (file 2)",
        "H5EP preset (file 3)",
    ] {
        assert!(errors.contains(expected), "{errors}");
    }
    let recovery = path
        .join("recovery")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(recovery.read_dir().unwrap().count(), 4);
    assert_eq!(
        fs::read(recovery.join("tab-1-entry-0.5xe")).unwrap(),
        include_bytes!("../fixtures/type12-choice1.h5ep")
    );
    for (entry, expected) in [(1, 3), (2, 4)] {
        let from = H5ES_HEADER_BYTES + expected * H5EP_MIN_BYTES;
        let mut bytes = source[from..from + H5EP_MIN_BYTES].to_vec();
        bytes[EFFECT + 8] = 1;
        assert_eq!(
            fs::read(recovery.join(format!("tab-2-entry-{entry}.5xe"))).unwrap(),
            bytes
        );
    }
    let script = fs::read_to_string(recovery.join("tab-1-entry-0.session")).unwrap();
    let replay = success(session(
        &recovery,
        &format!("{script}\nhd500x inspect\nquit --discard --confirm\n"),
    ));
    assert!(
        replay.contains("staged\t11 0x020a001e 0x3f100002\t1"),
        "{replay}"
    );
    assert!(
        replay.contains("staged\t11 0x020a001e 0x3f100003\t2"),
        "{replay}"
    );
    assert_eq!(fs::read(path.join("parent.5xs")).unwrap(), source);
    assert_eq!(fs::read(path.join("choices.5xe")).unwrap(), TYPE12_SOURCE);
}

#[test]
fn hd500x_record_transform_runs_both_directions_without_overwriting() {
    let fixture = tempfile::tempdir().unwrap();
    let input = fixture.path().join("record.json");
    let output = fixture.path().join("result.json");
    let command = |write: bool| {
        let mut command = workbench_command!("variax-workbench", fixture.path().join("app-data"));
        command.args(["hd500x", "transform-record"]).arg(&input);
        if write {
            command.arg(&output);
        }
        command.output().unwrap()
    };
    std::fs::write(
        &input,
        r#"{"state":{"cursor_a":2,"cursor_b":4},"ring":[17,34,51,68,85,102,119,136],
             "requested":3,"transfer":{"direction":"record-to-caller"}}"#,
    )
    .unwrap();
    let read = command(false);
    assert!(read.status.success(), "{read:?}");
    let report: serde_json::Value = serde_json::from_slice(&read.stdout).unwrap();
    assert_eq!(report["caller"], serde_json::json!([85, 102, 119]));
    assert_eq!(report["state"]["record_to_caller_bytes"], 3);
    assert_eq!(report["endpoint"], "unverified-and-locked");

    std::fs::write(
        &input,
        r#"{"state":{"cursor_a":2,"cursor_b":5},"ring":[17,34,51,68,85,102,119,136],
             "requested":3,"transfer":{"direction":"caller-to-record","caller":[209,210,211]}}"#,
    )
    .unwrap();
    let write = command(true);
    assert!(write.status.success(), "{write:?}");
    let before = std::fs::read(&output).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(
        report["ring"],
        serde_json::json!([17, 34, 209, 210, 211, 102, 119, 136])
    );
    assert_eq!(report["state"]["caller_to_record_bytes"], 3);
    assert!(!command(true).status.success());
    assert_eq!(std::fs::read(&output).unwrap(), before);
}
