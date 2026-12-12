use crate::common;

use std::{fs, path::Path, process::Output};

use common::workbench_command;
use variax_workbench::{
    workbench_hd_bank_bundle::{Wb2Bank, Wb2Bundle, Wb2PresetRecord},
    workbench_hd_factory,
};

fn bundle_bytes() -> Vec<u8> {
    // Synthetic minimal WB2P with a PINF chunk and an empty LIST/PRST.
    let preset = b"FORM\0\0\0\x24WB2PPINF\0\0\0\x0c\0\0\0\x03\0\0\0\0\0\0\0\0LIST\0\0\0\x04PRST";
    let record = Wb2PresetRecord::parse(preset).unwrap();
    let bank = Wb2Bank::new(&[0; 12], std::array::from_fn(|_| record.clone())).unwrap();
    Wb2Bundle::new(&[0; 12], std::array::from_fn(|_| bank.clone()))
        .unwrap()
        .to_bytes()
        .unwrap()
}

fn cli(root: &Path, args: &[&str]) -> Output {
    workbench_command!("variax-workbench", root)
        .current_dir(root)
        .arg("workbench-hd")
        .args(args)
        .output()
        .unwrap()
}

fn ok(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn error(output: Output) -> String {
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

#[test]
fn factory_help_coverage_and_local_validation_use_shared_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let factory = workbench_hd_factory::path(root);
    let directory = factory.parent().unwrap();
    let help = ok(cli(root, &["--help"]));
    assert!(help.contains("workbench-hd factory DATA_DIR"));
    let coverage = ok(workbench_command!("variax-workbench", root)
        .arg("coverage")
        .output()
        .unwrap());
    assert!(coverage.contains("ShellAction::LoadWb2Factory"));
    assert!(error(cli(root, &["factory", "."])).contains("FactoryPresets.bun"));
    assert!(!directory.exists());

    fs::create_dir(directory).unwrap();
    fs::write(&factory, b"broken").unwrap();
    assert!(error(cli(root, &["factory", "."])).contains("truncated chunk"));
    let bundle = bundle_bytes();
    fs::write(&factory, &bundle).unwrap();
    let preview = ok(cli(root, &["factory", "."]));
    assert!(preview.contains("12 banks, 60 presets"));
    let slots: Vec<_> = preview.lines().skip(1).collect();
    assert_eq!(slots.len(), 60);
    for (index, line) in slots.into_iter().enumerate() {
        let bank = index / 5 + 1;
        let slot = index % 5 + 1;
        assert_eq!(line, format!("preset\t{bank}\t{slot}\t\"Unnamed preset\""));
    }
    assert_eq!(fs::read(factory).unwrap(), bundle);
}

#[test]
fn quit_requires_consent_and_reports_independent_fixed_file_outcomes() {
    use variax_workbench::workbench_hd_quit::{BASELINE, TUNINGS};
    let root = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let source_root = other.path().to_str().unwrap();
    let source = other.path().join("workbench-hd");
    let output = root.path().join("workbench-hd");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&output).unwrap();
    let baseline = bundle_bytes();
    let tunes = b"FORM\0\0\0\x18WBATTINF\0\0\0\x0c\0\0\0\x02\x81\x23\x45\x67\xfe\xdc\xba\x98";
    fs::write(source.join(BASELINE), &baseline).unwrap();
    fs::write(source.join(TUNINGS), tunes).unwrap();
    fs::write(output.join(BASELINE), b"existing baseline").unwrap();

    assert!(
        error(cli(
            root.path(),
            &["quit", ".", "--source-dir", source_root]
        ))
        .contains("--yes|--decline")
    );
    let decline = ok(cli(
        root.path(),
        &["quit", ".", "--source-dir", source_root, "--decline"],
    ));
    assert_eq!(decline.matches("Skipped (declined)").count(), 2);
    assert!(!output.join(TUNINGS).exists());

    let result = cli(
        root.path(),
        &["quit", ".", "--source-dir", source_root, "--yes"],
    );
    let lines = String::from_utf8_lossy(&result.stdout);
    assert!(!result.status.success());
    assert!(lines.contains("LastGuitarPresets.bun — Save failed"));
    assert!(lines.contains("AltTunings.dat — Saved"));
    assert_eq!(
        fs::read(output.join(BASELINE)).unwrap(),
        b"existing baseline"
    );
    let saved = fs::read(output.join(TUNINGS)).unwrap();
    assert!(
        variax_workbench::workbench_hd_tuning::UserTuningCollection::parse(&saved)
            .unwrap()
            .tunings
            .is_empty()
    );
    assert_eq!(fs::read(source.join(BASELINE)).unwrap(), baseline);
    assert_eq!(fs::read(source.join(TUNINGS)).unwrap(), tunes);
    let alias = cli(
        other.path(),
        &["quit", ".", "--source-dir", source_root, "--yes"],
    );
    assert!(!alias.status.success());
    assert_eq!(fs::read(source.join(TUNINGS)).unwrap(), tunes);
    #[cfg(unix)]
    {
        let linked_root = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&source, linked_root.path().join("workbench-hd")).unwrap();
        let alias = cli(
            linked_root.path(),
            &["quit", ".", "--source-dir", source_root, "--yes"],
        );
        assert!(!alias.status.success());
        assert_eq!(fs::read(source.join(TUNINGS)).unwrap(), tunes);
    }
}

#[test]
fn quit_reports_missing_or_invalid_sources_without_substituting_factory() {
    use variax_workbench::workbench_hd_quit::{BASELINE, TUNINGS};
    let root = tempfile::tempdir().unwrap();
    let factory = workbench_hd_factory::path(root.path());
    let directory = factory.parent().unwrap();
    fs::create_dir(directory).unwrap();
    fs::write(&factory, bundle_bytes()).unwrap();

    let missing = ok(cli(root.path(), &["quit", ".", "--yes"]));
    assert_eq!(missing.matches("no session source").count(), 2);
    fs::write(directory.join(TUNINGS), b"invalid").unwrap();
    let result = cli(root.path(), &["quit", ".", "--yes"]);
    assert!(!result.status.success());
    let lines = String::from_utf8_lossy(&result.stdout);
    assert!(lines.contains("LastGuitarPresets.bun — Skipped (no session source)"));
    assert!(lines.contains("AltTunings.dat — Skipped (invalid session source"));
    assert!(!directory.join(BASELINE).exists());
    assert_eq!(fs::read(directory.join(TUNINGS)).unwrap(), b"invalid");
}
