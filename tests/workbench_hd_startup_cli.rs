mod common;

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
