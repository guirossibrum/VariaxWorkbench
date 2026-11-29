use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use variax_workbench::{
    document::EditorDocument,
    edit::TUNING,
    preset::{PresetFile, PresetText},
    session_log::{DEFAULT_LEVEL, Severity},
    variax_tuning::PITCH,
};

const MODEL: &[u8] = include_bytes!("fixtures/synthetic-host-preset.vwm");
const COLLECTION: &[u8] = include_bytes!("fixtures/synthetic-collection.l6c");

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("original model.vwm"), MODEL).unwrap();
        fs::write(dir.path().join("library.l6c"), COLLECTION).unwrap();
        fs::create_dir(dir.path().join("recovery")).unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_variax-workbench"));
        command
            .arg("session")
            .current_dir(self.dir.path())
            .env("VARIAX_WORKBENCH_DATA_DIR", self.path("app-data"))
            .env("TMPDIR", self.path("recovery"))
            .env("TMP", self.path("recovery"))
            .env("TEMP", self.path("recovery"));
        command
    }

    fn script(&self, commands: &str) -> Output {
        fs::write(self.path("current session.txt"), commands).unwrap();
        self.command().arg("current session.txt").output().unwrap()
    }

    fn stdin(&self, commands: &str) -> Output {
        let mut child = self
            .command()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(commands.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
}

fn model(path: &Path) -> PresetFile {
    PresetFile::parse(fs::read(path).unwrap()).unwrap()
}

fn success(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn failure(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn session_help_and_inventory_cover_close_and_variax_transfers() {
    let fixture = Fixture::new();
    let help = success(fixture.command().arg("--help").output().unwrap());
    for command in [
        "session [SCRIPT]",
        "close [--cancel",
        "quit  [--cancel",
        "variax paste BUFFER --confirm",
    ] {
        assert!(help.contains(command), "Missing {command} in {help}");
    }
    let coverage = success(
        Command::new(env!("CARGO_BIN_EXE_variax-workbench"))
            .arg("coverage")
            .output()
            .unwrap(),
    );
    for row in [
        "UiAction::ShellCloseTab",
        "ShellAction::Quit",
        "ShellAction::CloseTab",
        "ShellAction::CancelClose",
        "ShellAction::CloseAffectedTab",
        "ShellAction::DiscardClose",
        "ShellAction::SaveClose",
        "VariaxCommand::Undo",
        "VariaxCommand::Redo",
        "VariaxTransfer::Copy",
        "VariaxTransfer::Paste",
        "VariaxTransfer::Swap",
        "VariaxTransferBuffer::BankClipboard",
        "VariaxTransferBuffer::ModelSwap",
    ] {
        assert!(
            coverage.contains(&format!("| `{row}` | Implemented · `session` |")),
            "Missing row {row}"
        );
    }
}

#[test]
fn script_edits_multiple_tabs_undoes_and_redoes_paste_and_saves() {
    let fixture = Fixture::new();
    let output = success(fixture.script(
        r#"
# This file uses shell-style quoting, with no expansion or shell execution.
open variax library.l6c
variax edit --slot 1 0 --name 'Studio Draft'
variax edit --slot 1 0 --tuning-preset 'Drop D'
variax copy model
open variax "original model.vwm"
variax edit --author 'Offline Author'
tab 1
variax select 2 1
variax paste model --confirm
undo
variax extract 2 1 undone.vwm
redo
variax extract 2 1 redone.vwm
close --save-as 'edited copy.l6c'
save --confirm
quit
"#,
    ));
    for status in [
        "Undo applied.",
        "Redo applied.",
        "Closed tab 1.",
        "Session closed.",
    ] {
        assert!(output.contains(status), "{output}");
    }
    let mut original = EditorDocument::open(&fixture.path("library.l6c")).unwrap();
    original.select(2, 1).unwrap();
    assert_eq!(
        model(&fixture.path("undone.vwm")).as_bytes(),
        original.preset().as_bytes()
    );
    let mut edited = EditorDocument::open(&fixture.path("edited copy.l6c")).unwrap();
    edited.select(2, 1).unwrap();
    let pasted = model(&fixture.path("redone.vwm"));
    assert_eq!(edited.preset().as_bytes(), pasted.as_bytes());
    assert_eq!(pasted.name(), "Studio Draft");
    assert!(pasted.model(TUNING).unwrap().enabled);
    assert_eq!(pasted.parameter(TUNING, PITCH).unwrap().bits as i32, -2);
    edited.select(1, 0).unwrap();
    assert_eq!(edited.preset().as_bytes(), pasted.as_bytes());
    assert_eq!(fs::read(fixture.path("library.l6c")).unwrap(), COLLECTION);
    assert_eq!(
        model(&fixture.path("original model.vwm"))
            .metadata(PresetText::Author)
            .unwrap(),
        "Offline Author"
    );
}

#[test]
fn close_and_quit_refuse_dirty_tabs_until_explicit_confirmation() {
    let fixture = Fixture::new();
    let output = fixture.stdin(
        r#"
open variax "original model.vwm"
variax edit --name 'Private Draft'
close
close --cancel
open variax library.l6c
variax edit --bank-name 1 'Private Bank'
quit
quit --cancel
quit --discard
tab
quit --discard --confirm
"#,
    );
    let errors = failure(&output);
    assert!(errors.contains("Line 4: Unsaved changes"), "{errors}");
    assert!(errors.contains("Line 8: Unsaved changes"), "{errors}");
    assert!(
        errors.contains("Tab 1: \"Variax model: Private Draft\""),
        "{errors}"
    );
    assert!(
        errors.contains("Tab 2: \"Bank 2 name: Private Bank\""),
        "{errors}"
    );
    assert!(
        errors.contains("Line 10: Use --cancel, --discard --confirm"),
        "{errors}"
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    for status in [
        "Close cancelled.",
        "Quit cancelled.",
        " * 1 variax",
        ">* 2 variax",
        "Session closed.",
    ] {
        assert!(stdout.contains(status), "{stdout}");
    }
    assert_eq!(fs::read(fixture.path("original model.vwm")).unwrap(), MODEL);
    assert_eq!(fs::read(fixture.path("library.l6c")).unwrap(), COLLECTION);
    assert_eq!(fixture.path("recovery").read_dir().unwrap().count(), 0);

    let log_dir = fixture.path("app-data/logs");
    let entries: Vec<_> = log_dir.read_dir().unwrap().map(Result::unwrap).collect();
    let log = entries
        .iter()
        .find(|entry| entry.path().extension().is_some_and(|ext| ext == "jsonl"))
        .unwrap();
    let text = fs::read_to_string(log.path()).unwrap();
    for private in [
        "original model.vwm",
        "library.l6c",
        "Private Draft",
        "Private Bank",
        "--confirm",
    ] {
        assert!(!text.contains(private), "{text}");
    }
    assert!(text.contains("\"success\":false"), "{text}");
    if DEFAULT_LEVEL == Severity::Trace {
        for field in [
            "\"input\":\"cli\"",
            "\"id\":\"close_tab\"",
            "\"id\":\"close_affected_tab\"",
            "\"id\":\"discard_close\"",
            "\"id\":\"cancel_close\"",
            "\"disposition\":\"blocked\"",
            "\"endpoint\":\"variax\"",
            "\"parent_operation\":",
        ] {
            assert!(text.contains(field), "Missing {field} in {text}");
        }
    }
}

#[test]
fn dirty_eof_recovers_only_unsaved_tabs_without_modifying_sources() {
    let fixture = Fixture::new();
    let output = fixture.stdin(
        "open variax 'original model.vwm'\nvariax edit --name 'EOF Draft'\nopen variax library.l6c\nquit --cancel\n",
    );
    let errors = failure(&output);
    for expected in [
        "End of input.",
        "Tab 1: \"Variax model: EOF Draft\"",
        "Recovered tab 1 to ",
    ] {
        assert!(errors.contains(expected), "{errors}");
    }
    assert!(!errors.contains("Recovered tab 2"), "{errors}");
    let recovery_dir = fixture
        .path("recovery")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let recovered = recovery_dir.join("tab-1.vwm");
    assert_eq!(model(&recovered).name(), "EOF Draft");
    assert_eq!(recovery_dir.read_dir().unwrap().count(), 1);
    assert_eq!(fs::read(fixture.path("original model.vwm")).unwrap(), MODEL);
    assert_eq!(fs::read(fixture.path("library.l6c")).unwrap(), COLLECTION);
}

#[test]
fn failed_close_save_keeps_tabs_and_save_as_adopts_the_new_source() {
    let fixture = Fixture::new();
    let output = fixture.script(
        r#"
open variax 'original model.vwm'
open variax 'original model.vwm'
tab 1
variax edit --name First
tab 2
variax edit --name Second
quit --save --confirm
tab
close --save --confirm
close --save-as 'original model.vwm'
save-as second
variax edit --notes 'Save As adopted'
quit --save --confirm
"#,
    );
    let errors = failure(&output);
    assert!(errors.contains("The original changed on disk"), "{errors}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    for status in ["   1 variax", ">* 2 variax", "Session closed."] {
        assert!(stdout.contains(status), "{stdout}");
    }
    assert_eq!(model(&fixture.path("original model.vwm")).name(), "First");
    let second = model(&fixture.path("second.vwm"));
    assert_eq!(second.name(), "Second");
    assert_eq!(
        second.metadata(PresetText::Notes).unwrap(),
        "Save As adopted"
    );
    assert_eq!(fixture.path("recovery").read_dir().unwrap().count(), 0);
}

#[test]
fn new_slot_transfers_and_clean_eof_follow_the_document_contract() {
    let fixture = Fixture::new();
    let output = success(fixture.stdin(
        r#"
new variax bank new.vwb --author 'New Author'
variax edit --slot 0 0 --name Template
variax copy model-swap
variax select 0 1
variax swap model-swap --confirm
variax extract 0 1 swapped.vwm
variax replace 0 1 'original model.vwm' --confirm
variax select 0 0
variax copy bank
variax select 1 0
variax paste bank --confirm
close --save --confirm
"#,
    ));
    assert!(output.contains("Closed tab 1."), "{output}");
    let swapped = model(&fixture.path("swapped.vwm"));
    assert_eq!(swapped.name(), "Template");
    assert_eq!(swapped.metadata(PresetText::Author).unwrap(), "New Author");
    let document = EditorDocument::open(&fixture.path("new.vwb")).unwrap();
    let banks = document.banks().unwrap();
    assert_eq!(banks[0].presets()[0].name(), "Template");
    assert_eq!(banks[0].presets()[1].as_bytes(), MODEL);
    for (source, destination) in banks[0].presets().iter().zip(banks[1].presets()) {
        assert_eq!(source.as_bytes(), destination.as_bytes());
    }
}
