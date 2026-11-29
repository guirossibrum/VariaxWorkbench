use std::{fs, path::PathBuf, process::Command};

use variax_workbench::{
    bundle::BundleFile,
    document::{EditorDocument, FILE_BYTES_CEILING},
    edit::{BODY, PICKUP1, WIRING},
    preset::{PresetFile, PresetText},
};

const MODEL: &[u8] = include_bytes!("fixtures/synthetic-host-preset.vwm");
const BANK: &[u8] = include_bytes!("fixtures/synthetic-bank.vwb");
const COLLECTION: &[u8] = include_bytes!("fixtures/synthetic-collection.l6c");

struct Fixture(tempfile::TempDir);

impl Fixture {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        fs::write(self.path(name), bytes).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.path(name)).unwrap()
    }

    fn success(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn refused(&self, args: &[&str], expected: &str) {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(expected), "{error:?} missing {expected:?}");
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_variax-workbench"))
            .args(args)
            .current_dir(self.0.path())
            .output()
            .unwrap()
    }
}

#[test]
fn help_and_inventory_advertise_variax_files_and_atomic_copy() {
    let f = Fixture::new();
    let root = f.success(&["--help"]);
    assert!(root.contains("file --help"));
    assert!(root.contains("variax --help"));
    let help = f.success(&["variax", "--help"]);
    for command in ["inspect", "extract", "replace", "edit", "new"] {
        assert!(help.contains(&format!("variax {command}")));
        assert!(
            f.success(&["variax", command, "--help"])
                .contains(&format!("Usage: variax-workbench variax {command}"))
        );
    }
    assert!(help.contains("zero-based"));
    assert!(f.success(&["file", "copy", "--help"]).contains("--cancel"));
    let coverage = f.success(&["coverage"]);
    for (row, command) in [
        ("`Atomic file copy`", "file copy"),
        ("`VariaxCommand::SaveSlot`", "variax extract"),
        ("`VariaxCommand::ReplaceSlot`", "variax replace"),
        ("`VariaxCommand::Save`", "variax edit"),
        ("`VariaxCommand::NewCollection`", "variax new"),
    ] {
        assert!(
            coverage.contains(&format!("| {row} | Implemented · `{command}` |")),
            "missing {row} for {command}"
        );
    }
    assert!(coverage.lines().any(|line| {
        line.contains("VariaxCommand::ManageTuningPresets")
            && line.contains("Pending")
            && line.contains("issues/344")
    }));
}

#[test]
fn bank_and_collection_inspection_extraction_and_replacement_preserve_source() {
    let f = Fixture::new();
    let original_model = PresetFile::parse(MODEL.to_vec()).unwrap();
    let mut replacement = original_model.clone();
    replacement.rename("Replacement").unwrap();
    replacement
        .set_metadata(PresetText::Notes, "resized")
        .unwrap();
    f.put("replacement.vwm", replacement.as_bytes());
    for (input, bytes, edited, kind) in [
        ("in.vwb", BANK, "out.vwb", "fixed"),
        ("in.l6c", COLLECTION, "out.l6c", "collection"),
    ] {
        f.put(input, bytes);
        let original = BundleFile::parse(bytes.to_vec()).unwrap();
        let summary = f.success(&["variax", "inspect", input]);
        assert!(summary.starts_with(&format!("bundle\t{kind}\t")));
        assert_eq!(summary, original.summary());
        let expected_model = &original.banks()[1].presets()[0];
        let summary = f.success(&["variax", "inspect", input, "--slot", "1", "0"]);
        assert!(summary.starts_with(&expected_model.summary()));
        let extracted = format!("{kind}.vwm");
        f.success(&["variax", "extract", input, "1", "0", &extracted]);
        assert_eq!(f.read(&extracted), expected_model.as_bytes());
        f.success(&[
            "variax",
            "replace",
            input,
            "1",
            "0",
            "replacement.vwm",
            edited,
            "--confirm",
        ]);
        let mut expected = original.clone();
        expected.replace(1, 0, &replacement).unwrap();
        assert_eq!(f.read(edited), expected.as_bytes());
        assert_eq!(f.read(input), bytes);
    }
}

