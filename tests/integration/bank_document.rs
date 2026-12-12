use variax_workbench::{
    bundle::BundleFile,
    document::EditorDocument,
    preset::{PresetFile, PresetText},
};

#[path = "../common/bank_history.rs"]
mod bank_history;
#[path = "../common/bank_matrix.rs"]
mod matrix;
use matrix::Cases;

fn chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    if !payload.len().is_multiple_of(2) {
        out.push(0xa7);
    }
    out
}

fn bundle(fixed: bool, replacement: Option<&[u8]>) -> Vec<u8> {
    let mut data = if fixed {
        b"L6BA".to_vec()
    } else {
        b"L6CO".to_vec()
    };
    data.extend(chunk(b"HEAD", &1u32.to_be_bytes()));
    data.extend(chunk(b"JUNK", b"root unknown"));
    for (i, count) in [0, 2, 3].into_iter().enumerate() {
        let mut bank = if fixed {
            b"BANK".to_vec()
        } else {
            b"FLDR".to_vec()
        };
        let mut info = vec![0; 68];
        for (n, c) in format!("Bank {i}").encode_utf16().enumerate() {
            info[4 + n * 2..6 + n * 2].copy_from_slice(&c.to_be_bytes());
        }
        bank.extend(chunk(b"BINF", &info));
        bank.extend(chunk(b"JUNK", b"bank unknown!"));
        for j in 0..count {
            let mut preset =
                PresetFile::parse(include_bytes!("../fixtures/synthetic-host-preset.vwm").to_vec())
                    .unwrap();
            preset.rename(&format!("Preset {i}:{j}")).unwrap();
            bank.extend_from_slice(if i == 2 && j == 1 {
                replacement.unwrap_or(preset.as_bytes())
            } else {
                preset.as_bytes()
            });
        }
        data.extend(chunk(b"LIST", &bank));
    }
    chunk(b"FORM", &data)
}

#[test]
fn bank_browsing_edits_history_and_save_copy_preserve_the_complete_container() {
    browsing_cases(&mut Cases::default());
}

fn browsing_cases(cases: &mut Cases) {
    for fixed in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("source");
        let copy = directory.path().join("copy");
        let bytes = bundle(fixed, None);
        std::fs::write(&original, &bytes).unwrap();
        cases.add(fixed, "open", (), &bytes);
        let mut doc = EditorDocument::open(&original).unwrap();
        assert_eq!(doc.selection(), Some((1, 0)));
        assert_eq!(doc.extension(), if fixed { "vwb" } else { "l6c" });
        assert_eq!(doc.banks().unwrap().len(), 3);
        cases.add(fixed, "select", (2, 1), doc.as_bytes());
        doc.select(2, 1).unwrap();
        assert!(!doc.is_dirty());
        assert!(!doc.can_undo());
        cases.add(fixed, "select", (0, 0), doc.as_bytes());
        assert!(doc.select(0, 0).is_err());
        assert_eq!(doc.selection(), Some((2, 1)));
        cases.add(fixed, "rename-model", (2, 1, "Replacement"), doc.as_bytes());
        doc.apply(|p| p.rename("Replacement")).unwrap();
        let renamed = doc.preset().clone();
        assert_eq!(doc.as_bytes(), bundle(fixed, Some(renamed.as_bytes())));
        cases.add(fixed, "select", (1, 1), doc.as_bytes());
        doc.select(1, 1).unwrap();
        cases.add(fixed, "rename-model", (1, 1, "Other edit"), doc.as_bytes());
        doc.apply(|p| p.rename("Other edit")).unwrap();
        cases.add(fixed, "undo", (), doc.as_bytes());
        doc.undo();
        assert_eq!(doc.as_bytes(), bundle(fixed, Some(renamed.as_bytes())));
        cases.add(fixed, "redo", (), doc.as_bytes());
        doc.redo();
        assert_eq!(doc.preset().name(), "Other edit");
        cases.add(fixed, "select", (2, 1), doc.as_bytes());
        doc.select(2, 1).unwrap();
        assert_eq!(doc.preset().name(), "Replacement");
        doc.begin_gesture();
        for value in [3f32, 4., 5.] {
            cases.add(
                fixed,
                "set-parameter",
                (2, 1, 0x02010001, 0x200000, 1, value.to_bits()),
                doc.as_bytes(),
            );
            doc.apply(|p| p.set_parameter(0x02010001, 0x200000, 1, value.to_bits()))
                .unwrap();
        }
        doc.end_gesture();
        cases.add(fixed, "undo", (), doc.as_bytes());
        doc.undo();
        assert_eq!(doc.preset().as_bytes(), renamed.as_bytes());
        let before = doc.as_bytes().to_vec();
        cases.add(
            fixed,
            "compound-model-edit",
            (2, 1, "Partial", 0x02010001, 0x200000, 1, 100f32.to_bits()),
            &before,
        );
        assert!(
            doc.apply(|p| {
                p.rename("Partial")?;
                p.set_parameter(0x02010001, 0x200000, 1, 100f32.to_bits())
            })
            .is_err()
        );
        assert_eq!(doc.as_bytes(), before);
        cases.add(fixed, "save-copy", "new", &before);
        doc.save_copy(&copy).unwrap();
        assert!(!doc.is_dirty());
        assert_eq!(std::fs::read(&original).unwrap(), bytes);
        assert_eq!(std::fs::read(&copy).unwrap(), before);
        cases.add(fixed, "rename-model", (2, 1, "Unsaved"), doc.as_bytes());
        doc.apply(|p| p.rename("Unsaved")).unwrap();
        cases.add(fixed, "save-copy", "existing", doc.as_bytes());
        assert!(doc.save_copy(&copy).is_err());
        assert!(doc.is_dirty());
        assert_eq!(std::fs::read(&copy).unwrap(), before);
    }
}

