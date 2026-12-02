use super::*;
use crate::shared::iff::Chunk;

const GROUPS: [(&[u8; 4], u32); 8] = [
    (b"PUP1", 5),
    (b"PUP2", 5),
    (b"PUP3", 5),
    (b"BODY", 11),
    (b"STRG", 6),
    (b"ALTT", 7),
    (b"PIFX", 13),
    (b"SYST", 1),
];
const INFO: [u32; 3] = [3, 0x0102_0304, 0x0506_0708];

fn chunk(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_vec();
    bytes.extend(u32::try_from(payload.len()).unwrap().to_be_bytes());
    bytes.extend(payload);
    if !payload.len().is_multiple_of(2) {
        bytes.push(0);
    }
    bytes
}

fn form(id: &[u8; 4], kind: &[u8; 4], children: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut payload = kind.to_vec();
    payload.extend(children.into_iter().flatten());
    chunk(id, &payload)
}

fn words(values: [u32; 3]) -> [u8; 12] {
    let [a, b, c] = values.map(u32::to_be_bytes);
    [a, b, c].as_flattened().try_into().unwrap()
}

fn preset(prst: Vec<u8>, metadata: Option<Vec<u8>>) -> Vec<u8> {
    form(
        b"FORM",
        b"WB2P",
        [chunk(b"PINF", &words(INFO)), prst]
            .into_iter()
            .chain(metadata),
    )
}

fn children(bytes: &[u8], parent: &Chunk) -> Vec<Chunk> {
    chunks(bytes, parent.data.start + 4..parent.data.end).unwrap()
}

#[test]
fn parses_header_parameters_and_c_string_name() {
    let prst = form(
        b"LIST",
        b"PRST",
        [form(
            b"LIST",
            b"ALTT",
            [
                chunk(b"JUNK", b"x"),
                chunk(b"PARM", &words([1, 1, 0x7fc0_0001])),
                chunk(b"PARM", &words([0, 0, 0xf123_4567])),
            ],
        )],
    );
    let meta = form(b"LIST", b"META", [chunk(b"INAM", b"Test \xff\0\0")]);
    let bytes = preset(prst, Some(meta));
    let result = Wb2Preset::parse(&bytes).unwrap();
    assert_eq!(
        result.info,
        PresetInfo {
            version: 3,
            opaque_words: [0x0102_0304, 0x0506_0708]
        }
    );
    assert_eq!(result.name, Some(b"Test \xff".as_slice()));
    assert_eq!(
        result.parameters,
        [
            PresetParameter {
                group: *b"ALTT",
                index: 1,
                type_tag: 1,
                value_bits: 0x7fc0_0001,
            },
            PresetParameter {
                group: *b"ALTT",
                index: 0,
                type_tag: 0,
                value_bits: 0xf123_4567,
            },
        ]
    );
}

#[test]
fn allows_later_version_absent_metadata_and_unknown_groups() {
    let prst = form(
        b"LIST",
        b"PRST",
        [form(b"LIST", b"FUTR", [chunk(b"PARM", &[1, 2, 3])])],
    );
    let mut bytes = preset(prst, None);
    bytes[20..24].copy_from_slice(&4u32.to_be_bytes());
    let result = Wb2Preset::parse(&bytes).unwrap();
    assert_eq!(result.info.version, 4);
    assert_eq!(result.name, None);
    assert!(result.parameters.is_empty());

    bytes[20..24].copy_from_slice(&2u32.to_be_bytes());
    assert!(Wb2Preset::parse(&bytes).unwrap_err().contains("version 2"));
}

#[test]
fn rejects_truncations_and_chunk_lengths_outside_their_parent() {
    let prst = form(
        b"LIST",
        b"PRST",
        [form(b"LIST", b"BODY", [chunk(b"PARM", &words([0, 0, 1]))])],
    );
    let metadata = form(b"LIST", b"META", [chunk(b"INAM", b"A\0\0")]);
    let bytes = preset(prst, Some(metadata));
    for len in 0..bytes.len() {
        assert!(Wb2Preset::parse(&bytes[..len]).is_err(), "prefix {len}");
    }
    for offset in [4, 16, 36, 48, 60, 80, 92] {
        let mut malformed = bytes.clone();
        malformed[offset..offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Wb2Preset::parse(&malformed).is_err(), "size at {offset}");
    }
    let mut concatenated = bytes.clone();
    concatenated.extend(&bytes);
    assert!(Wb2Preset::parse(&concatenated).is_err());

    let mut missing_pad = bytes;
    missing_pad.pop();
    for offset in [4, 80] {
        let len = word(&missing_pad, offset);
        missing_pad[offset..offset + 4].copy_from_slice(&(len - 1).to_be_bytes());
    }
    // A padding byte outside LIST/META can't satisfy its odd-sized child.
    missing_pad.push(0);
    assert!(
        Wb2Preset::parse(&missing_pad)
            .unwrap_err()
            .contains("padding")
    );
}

