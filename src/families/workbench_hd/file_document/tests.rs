use super::*;
use std::fs;

fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = tag.to_vec();
    bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    bytes.extend_from_slice(payload);
    if !payload.len().is_multiple_of(2) {
        bytes.push(0xa5);
    }
    bytes
}

fn container(id: &[u8; 4], kind: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut payload = kind.to_vec();
    payload.extend(chunks.iter().flatten());
    chunk(id, &payload)
}

fn parameter(index: u32, value: u32) -> Vec<u8> {
    let words = [index, 0, value];
    chunk(b"PARM", &words.map(u32::to_be_bytes).concat())
}

fn fixture() -> Vec<u8> {
    let pinf = [3_u32, 0x1212_3434, 0x5656_7878];
    container(
        b"FORM",
        b"WB2P",
        &[
            chunk(b"PINF", &pinf.map(u32::to_be_bytes).concat()),
            container(
                b"LIST",
                b"PRST",
                &[
                    container(
                        b"LIST",
                        b"BODY",
                        &[
                            parameter(5, 0x0123_4567),
                            chunk(b"UNKN", b"odd"),
                            parameter(5, 0x89ab_cdef),
                        ],
                    ),
                    container(b"LIST", b"ADDR", &[parameter(5, 0x89ab_cdef)]),
                ],
            ),
            container(b"LIST", b"META", &[chunk(b"INAM", b"Test\0")]),
            chunk(b"OPAQ", b"end"),
        ],
    )
}

#[test]
fn save_as_changes_only_selected_parm_values_and_keeps_the_original_files() {
    let root = tempfile::tempdir().unwrap();
    let preset = fixture();
    let relative_word = preset
        .windows(4)
        .position(|window| window == 0x89ab_cdef_u32.to_be_bytes())
        .unwrap();
    let head = [0x6e; 13];
    let bank = Wb2Bank::new(
        &head,
        std::array::from_fn(|_| Wb2PresetRecord::parse(&preset).unwrap()),
    )
    .unwrap();
    let mut bank_bytes = bank.to_bytes().unwrap();
    let mut bundle = Wb2Bundle::new(&head, std::array::from_fn(|_| bank.clone()))
        .unwrap()
        .to_bytes()
        .unwrap();
    // Keep the nonzero odd HEAD padding from accepted source files.
    bank_bytes[12 + 8 + head.len()] = 0xa7;
    bundle[12 + 8 + head.len()] = 0xaf;
    for (kind, bytes, bank_index, slot_index) in [
        (FileKind::Preset, preset.clone(), 0, 0),
        (FileKind::Bank, bank_bytes, 0, 3),
        (FileKind::Bundle, bundle, 11, 4),
    ] {
        let source = root.path().join(format!("source.{}", kind.extension()));
        let destination = root.path().join(format!("result.{}", kind.extension()));
        fs::write(&source, &bytes).unwrap();
        let mut file = Document::open(source.clone(), kind).unwrap();
        let record = file.preset_record(bank_index, slot_index).unwrap();
        let mut revision = record.preset().parameters.clone();
        revision[1].value_bits = 0x1a2b_3c4d;
        let edits = [PresetEdits {
            bank_index,
            slot_index,
            parameters: &revision,
        }];
        let mut expected = bytes.clone();
        let record_offset = bytes
            .windows(preset.len())
            .enumerate()
            .filter(|(_, span)| *span == preset)
            .nth(bank_index * PRESETS_PER_BANK + slot_index)
            .unwrap()
            .0;
        let word = record_offset + relative_word;
        expected[word..word + 4].copy_from_slice(&revision[1].value_bits.to_be_bytes());

        file.save_as_with_edits(destination.clone(), &edits)
            .unwrap();
        assert_eq!(file.source(), destination);
        assert_eq!(fs::read(&destination).unwrap(), expected);
        assert_eq!(
            file.preset_record(bank_index, slot_index)
                .unwrap()
                .preset()
                .parameters,
            revision,
        );
        assert_eq!(fs::read(source).unwrap(), bytes);
    }
}

#[test]
fn failed_publication_keeps_the_source_and_the_caller_can_retry_the_same_revision() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.whd");
    let destination = root.path().join("taken.whd");
    let bytes = fixture();
    fs::write(&source, &bytes).unwrap();
    fs::write(&destination, b"existing").unwrap();
    let mut file = Document::open(source.clone(), FileKind::Preset).unwrap();
    let mut revision = file
        .preset_record(0, 0)
        .unwrap()
        .preset()
        .parameters
        .clone();
    revision[1].value_bits = 999;
    let edits = [PresetEdits {
        bank_index: 0,
        slot_index: 0,
        parameters: &revision,
    }];

    use crate::shared::document::failure::{STAGES, fail_at};
    let retry = root.path().join("retry.whd");
    for stage in STAGES {
        let result = fail_at(stage, || file.save_as_with_edits(retry.clone(), &edits));
        assert!(result.is_err());
        assert!(!retry.exists());
        assert_eq!(file.source(), source);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }
    assert!(file.save_as_with_edits(source.clone(), &edits).is_err());
    assert!(
        file.save_as_with_edits(destination.clone(), &edits)
            .is_err()
    );
    assert_eq!(fs::read(destination).unwrap(), b"existing");
    assert_eq!(fs::read(&source).unwrap(), bytes);
    assert_eq!(file.source(), source);
    assert_eq!(
        file.preset_record(0, 0).unwrap().preset().parameters[1].value_bits,
        0x89ab_cdef
    );

    file.save_as_with_edits(retry.clone(), &edits).unwrap();
    assert_eq!(file.source(), retry);
    assert_eq!(
        file.preset_record(0, 0).unwrap().preset().parameters,
        revision
    );
}

#[test]
fn unsupported_edit_shapes_do_not_publish() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source.whd");
    let destination = root.path().join("result.whd");
    let mut document = Document::parse(source, fixture(), Some(FileKind::Preset)).unwrap();
    let mut parameters = document
        .preset_record(0, 0)
        .unwrap()
        .preset()
        .parameters
        .clone();
    parameters[0].type_tag = 1;
    for (bank_index, slot_index, parameters) in [
        (0, 0, &parameters[..]),
        (0, 0, &parameters[..1]),
        (1, 0, &parameters[..]),
        (0, 1, &parameters[..]),
    ] {
        let edit = PresetEdits {
            bank_index,
            slot_index,
            parameters,
        };
        assert!(
            document
                .save_as_with_edits(destination.clone(), &[edit])
                .is_err()
        );
        assert!(!destination.exists());
    }
}

#[test]
fn dated_bundle_uses_h27_and_the_model_label() {
    assert_eq!(
        dated_bundle_name(BackupLabel::User, 0),
        "User Backup Jan-01-1970 12.00.00AM.bun",
    );
    assert_eq!(
        dated_bundle_name(BackupLabel::Guitar(None), 12 * 3600 + 125),
        "JTV Backup Jan-01-1970 12.02.05PM.bun",
    );
    assert_eq!(
        dated_bundle_name(
            BackupLabel::Guitar(Some(Wb2ModelByte::from_byte(5))),
            13 * 3600
        ),
        "Variax Std Backup Jan-01-1970 1.00.00PM.bun",
    );
    assert_eq!(
        dated_bundle_name(
            BackupLabel::Guitar(Some(Wb2ModelByte::from_byte(7))),
            1_767_225_599
        ),
        "Shuriken Variax SR250 Backup Dec-31-2025 11.59.59PM.bun",
    );
}
