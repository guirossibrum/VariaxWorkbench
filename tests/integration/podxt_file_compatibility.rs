//! Offline matrix for the admitted PODxt editor file operations (#574).
use crate::common;

use common::workbench_command;
use std::{fs, path::Path};
use variax_workbench::pod_preset::{
    BassPodCollection, Library, PodBundleLibrary, PodTone, parse_podxt_editor_draft,
    pod_bundle_from_tones, replace_podxt_draft_tone, save_podxt_draft_copy, save_podxt_draft_open,
};

const OPAQUE: &[u8] = b"XTRA\0\0\0\x0cunknown-data";

fn with_unknown(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.extend_from_slice(OPAQUE);
    let length = u32::try_from(bytes.len() - 8).unwrap();
    bytes[4..8].copy_from_slice(&length.to_be_bytes());
    bytes
}

fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let tone = PodTone::new_podxt_tone("Matrix Tone").unwrap();
    let tone = PodTone::parse(with_unknown(tone.as_bytes().to_vec())).unwrap();
    let bundle = pod_bundle_from_tones(false, &[("Set", vec![tone.clone()])]).unwrap();
    let collection = with_unknown(bundle.as_bytes().to_vec());
    let mut fixed = variax_workbench::pod_preset::new_podxt_bundle(true).unwrap();
    fixed.replace_entry(0, tone.as_bytes().to_vec()).unwrap();
    vec![
        ("l6t", tone.as_bytes().to_vec()),
        ("l6c", collection.clone()),
        ("vwb", collection),
        ("vwb", with_unknown(fixed.as_bytes().to_vec())),
    ]
}

fn open(bytes: &[u8]) -> (Library, Option<PodBundleLibrary>) {
    let (library, bundle, retagged) = parse_podxt_editor_draft(bytes.to_vec()).unwrap();
    assert!(!retagged);
    (library, bundle)
}

fn edited(library: &mut Library, bundle: &mut Option<PodBundleLibrary>) -> Vec<u8> {
    let mut tone = library.tone(0).unwrap().clone();
    tone.rename("Matrix Edited").unwrap();
    replace_podxt_draft_tone(library, bundle, 0, tone.as_bytes().to_vec()).unwrap();
    bundle.as_ref().map_or_else(
        || library.tone(0).unwrap().as_bytes().to_vec(),
        |bundle| bundle.as_bytes().to_vec(),
    )
}

#[test]
fn admitted_open_save_save_as_import_and_export_preserve_unknown_chunks() {
    for (extension, original) in fixtures() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join(format!("input.{extension}"));
        let copy = root.path().join(format!("copy.{extension}"));
        let export = root.path().join("list.html");
        fs::write(&source, &original).unwrap();
        let (mut library, mut bundle) = open(&fs::read(&source).unwrap());
        assert!(
            library
                .tone(0)
                .unwrap()
                .as_bytes()
                .windows(OPAQUE.len())
                .any(|w| w == OPAQUE),
            "{extension} import"
        );
        if let Some(bundle) = &bundle {
            assert_eq!(bundle.as_bytes(), original);
        }
        let expected = edited(&mut library, &mut bundle);
        assert_eq!(
            expected
                .windows(OPAQUE.len())
                .filter(|w| *w == OPAQUE)
                .count(),
            if extension == "l6t" { 1 } else { 2 }
        );
        save_podxt_draft_copy(&mut library, bundle.as_mut(), 0, &copy).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), expected, "{extension} Save As");
        assert_eq!(fs::read(&source).unwrap(), original);
        assert!(save_podxt_draft_copy(&mut library, bundle.as_mut(), 0, &copy).is_err());
        assert_eq!(fs::read(&copy).unwrap(), expected);
        // Save uses the original imported baseline, so use a fresh edit state.
        let (mut library, mut bundle) = open(&original);
        let expected = edited(&mut library, &mut bundle);
        save_podxt_draft_open(&mut library, bundle.as_mut(), 0, &source).unwrap();
        assert_eq!(fs::read(&source).unwrap(), expected, "{extension} Save");
        let (reopened, reopened_bundle) = open(&expected);
        assert_eq!(reopened.tone(0).unwrap().name(), "Matrix Edited");
        if let Some(bundle) = reopened_bundle {
            let extracted = root.path().join("exported.l6t");
            bundle.tone(0, 0).unwrap().save_copy(&extracted).unwrap();
            assert_eq!(
                fs::read(&extracted).unwrap(),
                reopened.tone(0).unwrap().as_bytes()
            );
            bundle.save_html(&export).unwrap();
        } else {
            reopened.tone(0).unwrap().save_html(&export).unwrap();
        }
        assert!(
            fs::read_to_string(&export)
                .unwrap()
                .contains("Matrix Edited")
        );
        assert_eq!(
            fs::read(&source).unwrap(),
            expected,
            "{extension} export changed source"
        );
    }
}

