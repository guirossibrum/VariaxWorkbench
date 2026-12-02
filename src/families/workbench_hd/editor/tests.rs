use super::*;
use crate::editor::{Workbench, parse_options, tabs::Tabs};
use std::{fs, path::PathBuf};
use variax_workbench::workbench_hd_bank_bundle::{
    BANKS_PER_BUNDLE, PRESETS_PER_BANK, Wb2Bank, Wb2Bundle, Wb2PresetRecord,
};

pub(in crate::editor) const EMPTY_PRESET: &[u8] =
    b"FORM\0\0\0\x24WB2PPINF\0\0\0\x0c\0\0\0\x03\0\0\0\0\0\0\0\0LIST\0\0\0\x04PRST";

fn preset(name: &str) -> Vec<u8> {
    fn chunk(bytes: &mut Vec<u8>, id: &[u8; 4], payload: &[u8]) {
        bytes.extend_from_slice(id);
        bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        bytes.extend_from_slice(payload);
        if !payload.len().is_multiple_of(2) {
            bytes.push(0);
        }
    }

    let mut body = EMPTY_PRESET[8..].to_vec();
    let mut meta = b"META".to_vec();
    let mut name = name.as_bytes().to_vec();
    name.push(0);
    chunk(&mut meta, b"INAM", &name);
    chunk(&mut body, b"LIST", &meta);
    let mut bytes = Vec::new();
    chunk(&mut bytes, b"FORM", &body);
    bytes
}

#[test]
fn claims_require_the_wb2_form_type() {
    assert_eq!(FAMILY.info().extensions, ["whd", "bnk", "bun"]);
    for bytes in [
        b"FORM\0\0\0\x04WB2P",
        b"FORM\0\0\0\x04WB2K",
        b"FORM\0\0\0\x04WB2B",
    ] {
        assert!(FAMILY.claims(bytes));
    }
    for bytes in [
        &b"H5EP"[..],
        b"FORM\0\0\0\x04H5EP",
        b"LIST\0\0\0\x04WB2P",
        b"FORM\0\0\0\x04WB2",
        b"FORM\0\0\0\x04WB2A",
    ] {
        assert!(!FAMILY.claims(bytes));
    }
}

fn synthetic_files() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let presets: Vec<_> = (1..=BANKS_PER_BUNDLE * PRESETS_PER_BANK)
        .map(|index| preset(&format!("Fixture {index}")))
        .collect();
    let head = [0; 12];
    let banks = std::array::from_fn(|bank| {
        let records = std::array::from_fn(|slot| {
            Wb2PresetRecord::parse(&presets[bank * PRESETS_PER_BANK + slot]).unwrap()
        });
        Wb2Bank::new(&head, records).unwrap()
    });
    let bank = banks[0].to_bytes().unwrap();
    let bundle = Wb2Bundle::new(&head, banks).unwrap().to_bytes().unwrap();
    (presets[0].clone(), bank, bundle)
}

#[test]
fn synthetic_preset_bank_and_bundle_open_with_names_in_file_order() {
    let (preset, bank, bundle) = synthetic_files();
    let mut tabs = Tabs::default();
    let defaults = EditorDefaults {
        artwork: PathBuf::new(),
        preferences: None,
        startup_panel: None,
    };
    for (bytes, count) in [(preset, 1), (bank, 5), (bundle, 60)] {
        let tab = tabs
            .open(
                &FAMILY,
                &defaults,
                TabSource::File("fixture.unknown".into(), bytes),
            )
            .unwrap();
        let editor = &*tabs.entries[tabs.index(tab).unwrap()].editor;
        let preview = (editor as &dyn std::any::Any)
            .downcast_ref::<WorkbenchHdTab>()
            .unwrap();
        let expected: Vec<_> = (1..=count)
            .map(|index| format!("Fixture {index}"))
            .collect();
        assert_eq!(preview.names, expected);
        assert!(!editor.dirty());
        assert!(!editor.can_save());
    }
}

#[test]
fn new_tab_previews_the_local_factory_bundle_loaded_at_app_startup() {
    let (preset, _, bundle) = synthetic_files();
    let root = tempfile::tempdir().unwrap();
    let factory = variax_workbench::workbench_hd_factory::path(root.path());
    fs::create_dir(factory.parent().unwrap()).unwrap();
    fs::write(&factory, &bundle).unwrap();
    let local_preset = root.path().join("local.whd");
    fs::write(&local_preset, preset).unwrap();
    let options = parse_options(
        [
            "--data-dir".into(),
            root.path().display().to_string(),
            local_preset.display().to_string(),
        ],
        root.path(),
    )
    .unwrap();
    let mut app = Workbench::from_options(&egui::Context::default(), options);
    app.new_tab(&FAMILY);

    let preview = |index: usize| {
        let entry = &app.tabs.entries[index];
        let editor = (entry.editor.as_ref() as &dyn std::any::Any)
            .downcast_ref::<WorkbenchHdTab>()
            .unwrap();
        (entry, editor)
    };
    let (entry, editor) = preview(0);
    assert_eq!(entry.file.as_deref(), Some(local_preset.as_path()));
    assert_eq!(editor.names, ["Fixture 1"]);

    let (entry, editor) = preview(1);
    let expected: Vec<_> = (1..=60).map(|index| format!("Fixture {index}")).collect();
    assert_eq!(editor.names, expected);
    assert!(entry.file.is_none());
    assert!(!editor.can_save());
    assert!(!editor.dirty());
    assert_eq!(fs::read(factory).unwrap(), bundle);
}