#[test]
fn slot_operations_require_selection_validation_confirmation_and_a_new_destination() {
    let f = Fixture::new();
    f.put("bank.vwb", BANK);
    f.put("model.vwm", MODEL);
    let mut podxt = include_bytes!("fixtures/editor-preset.vwm").to_vec();
    podxt[24..28].copy_from_slice(&0x0003_000au32.to_be_bytes());
    f.put("podxt.vwm", &podxt);
    f.put("exists.vwb", b"existing");
    f.refused(
        &[
            "variax",
            "replace",
            "bank.vwb",
            "1",
            "0",
            "model.vwm",
            "result.vwb",
        ],
        "requires --confirm",
    );
    f.refused(
        &[
            "replace-preset",
            "bank.vwb",
            "model.vwm",
            "result.vwb",
            "1",
            "0",
        ],
        "requires --confirm",
    );
    f.refused(
        &["variax", "extract", "bank.vwb", "0", "9999", "result.vwm"],
        "out of range",
    );
    f.refused(
        &[
            "variax",
            "replace",
            "bank.vwb",
            "1",
            "0",
            "bank.vwb",
            "result.vwb",
            "--confirm",
        ],
        "FORM",
    );
    f.refused(
        &[
            "variax",
            "replace",
            "bank.vwb",
            "1",
            "0",
            "podxt.vwm",
            "result.vwb",
            "--confirm",
        ],
        "PODxt Live tone cannot be placed",
    );
    f.refused(
        &[
            "variax",
            "replace",
            "bank.vwb",
            "1",
            "0",
            "model.vwm",
            "exists.vwb",
            "--confirm",
        ],
        "exists.vwb",
    );
    f.refused(
        &["variax", "extract", "bank.vwb", "1", "0", "model.vwm"],
        "model.vwm",
    );
    assert_eq!(f.read("exists.vwb"), b"existing");
    assert_eq!(f.read("bank.vwb"), BANK);
    assert_eq!(f.read("model.vwm"), MODEL);
    assert_eq!(f.read("podxt.vwm"), podxt);
    assert_eq!(fs::read_dir(f.0.path()).unwrap().count(), 4);
}

#[test]
fn edit_applies_shared_pickup_defaults_metadata_and_parameters_in_one_copy() {
    let f = Fixture::new();
    f.success(&["variax", "new", "model", "model.vwm"]);
    let original = f.read("model.vwm");
    f.success(&[
        "variax",
        "edit",
        "model.vwm",
        "--name",
        "Edited",
        "--author",
        "Author",
        "--notes",
        "Note",
        "--model",
        "02010001",
        "03118000",
        "--enable",
        "02010005",
        "on",
        "--set",
        "02010005",
        "200000",
        "int",
        "-2",
        "--output",
        "edited.vwm",
    ]);
    let edited = PresetFile::parse(f.read("edited.vwm")).unwrap();
    assert_eq!(edited.name(), "Edited");
    assert_eq!(edited.metadata(PresetText::Author).unwrap(), "Author");
    assert_eq!(edited.metadata(PresetText::Notes).unwrap(), "Note");
    assert_eq!(edited.model(PICKUP1).unwrap().id, 0x0311_8000);
    assert_eq!(
        f32::from_bits(edited.parameter(WIRING, 0x200000).unwrap().bits),
        500.0
    );
    assert!(edited.model(0x0201_0005).unwrap().enabled);
    assert_eq!(
        edited.parameter(0x0201_0005, 0x200000).unwrap().bits as i32,
        -2
    );
    assert_eq!(f.read("model.vwm"), original);

    f.success(&[
        "variax",
        "edit",
        "model.vwm",
        "--keep-controls",
        "--model",
        "02010001",
        "03118000",
        "--output",
        "manual.vwm",
    ]);
    let manual = PresetFile::parse(f.read("manual.vwm")).unwrap();
    assert_eq!(manual.model(PICKUP1).unwrap().id, 0x0311_8000);
    assert_eq!(
        f32::from_bits(manual.parameter(WIRING, 0x200000).unwrap().bits),
        250.0
    );
}

#[test]
fn failed_edit_and_refused_in_place_save_leave_all_files_unchanged() {
    let f = Fixture::new();
    f.success(&["variax", "new", "model", "model.vwm"]);
    let original = f.read("model.vwm");
    f.refused(
        &[
            "variax",
            "edit",
            "model.vwm",
            "--name",
            "Before failure",
            "--set",
            "02010000",
            "200000",
            "float",
            "99",
            "--output",
            "new.vwm",
        ],
        "outside the supported edit domain",
    );
    f.refused(
        &[
            "variax",
            "edit",
            "model.vwm",
            "--name",
            "Missing confirm",
            "--save",
        ],
        "requires --confirm",
    );
    f.refused(
        &[
            "variax",
            "edit",
            "model.vwm",
            "--name",
            "Copy",
            "--output",
            "model.vwm",
        ],
        "model.vwm",
    );
    fs::create_dir(f.path("backups")).unwrap();
    f.put("backups/model.vwm", &original);
    f.refused(
        &[
            "variax",
            "edit",
            "backups/model.vwm",
            "--name",
            "Protected",
            "--save",
            "--confirm",
        ],
        "Save can only replace",
    );
    assert_eq!(f.read("backups/model.vwm"), original);
    assert_eq!(f.read("model.vwm"), original);
    assert!(!f.path("new.vwm").exists());
    f.success(&[
        "variax",
        "edit",
        "model.vwm",
        "--name",
        "Saved",
        "--save",
        "--confirm",
    ]);
    assert_eq!(
        EditorDocument::open(&f.path("model.vwm"))
            .unwrap()
            .preset()
            .name(),
        "Saved"
    );
}