fn wrong_target(mut bytes: Vec<u8>, target: u32) -> Vec<u8> {
    let pinf = bytes
        .windows(4)
        .position(|window| window == b"PINF")
        .unwrap();
    bytes[pinf + 12..pinf + 16].copy_from_slice(&target.to_be_bytes());
    bytes
}

// Compare full member spans as well as the opaque sibling of the bank list.
fn check_librarian_row(
    bundle: &PodBundleLibrary,
    path: &Path,
    row: &str,
    folders: &[(&str, &[&PodTone])],
) {
    let output = path.with_file_name(format!(
        "{row}.{}",
        path.extension().unwrap().to_str().unwrap()
    ));
    bundle.save_copy(&output).unwrap();
    let bytes = fs::read(output).unwrap();
    let reopened = PodBundleLibrary::parse(bytes).unwrap();
    let opaque_members = folders.iter().map(|(_, tones)| tones.len()).sum::<usize>();
    assert_eq!(
        reopened
            .as_bytes()
            .windows(OPAQUE.len())
            .filter(|bytes| *bytes == OPAQUE)
            .count(),
        1 + opaque_members,
        "{row}"
    );
    assert_eq!(reopened.bank_count(), folders.len(), "{row}");
    for (bank, (name, tones)) in folders.iter().enumerate() {
        assert_eq!(reopened.bank_name(bank), Some(*name), "{row}");
        assert_eq!(reopened.preset_count(bank), Some(tones.len()), "{row}");
        for (slot, tone) in tones.iter().enumerate() {
            assert_eq!(
                reopened.tone(bank, slot).unwrap().as_bytes(),
                tone.as_bytes(),
                "{row}"
            );
        }
    }
}

#[test]
fn librarian_splice_matrix_round_trips_opaque_chunks() {
    let first = PodTone::new_podxt_tone("First").unwrap();
    let second = PodTone::new_podxt_tone("Second").unwrap();
    let first = PodTone::parse(with_unknown(first.as_bytes().to_vec())).unwrap();
    let second = PodTone::parse(with_unknown(second.as_bytes().to_vec())).unwrap();

    for (extension, fixed) in [("l6c", false), ("vwb", false), ("vwb", true)] {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join(format!("library.{extension}"));
        let bundle =
            pod_bundle_from_tones(false, &[("Set", vec![first.clone(), second.clone()])]).unwrap();
        let mut original = with_unknown(bundle.as_bytes().to_vec());
        if fixed {
            // The reader accepts a minimal fixed BANK; the full device bundle
            // constructor requires all 299 slots.
            original[8..12].copy_from_slice(b"L6BA");
            let folder = original.windows(4).position(|tag| tag == b"FLDR").unwrap();
            original[folder..folder + 4].copy_from_slice(b"BANK");
        }
        fs::write(&source, &original).unwrap();
        let mut bundle = PodBundleLibrary::parse(fs::read(&source).unwrap()).unwrap();
        if fixed {
            let mut locked = bundle.clone();
            assert!(locked.duplicate_entry(0, 0).is_err());
            assert!(locked.remove_entry(0, 0).is_err());
            assert!(locked.add_folder("New").is_err());
            assert_eq!(locked.as_bytes(), original);
            locked.move_entry(0, 1, 0).unwrap();
            check_librarian_row(
                &locked,
                &source,
                "fixed-reorder",
                &[("Set", &[&second, &first])],
            );
            bundle.unlock().unwrap();
            check_librarian_row(&bundle, &source, "unlock", &[("Set", &[&first, &second])]);
        }

        bundle.duplicate_entry(0, 0).unwrap();
        check_librarian_row(
            &bundle,
            &source,
            "duplicate",
            &[("Set", &[&first, &first, &second])],
        );

        bundle.remove_entry(0, 0).unwrap();
        check_librarian_row(&bundle, &source, "remove", &[("Set", &[&first, &second])]);

        bundle.move_entry(0, 1, 0).unwrap();
        check_librarian_row(&bundle, &source, "reorder", &[("Set", &[&second, &first])]);

        bundle.add_folder("New").unwrap();
        check_librarian_row(
            &bundle,
            &source,
            "add-folder",
            &[("Set", &[&second, &first]), ("New", &[])],
        );

        bundle.rename_folder(1, "Renamed").unwrap();
        check_librarian_row(
            &bundle,
            &source,
            "rename-folder",
            &[("Set", &[&second, &first]), ("Renamed", &[])],
        );

        bundle.move_folder(1, 0).unwrap();
        check_librarian_row(
            &bundle,
            &source,
            "move-folder",
            &[("Renamed", &[]), ("Set", &[&second, &first])],
        );

        bundle.delete_folder(0).unwrap();
        check_librarian_row(
            &bundle,
            &source,
            "delete-folder",
            &[("Set", &[&second, &first])],
        );
        assert_eq!(fs::read(source).unwrap(), original);

        for target in [0x0007_0004, 0xdead_beef, 0x0003_000b] {
            // The bundle also contains a valid guitar tone. Refuse the entire
            // editable bundle even when just one member targets another device.
            assert!(PodBundleLibrary::parse(wrong_target(original.clone(), target)).is_err());
        }
    }
}