#[test]
fn resized_replacement_preserves_unknown_chunks_padding_and_following_presets() {
    resize_cases(&mut Cases::default());
}

fn resize_cases(cases: &mut Cases) {
    for fixed in [true, false] {
        let bytes = bundle(fixed, None);
        cases.add(fixed, "parse", (), &bytes);
        let mut file = BundleFile::parse(bytes).unwrap();
        let mut replacement = file.banks()[2].presets()[1].as_bytes().to_vec();
        replacement.extend(chunk(b"XTRA", b"odd private extension"));
        let length = (replacement.len() - 8) as u32;
        replacement[4..8].copy_from_slice(&length.to_be_bytes());
        let preset = PresetFile::parse(replacement.clone()).unwrap();
        cases.add(fixed, "replace", (2, 1, preset.as_bytes()), file.as_bytes());
        file.replace(2, 1, &preset).unwrap();
        assert_eq!(file.as_bytes(), bundle(fixed, Some(&replacement)));
        assert_eq!(file.banks()[2].presets()[2].name(), "Preset 2:2");
        let before = file.as_bytes().to_vec();
        cases.add(fixed, "replace", (9, 0, preset.as_bytes()), &before);
        assert!(file.replace(9, 0, &preset).is_err());
        assert_eq!(file.as_bytes(), before);
    }
}

#[test]
fn unsupported_containers_and_empty_edit_documents_fail_without_modifying_sources() {
    unsupported_cases(&mut Cases::default());
}