#[test]
fn rejects_wrong_fixed_width_fields_and_unterminated_name() {
    for len in [0, 11, 13] {
        let prst = form(b"LIST", b"PRST", []);
        let bad_pinf = form(b"FORM", b"WB2P", [chunk(b"PINF", &vec![0; len]), prst]);
        assert!(Wb2Preset::parse(&bad_pinf).unwrap_err().contains("PINF"));

        let bad_parm = chunk(b"PARM", &vec![0; len]);
        let prst = form(b"LIST", b"PRST", [form(b"LIST", b"BODY", [bad_parm])]);
        assert!(
            Wb2Preset::parse(&preset(prst, None))
                .unwrap_err()
                .contains("PARM")
        );
    }
    let prst = form(b"LIST", b"PRST", []);
    let meta = form(b"LIST", b"META", [chunk(b"INAM", b"oops")]);
    assert!(
        Wb2Preset::parse(&preset(prst, Some(meta)))
            .unwrap_err()
            .contains("INAM")
    );
}

#[test]
fn reads_all_60_presets_from_synthetic_twelve_by_five_bundle() {
    let banks = (0..12).map(|bank| {
        let presets = (0..5).map(|slot| {
            let number = bank * 5 + slot;
            let groups = GROUPS.map(|(id, count)| {
                let params = (0..count).map(|index| {
                    chunk(b"PARM", &words([index, index % 2, (number << 16) | index]))
                });
                form(b"LIST", id, params)
            });
            let name = format!("Preset {number:02}\0\0\0");
            preset(
                form(b"LIST", b"PRST", groups),
                Some(form(b"LIST", b"META", [chunk(b"INAM", name.as_bytes())])),
            )
        });
        let mut header = words(INFO).to_vec();
        header.extend(b"Synthetic\0\0\0");
        form(
            b"FORM",
            b"WB2K",
            [chunk(b"HEAD", &header), form(b"LIST", b"PRST", presets)],
        )
    });
    let bundle = form(
        b"FORM",
        b"WB2B",
        [chunk(b"HEAD", &words(INFO)), form(b"LIST", b"BANK", banks)],
    );

    // Test-only traversal. The production parser receives an exact WB2P span.
    let root = &chunks(&bundle, 0..bundle.len()).unwrap()[0];
    assert!(container(&bundle, root, b"WB2B"));
    let bank_list = &children(&bundle, root)[1];
    assert!(container(&bundle, bank_list, b"BANK"));
    let banks = children(&bundle, bank_list);
    assert_eq!(banks.len(), 12);
    let mut count = 0;
    for bank in banks {
        assert!(container(&bundle, &bank, b"WB2K"));
        let preset_list = &children(&bundle, &bank)[1];
        assert!(container(&bundle, preset_list, b"PRST"));
        let records = children(&bundle, preset_list);
        assert_eq!(records.len(), 5);
        for record in records {
            let result = Wb2Preset::parse(&bundle[record.data.start - 8..record.data.end]).unwrap();
            assert_eq!(result.info.version, 3);
            assert_eq!(result.name, Some(format!("Preset {count:02}").as_bytes()));
            assert_eq!(result.parameters.len(), 53);
            let mut parameters = result.parameters.into_iter();
            for (group, size) in GROUPS {
                for index in 0..size {
                    assert_eq!(
                        parameters.next(),
                        Some(PresetParameter {
                            group: *group,
                            index,
                            type_tag: index % 2,
                            value_bits: (count << 16) | index
                        })
                    );
                }
            }
            count += 1;
        }
    }
    assert_eq!(count, 60);
}