#[test]
fn wrong_target_cannot_be_imported_or_produce_a_saved_or_exported_file() {
    for (extension, original) in fixtures() {
        for target in [0x0007_0004, 0xdead_beef] {
            let root = tempfile::tempdir().unwrap();
            let input = wrong_target(original.clone(), target);
            let source = root.path().join(format!("wrong.{extension}"));
            fs::write(&source, &input).unwrap();
            assert!(
                parse_podxt_editor_draft(fs::read(&source).unwrap()).is_err(),
                "{extension} {target:08x}"
            );
            assert_eq!(fs::read(&source).unwrap(), input);
            assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        }
    }
    let hd = include_bytes!("../fixtures/hd500x-next-fx-defaults-v1/before-ocfz-file-slot5-be.h5e");
    assert!(parse_podxt_editor_draft(hd.to_vec()).is_err());
    assert!(
        parse_podxt_editor_draft(include_bytes!("../fixtures/editor-preset.vwm").to_vec()).is_err()
    );
}

#[test]
fn bass_live_individual_open_and_import_translate_without_changing_source() {
    let (_, original) = fixtures()
        .into_iter()
        .find(|(ext, _)| *ext == "l6t")
        .unwrap();
    let input = wrong_target(original, 0x0003_000b);
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("bass.l6t");
    fs::write(&source, &input).unwrap();
    let (tone, translated) = PodTone::import_editor_tone(input.clone()).unwrap();
    assert!(
        translated,
        "individual import must create an untitled translated draft"
    );
    assert_eq!(tone.device_id(), 0x0003_000a);
    assert!(tone.as_bytes().windows(OPAQUE.len()).any(|w| w == OPAQUE));
    let (opened, bundle, retagged) = parse_podxt_editor_draft(input.clone()).unwrap();
    assert!(
        retagged,
        "individual open must detach the original filename"
    );
    assert!(bundle.is_none());
    let initialized = opened.tone(0).unwrap();
    assert_eq!(initialized.device_id(), tone.device_id());
    assert!(!opened.is_dirty(0));
    for original in tone.models() {
        let retained = initialized
            .models()
            .iter()
            .find(|model| model.slot == original.slot)
            .unwrap();
        assert_eq!(
            (retained.model_id, retained.enabled),
            (original.model_id, original.enabled)
        );
        for parameter in &original.parameters {
            assert!(retained.parameters.contains(parameter));
        }
    }
    assert!(
        initialized
            .as_bytes()
            .windows(OPAQUE.len())
            .any(|w| w == OPAQUE)
    );
    let script = root.path().join("session.txt");
    let copy = root.path().join("translated.l6t");
    fs::write(
        &script,
        format!(
            "open podxt {}\npodxt open {}\nsave-as {}\nquit\n",
            source.display(),
            source.display(),
            copy.display()
        ),
    )
    .unwrap();
    let output = workbench_command!("variax-workbench", root.path().join("app-data"))
        .arg("session")
        .arg(&script)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text.matches("models in this tone are not supported")
            .count(),
        2,
        "{text}"
    );
    assert_eq!(fs::read(&source).unwrap(), input);
    assert_eq!(
        PodTone::parse(fs::read(copy).unwrap()).unwrap().device_id(),
        0x0003_000a
    );
}