#[test]
fn edit_targets_explicit_bank_slots_and_supports_empty_collection_folders() {
    let f = Fixture::new();
    f.success(&["variax", "new", "bank", "bank.vwb", "--author", "Builder"]);
    let bank = f.read("bank.vwb");
    f.refused(
        &[
            "variax",
            "edit",
            "bank.vwb",
            "--name",
            "Ambiguous",
            "--output",
            "out.vwb",
        ],
        "Select a model",
    );
    f.success(&[
        "variax", "edit", "bank.vwb", "--slot", "1", "3", "--model", "02010003", "03100004",
        "--output", "out.vwb",
    ]);
    let changed = BundleFile::parse(f.read("out.vwb")).unwrap();
    let before = BundleFile::parse(bank.clone()).unwrap();
    assert_eq!(
        changed.banks()[1].presets()[3].model(BODY).unwrap().id,
        0x0310_0004
    );
    assert_eq!(
        changed.banks()[1].presets()[2].as_bytes(),
        before.banks()[1].presets()[2].as_bytes()
    );
    assert_eq!(f.read("bank.vwb"), bank);

    f.success(&["variax", "new", "collection", "empty.l6c"]);
    assert!(
        f.success(&["variax", "inspect", "empty.l6c"])
            .contains("0 presets")
    );
    f.success(&[
        "variax",
        "edit",
        "empty.l6c",
        "--bank-name",
        "0",
        "Studio",
        "--append-default",
        "0",
        "Builder",
        "--output",
        "studio.l6c",
    ]);
    let collection = BundleFile::parse(f.read("studio.l6c")).unwrap();
    assert_eq!(collection.banks()[0].name, "Studio");
    assert_eq!(
        collection.banks()[0].presets()[0]
            .metadata(PresetText::Author)
            .unwrap(),
        "Builder"
    );
    assert!(
        BundleFile::parse(f.read("empty.l6c"))
            .unwrap()
            .is_empty_collection()
    );
}

#[test]
fn atomic_copy_preserves_bytes_and_refuses_collisions_and_nonfiles() {
    let f = Fixture::new();
    f.put("source", b"\xff\x00opaque");
    f.success(&["file", "copy", "source", "copy"]);
    assert_eq!(f.read("copy"), f.read("source"));
    f.put("second", b"different");
    f.refused(&["file", "copy", "second", "copy"], "copy");
    f.refused(&["file", "copy", "source", "source"], "source");
    f.refused(&["file", "copy", ".", "other"], "regular file");
    assert_eq!(f.read("copy"), b"\xff\x00opaque");
    assert_eq!(f.read("source"), b"\xff\x00opaque");
    assert_eq!(fs::read_dir(f.0.path()).unwrap().count(), 3);
}

#[test]
fn cancelling_skips_missing_inputs_and_creates_no_outputs() {
    let f = Fixture::new();
    for args in [
        &["file", "copy", "absent", "--cancel"][..],
        &["variax", "extract", "absent", "0", "0", "--cancel"],
        &[
            "variax",
            "replace",
            "absent",
            "0",
            "0",
            "missing-model",
            "--cancel",
        ],
        &[
            "variax",
            "edit",
            "absent",
            "--name",
            "Cancelled",
            "--cancel",
        ],
        &["variax", "new", "model", "--cancel"],
    ] {
        assert_eq!(f.success(args), "Cancelled.\n");
    }
    f.refused(
        &["variax", "edit", "absent", "--output", "--cancel"],
        "expected a path",
    );
    f.refused(
        &["variax", "edit", "absent", "--output", "out", "--cancel"],
        "Choose exactly one",
    );
    assert_eq!(fs::read_dir(f.0.path()).unwrap().count(), 0);
}

#[test]
fn variax_open_enforces_the_gui_regular_file_and_size_limits() {
    let f = Fixture::new();
    let input = f.path("too-large.vwb");
    fs::File::create(&input)
        .unwrap()
        .set_len(FILE_BYTES_CEILING + 1)
        .unwrap();
    f.refused(
        &["variax", "inspect", "too-large.vwb"],
        "offline open size limit",
    );
    f.refused(&["variax", "inspect", "."], "regular preset");
    assert_eq!(fs::metadata(&input).unwrap().len(), FILE_BYTES_CEILING + 1);
}
