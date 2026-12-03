use super::*;
use crate::editor::tabs::Tabs;
use std::path::PathBuf;
use variax_workbench::workbench_hd_bank_bundle::{
    BANKS_PER_BUNDLE, PRESETS_PER_BANK, Wb2Bank, Wb2Bundle, Wb2PresetRecord,
};

pub(in crate::editor) const EMPTY_PRESET: &[u8] =
    b"FORM\0\0\0\x24WB2PPINF\0\0\0\x0c\0\0\0\x03\0\0\0\0\0\0\0\0LIST\0\0\0\x04PRST";

fn preset(name: &str) -> Vec<u8> {
    preset_with_parameters(name, &[])
}

pub(in crate::editor) fn editable_preset(name: &str) -> Vec<u8> {
    preset_with_parameters(name, &[(9, 0.0), (10, 0.5)])
}

fn preset_with_parameters(name: &str, parameters: &[(u32, f32)]) -> Vec<u8> {
    fn chunk(bytes: &mut Vec<u8>, id: &[u8; 4], payload: &[u8]) {
        bytes.extend_from_slice(id);
        bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        bytes.extend_from_slice(payload);
        if !payload.len().is_multiple_of(2) {
            bytes.push(0);
        }
    }

    let mut body = EMPTY_PRESET[8..32].to_vec();
    let mut prst = b"PRST".to_vec();
    let mut group = b"BODY".to_vec();
    for &(index, value) in parameters {
        let record: Vec<_> = [index, 1, value.to_bits()]
            .into_iter()
            .flat_map(u32::to_be_bytes)
            .collect();
        chunk(&mut group, b"PARM", &record);
    }
    chunk(&mut prst, b"LIST", &group);
    chunk(&mut body, b"LIST", &prst);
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

#[test]
fn synthetic_preset_bank_and_bundle_open_with_names_in_file_order() {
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
    let mut tabs = Tabs::default();
    let defaults = EditorDefaults {
        artwork: PathBuf::new(),
        preferences: None,
        startup_panel: None,
    };
    for (bytes, count) in [(presets[0].clone(), 1), (bank, 5), (bundle, 60)] {
        let tab = tabs
            .open(
                &FAMILY,
                &defaults,
                TabSource::File("fixture.unknown".into(), bytes),
            )
            .unwrap();
        let editor = &*tabs.entries[tabs.index(tab).unwrap()].editor;
        let preview = workbench_tab(editor);
        let expected: Vec<_> = (1..=count)
            .map(|index| format!("Fixture {index}"))
            .collect();
        assert_eq!(preview.file.as_ref().unwrap().names(), expected);
        let names: Vec<_> = (0..count)
            .map(|index| {
                let address =
                    PresetSlot::new(index / PRESETS_PER_BANK, index % PRESETS_PER_BANK).unwrap();
                preview.drafts.entry(address).unwrap().0
            })
            .collect();
        assert_eq!(names, expected);
        assert!(!editor.dirty());
        assert!(editor.can_save());
    }
}

fn workbench_tab(editor: &dyn FamilyTab) -> &WorkbenchHdTab {
    (editor as &dyn std::any::Any).downcast_ref().unwrap()
}

pub(in crate::editor) fn volume(editor: &dyn FamilyTab) -> f32 {
    let key = ParameterKey::new("BODY", 9).unwrap();
    let Some(ParameterValue::Float(value)) =
        workbench_tab(editor).drafts.active().unwrap().value(key)
    else {
        panic!("missing fixture volume");
    };
    value
}

pub(in crate::editor) fn volume_rect(editor: &dyn FamilyTab) -> egui::Rect {
    workbench_tab(editor).volume_rect.unwrap()
}

#[test]
fn save_notification_tracks_the_published_state_and_keeps_original_and_history() {
    let mut drafts = Drafts::parse(&editable_preset("Fixture")).unwrap();
    let key = ParameterKey::new("BODY", 9).unwrap();
    let trace = Operation::begin(Endpoint::WorkbenchHd);
    let apply = |drafts: &mut Drafts, action| {
        drafts
            .active_mut()
            .unwrap()
            .apply(action, WidgetInput::Other, &trace)
            .unwrap()
    };
    let edit = |value| Action::SetParameter {
        key,
        value: ParameterValue::Float(value),
    };
    apply(&mut drafts, edit(-5.0));
    apply(&mut drafts, edit(-10.0));
    apply(&mut drafts, Action::History(HistoryAction::Undo));
    let patches: Vec<_> = drafts.parameter_edits().collect();
    assert_eq!(patches.len(), 1);
    assert_eq!((patches[0].0, patches[0].1), (0, 0));
    assert_eq!(patches[0].2.len(), 2);
    assert_eq!(patches[0].2[0].value_bits, (-5.0_f32).to_bits());
    drafts.mark_saved();
    assert!(drafts.parameter_edits().next().is_none());
    apply(&mut drafts, Action::History(HistoryAction::Redo));
    assert_eq!(
        drafts.parameter_edits().next().unwrap().2[0].value_bits,
        (-10.0_f32).to_bits()
    );
    apply(
        &mut drafts,
        Action::History(HistoryAction::RevertToOriginal),
    );
    assert_eq!(
        drafts.parameter_edits().next().unwrap().2[0].value_bits,
        0.0_f32.to_bits()
    );
    apply(&mut drafts, Action::History(HistoryAction::Undo));
    assert_eq!(
        drafts.active().unwrap().value(key),
        Some(ParameterValue::Float(-10.0))
    );
}