#[test]
fn bass_collection_member_browsing_and_translation_keep_the_collection() {
    for (extension, original) in fixtures().into_iter().filter(|(ext, _)| *ext != "l6t") {
        let input = wrong_target(original, 0x0003_000b);
        let collection = BassPodCollection::parse(&input).unwrap();
        let member = collection.member(0, 0).unwrap();
        let (tone, translated) = PodTone::import_editor_tone(member.to_vec()).unwrap();
        assert!(translated);
        assert_eq!(tone.device_id(), 0x3000a);
        // The editable collection API still refuses foreign members.
        assert!(PodBundleLibrary::parse(input.clone()).is_err());
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join(format!("bass.{extension}"));
        let result = root.path().join("converted.l6t");
        let script = root.path().join("session.txt");
        fs::write(&source, &input).unwrap();
        fs::write(&script, format!("new podxt tone initial.l6t\npodxt collection-list {}\npodxt collection-open {} 1:1\nsave-as {}\nquit\n", source.display(), source.display(), result.display())).unwrap();
        let output = workbench_command!("variax-workbench", root.path().join("app-data"))
            .arg("session")
            .arg(&script)
            .current_dir(root.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{extension}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout).unwrap();
        let first = text.find("not the original collection").unwrap();
        let second = text.find("models in this tone are not supported").unwrap();
        assert!(first < second, "{text}");
        assert!(text.contains("1:1"));
        assert_eq!(fs::read(&source).unwrap(), input);
        assert_eq!(
            PodTone::parse(fs::read(result).unwrap())
                .unwrap()
                .device_id(),
            0x3000a
        );
    }
}

fn assert_protected(root: &Path, extension: &str, original: &[u8]) {
    let source = root.join(format!("original.{extension}"));
    fs::write(&source, original).unwrap();
    let (mut library, mut bundle) = open(original);
    let expected = edited(&mut library, &mut bundle);
    assert!(
        save_podxt_draft_open(&mut library, bundle.as_mut(), 0, &source).is_err(),
        "{}",
        source.display()
    );
    assert_eq!(fs::read(&source).unwrap(), original);
    if let Some(bundle) = &mut bundle {
        assert!(
            variax_workbench::pod_preset::save_open_podxt_draft_bundle(
                &mut library,
                bundle,
                &source
            )
            .is_err()
        );
    } else {
        assert!(
            variax_workbench::pod_preset::save_open_podxt_tone(&mut library, 0, &source, false)
                .is_err()
        );
    }
    assert_eq!(fs::read(&source).unwrap(), original);
    let copy = root.parent().unwrap().join(format!("copy-{extension}.bin"));
    save_podxt_draft_copy(&mut library, bundle.as_mut(), 0, &copy).unwrap();
    assert_eq!(fs::read(copy).unwrap(), expected);
}

#[test]
fn save_refuses_protected_backup_capture_vendor_and_installer_sources() {
    for (extension, original) in fixtures() {
        for name in [
            "backup",
            "backups",
            "logs",
            "capture",
            "captures",
            "vendor",
            "extracted",
            "installers",
            "firmware",
        ] {
            let root = tempfile::tempdir().unwrap();
            let protected = root.path().join(name);
            fs::create_dir(&protected).unwrap();
            assert_protected(&protected, extension, &original);
        }
        let root = tempfile::tempdir().unwrap();
        let protected = root.path().join("manifest-protected");
        fs::create_dir(&protected).unwrap();
        fs::write(protected.join("MANIFEST.sha256"), b"synthetic manifest\n").unwrap();
        assert_protected(&protected, extension, &original);
    }
}