fn unsupported_cases(cases: &mut Cases) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    let mut little = bundle(true, None);
    little[..4].copy_from_slice(b"RIFF");
    let mut other = bundle(true, None);
    other[8..12].copy_from_slice(b"L6XX");
    for bytes in [little, other, chunk(b"FORM", b"L6BA")] {
        cases.add(true, "open", (), &bytes);
        std::fs::write(&path, &bytes).unwrap();
        assert!(EditorDocument::open(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn legacy_electric_targets_share_synthetic_file_structure_and_edits() {
    legacy_target_cases(&mut Cases::default());
}

fn legacy_target_cases(cases: &mut Cases) {
    use variax_workbench::firmware::{VARIAX_300_600_PRODUCT_ID, VARIAX_500_700_PRODUCT_ID};

    // The first synthetic chunk is PINF. Its target follows the layout word.
    const TARGET: std::ops::Range<usize> = 24..28;
    for fixture in [
        include_bytes!("../fixtures/synthetic-host-preset.vwm").as_slice(),
        include_bytes!("../fixtures/editor-preset.vwm").as_slice(),
    ] {
        assert_eq!(&fixture[12..16], b"PINF");
        let mut baseline = PresetFile::parse(fixture.to_vec()).unwrap();
        assert_eq!(baseline.device_id(), VARIAX_300_600_PRODUCT_ID);
        let mut retagged = fixture.to_vec();
        retagged[TARGET].copy_from_slice(&VARIAX_500_700_PRODUCT_ID.to_be_bytes());
        let mut legacy = PresetFile::parse(retagged.clone()).unwrap();
        assert_eq!(legacy.device_id(), VARIAX_500_700_PRODUCT_ID);
        assert!(legacy.is_legacy_electric() && baseline.is_legacy_electric());
        assert_eq!(legacy.as_bytes(), retagged);
        assert_eq!(legacy.device_version(), baseline.device_version());
        assert_eq!(legacy.models(), baseline.models());

        baseline.rename("Shared synthetic").unwrap();
        legacy.rename("Shared synthetic").unwrap();
        let mut expected = baseline.as_bytes().to_vec();
        expected[TARGET].copy_from_slice(&VARIAX_500_700_PRODUCT_ID.to_be_bytes());
        assert_eq!(legacy.as_bytes(), expected);

        for fixed in [true, false] {
            let bytes = bundle(fixed, Some(&expected));
            cases.add(fixed, "parse", (), &bytes);
            let parsed = BundleFile::parse(bytes.clone()).unwrap();
            let presets = parsed.banks()[2].presets();
            assert_eq!(presets[0].device_id(), VARIAX_300_600_PRODUCT_ID);
            assert_eq!(presets[1].as_bytes(), legacy.as_bytes());
            assert_eq!(parsed.as_bytes(), bytes);
        }
    }
}

fn historical_cases() -> Cases {
    let mut cases = Cases::default();
    browsing_cases(&mut cases);
    resize_cases(&mut cases);
    unsupported_cases(&mut cases);
    legacy_target_cases(&mut cases);
    for bytes in bank_history::rejected_inputs() {
        cases.add(true, "parse", (), &bytes);
        assert!(BundleFile::parse(bytes).is_err());
    }
    for (fixed, bytes) in [
        (
            true,
            include_bytes!("../fixtures/synthetic-bank.vwb").as_slice(),
        ),
        (
            false,
            include_bytes!("../fixtures/synthetic-collection.l6c").as_slice(),
        ),
    ] {
        cases.add(fixed, "parse", (), bytes);
        assert_eq!(BundleFile::parse(bytes.to_vec()).unwrap().as_bytes(), bytes);
    }
    historical_bundle_unit_cases(&mut cases);
    cases
}

fn historical_bundle_unit_cases(cases: &mut Cases) {
    use bank_history::{
        FIXED_BANK_ACCEPTED_NAME, FIXED_BANK_REJECTED_NAMES, FIXED_BANK_RENAME_INDEX,
        FORM_ROUNDTRIP_NAME, RESIZE_BANK_INDEX, SINGLE_SLOT_EDIT, WORKBENCH_PATCH_FORMS,
        example_with_patch_kind, two_slot_replacements,
    };

    let embedded = WORKBENCH_PATCH_FORMS.map(|kind| (kind, FORM_ROUNDTRIP_NAME));
    for (kind, name) in embedded.into_iter().chain([(*b"L6PA", SINGLE_SLOT_EDIT)]) {
        let bytes = example_with_patch_kind(kind);
        cases.add(true, "parse", (), &bytes);
        let mut file = BundleFile::parse(bytes).unwrap();
        let mut replacement = file.banks()[0].presets()[0].clone();
        replacement.rename(name).unwrap();
        cases.add(
            true,
            "replace",
            (0, 0, replacement.as_bytes()),
            file.as_bytes(),
        );
        file.replace(0, 0, &replacement).unwrap();
        cases.add(true, "parse", (), file.as_bytes());
        let reopened = BundleFile::parse(file.as_bytes().to_vec()).unwrap();
        assert_eq!(
            reopened.banks()[0].presets()[0].as_bytes(),
            replacement.as_bytes()
        );
        if name == SINGLE_SLOT_EDIT {
            cases.add(
                true,
                "replace",
                (0, 4, replacement.as_bytes()),
                file.as_bytes(),
            );
            assert!(file.replace(0, 4, &replacement).is_err());
        }
    }

    let bank =
        BundleFile::parse(include_bytes!("../fixtures/synthetic-bank.vwb").to_vec()).unwrap();
    for (name, accepted) in FIXED_BANK_REJECTED_NAMES
        .map(|name| (name, false))
        .into_iter()
        .chain([(FIXED_BANK_ACCEPTED_NAME, true)])
    {
        let mut document =
            EditorDocument::from_bundle(bank.clone(), "synthetic-bank.vwb".into()).unwrap();
        document.select_bank(FIXED_BANK_RENAME_INDEX).unwrap();
        cases.add(
            true,
            "rename-bank",
            (FIXED_BANK_RENAME_INDEX, name),
            bank.as_bytes(),
        );
        assert_eq!(document.rename_selected_bank(name).is_ok(), accepted);
    }

    let collection =
        BundleFile::parse(include_bytes!("../fixtures/synthetic-collection.l6c").to_vec()).unwrap();
    let [first, second] = two_slot_replacements(&collection);
    // The BundleFile unit test exercises this exact two-slot transaction.
    cases.add(
        false,
        "replace-models",
        (
            RESIZE_BANK_INDEX,
            [(0, first.as_bytes()), (1, second.as_bytes())],
        ),
        collection.as_bytes(),
    );
}