#[test]
fn cli_open_edit_save_and_save_as_cover_each_format_without_losing_unknowns() {
    for (extension, original) in fixtures() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join(format!("input.{extension}"));
        let copy = root.path().join(format!("copy.{extension}"));
        let script = root.path().join("session.txt");
        fs::write(&source, &original).unwrap();
        fs::write(
            &script,
            format!(
                "open podxt {}\npodxt edit --name 'CLI Matrix'\nsave --confirm\nsave-as {}\nquit\n",
                source.display(),
                copy.display()
            ),
        )
        .unwrap();
        let output = workbench_command!("variax-workbench", root.path().join("app-data"))
            .arg("session")
            .arg(&script)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{extension}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let saved = fs::read(&source).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), saved, "{extension} Save As");
        assert_eq!(open(&saved).0.tone(0).unwrap().name(), "CLI Matrix");
        assert_eq!(
            saved.windows(OPAQUE.len()).filter(|w| *w == OPAQUE).count(),
            if extension == "l6t" { 1 } else { 2 }
        );
    }
}

#[test]
fn cli_copy_and_html_export_reject_wrong_targets_without_creating_outputs() {
    for (extension, original) in fixtures() {
        let root = tempfile::tempdir().unwrap();
        for target in [0x0007_0004, 0x0003_000b, 0xdead_beef] {
            let input = root.path().join(format!("input-{target:08x}.{extension}"));
            let bytes = wrong_target(original.clone(), target);
            fs::write(&input, &bytes).unwrap();
            for command in ["copy", "export"] {
                let output = root.path().join(format!("{command}-{target:08x}.out"));
                let result = workbench_command!("variax-workbench", root.path().join("app-data"))
                    .args(["podxt", command])
                    .arg(&input)
                    .arg(&output)
                    .output()
                    .unwrap();
                assert!(
                    !result.status.success(),
                    "{extension} {target:08x} {command}"
                );
                assert!(!output.exists());
            }
            if extension != "l6t" {
                let output = root.path().join(format!("extract-{target:08x}.l6t"));
                let result = workbench_command!("variax-workbench", root.path().join("app-data"))
                    .args(["podxt", "extract"])
                    .arg(&input)
                    .arg(&output)
                    .arg("1:1")
                    .output()
                    .unwrap();
                assert!(!result.status.success(), "{extension} {target:08x} extract");
                assert!(!output.exists());
            }
            assert_eq!(fs::read(&input).unwrap(), bytes);
        }
    }
}

#[test]
fn odd_unknown_chunk_padding_survives_edit_and_save_as() {
    let odd = b"XODD\0\0\0\x03xyz\xa5";
    for (extension, original) in fixtures() {
        let mut input = original;
        input.extend_from_slice(odd);
        let length = u32::try_from(input.len() - 8).unwrap();
        input[4..8].copy_from_slice(&length.to_be_bytes());
        let (mut library, mut bundle) = open(&input);
        let expected = edited(&mut library, &mut bundle);
        let root = tempfile::tempdir().unwrap();
        let copy = root.path().join(format!("odd.{extension}"));
        save_podxt_draft_copy(&mut library, bundle.as_mut(), 0, &copy).unwrap();
        assert_eq!(fs::read(copy).unwrap(), expected);
        assert!(expected.windows(odd.len()).any(|window| window == odd));
        open(&expected);
    }
}

#[test]
fn collection_warning_and_translation_warning_are_independently_optional() {
    let (_, original) = fixtures()
        .into_iter()
        .find(|(extension, _)| *extension == "l6c")
        .unwrap();
    let original = wrong_target(original, 0x3000b);
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("bass.l6c");
    fs::write(&source, &original).unwrap();
    let script = root.path().join("session.txt");
    fs::write(&script, format!("new podxt tone initial.l6t\npodxt collection-warning hide\npodxt collection-open {} 1:1\npodxt collection-warning show\npodxt translation-warning hide\npodxt collection-open {} 1:1\nquit\n", source.display(), source.display())).unwrap();
    let output = workbench_command!("variax-workbench", root.path().join("app-data"))
        .arg("session")
        .arg(&script)
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text.matches("not the original collection").count(),
        1,
        "{text}"
    );
    assert_eq!(
        text.matches("models in this tone are not supported")
            .count(),
        1,
        "{text}"
    );
    assert_eq!(fs::read(source).unwrap(), original);
}
