use super::{FIRST_STRG, STREAM, STRG_SPAN};
use crate::workbench_hd_tuning::{Wb2Tuning, Wb2TuningCollection};

// Synthetic WBAT version 2. The two target words are deliberately arbitrary.
const EMPTY: &[u8] = b"FORM\0\0\0\x18WBATTINF\0\0\0\x0c\0\0\0\x02\x81\x23\x45\x67\xfe\xdc\xba\x98";

fn form(children: &[&[u8]]) -> Vec<u8> {
    let payload_len = 4 + children.iter().map(|child| child.len()).sum::<usize>();
    let mut bytes = b"FORM".to_vec();
    bytes.extend_from_slice(&(payload_len as u32).to_be_bytes());
    bytes.extend_from_slice(b"WBAT");
    for child in children {
        bytes.extend_from_slice(child);
    }
    bytes
}

#[test]
fn empty_collection_round_trips_the_full_header() {
    let collection = Wb2TuningCollection::parse(EMPTY).unwrap();
    assert_eq!(collection.version(), 2);
    assert_eq!(collection.target_words, [0x8123_4567, 0xfedc_ba98]);
    assert!(collection.tunings.is_empty());
    assert_eq!(collection.to_bytes().unwrap(), EMPTY);
}

#[test]
fn multiple_records_round_trip_in_order_with_raw_names_and_slot_bits() {
    let mut second = STREAM.to_vec();
    second[20] = b'A';
    second[FIRST_STRG + 12..FIRST_STRG + 16].copy_from_slice(&0x7fc0_5312_u32.to_be_bytes());
    let bytes = form(&[&EMPTY[12..], STREAM, &second]);
    let collection = Wb2TuningCollection::parse(&bytes).unwrap();

    let first = Wb2Tuning::parse(STREAM).unwrap();
    let mut expected_bits = first.offset_bits;
    expected_bits[0] = 0x7fc0_5312;
    assert_eq!(
        collection.tunings,
        [
            first,
            Wb2Tuning {
                name_payload: b"A\xff\0",
                offset_bits: expected_bits,
            }
        ]
    );
    assert_eq!(collection.to_bytes().unwrap(), bytes);

    // A noncanonical STRG order still maps values by slot.
    second[FIRST_STRG..].rotate_left(STRG_SPAN);
    let reordered = form(&[&EMPTY[12..], STREAM, &second]);
    let decoded = Wb2TuningCollection::parse(&reordered).unwrap();
    assert_eq!(decoded, collection);
    assert_eq!(decoded.to_bytes().unwrap(), bytes);
}

#[test]
fn reader_accepts_versions_from_two_and_encoder_emits_version_two() {
    for version in [0_u32, 1, 2, 3, u32::MAX] {
        let mut bytes = EMPTY.to_vec();
        bytes[20..24].copy_from_slice(&version.to_be_bytes());
        let result = Wb2TuningCollection::parse(&bytes);
        if version < 2 {
            assert_eq!(
                result.unwrap_err(),
                format!("unsupported WBAT version {version}")
            );
        } else {
            let collection = result.unwrap();
            assert_eq!(collection.version(), version);
            assert_eq!(collection.to_bytes().unwrap(), EMPTY);
        }
    }
}

#[test]
fn rejects_wrong_outer_tags_extra_forms_and_all_short_prefixes() {
    let bytes = form(&[&EMPTY[12..], STREAM]);
    for len in 0..bytes.len() {
        assert!(
            Wb2TuningCollection::parse(&bytes[..len]).is_err(),
            "prefix {len}"
        );
    }
    for (at, tag) in [(0, b"LIST"), (8, b"WBPE")] {
        let mut wrong = bytes.clone();
        wrong[at..at + 4].copy_from_slice(tag);
        assert!(Wb2TuningCollection::parse(&wrong).is_err());
    }
    for suffix in [&b"x"[..], EMPTY] {
        let mut extra = bytes.clone();
        extra.extend_from_slice(suffix);
        assert!(Wb2TuningCollection::parse(&extra).is_err());
    }
}

#[test]
fn tinf_must_be_first_unique_and_exactly_twelve_bytes() {
    let header = &EMPTY[12..];
    for children in [
        vec![],
        vec![STREAM],
        vec![STREAM, header],
        vec![header, header],
    ] {
        assert!(Wb2TuningCollection::parse(&form(&children)).is_err());
    }
    for payload_len in [8_u32, 11, 13, 16] {
        let mut child = b"TINF".to_vec();
        child.extend_from_slice(&payload_len.to_be_bytes());
        child.resize(8 + payload_len.next_multiple_of(2) as usize, 0);
        child[11] = 2;
        let bytes = form(&[&child, STREAM]);
        assert!(
            Wb2TuningCollection::parse(&bytes)
                .unwrap_err()
                .contains("12-byte TINF")
        );
    }
}

#[test]
fn rejects_corrupt_child_framing_and_malformed_tune_fields() {
    for (at, replacement) in [
        (0, b"FORM"),
        (4, &u32::MAX.to_be_bytes()),
        (8, b"BANK"),
        (12, b"INAM"),
        (FIRST_STRG, b"PARM"),
    ] {
        let mut child = STREAM.to_vec();
        child[at..at + 4].copy_from_slice(replacement);
        assert!(Wb2TuningCollection::parse(&form(&[&EMPTY[12..], STREAM, &child])).is_err());
    }
    let mut child = STREAM.to_vec();
    child[FIRST_STRG + 8] = 6;
    let bytes = form(&[&EMPTY[12..], STREAM, &child]);
    assert_eq!(
        Wb2TuningCollection::parse(&bytes).unwrap_err(),
        "WBAT tuning 2: TUNE STRG slot 6 is out of range"
    );
}

#[test]
fn source_framed_names_and_ordered_records_match_exact_bytes() {
    // Derived from the pinned Workbench HD 2.15 macOS writer, not emitted by it.
    // FORM payload = 4 + 20 + 124 + 128. Each THDR starts with a zero word
    // and includes the NUL-terminated name padded to a four-byte boundary.
    const EXPECTED: &[u8] = b"FORM\x00\x00\x01\x14WBAT\
        TINF\x00\x00\x00\x0c\x00\x00\x00\x02\x01\x23\x45\x67\x89\xab\xcd\xef\
        LIST\x00\x00\x00\x74TUNE\
        THDR\x00\x00\x00\x08\x00\x00\x00\x00A\x00\x00\x00\
        STRG\x00\x00\x00\x08\x00\x00\x00\x00\x80\x00\x00\x00\
        STRG\x00\x00\x00\x08\x01\x00\x00\x00\x3f\x80\x00\x00\
        STRG\x00\x00\x00\x08\x02\x00\x00\x00\xc0\x00\x00\x00\
        STRG\x00\x00\x00\x08\x03\x00\x00\x00\x3f\x00\x00\x00\
        STRG\x00\x00\x00\x08\x04\x00\x00\x00\x00\x00\x00\x01\
        STRG\x00\x00\x00\x08\x05\x00\x00\x00\x40\xa0\x00\x00\
        LIST\x00\x00\x00\x78TUNE\
        THDR\x00\x00\x00\x0c\x00\x00\x00\x00Open D\x00\x00\
        STRG\x00\x00\x00\x08\x00\x00\x00\x00\xc0\x00\x00\x00\
        STRG\x00\x00\x00\x08\x01\x00\x00\x00\x00\x00\x00\x00\
        STRG\x00\x00\x00\x08\x02\x00\x00\x00\x3f\x80\x00\x00\
        STRG\x00\x00\x00\x08\x03\x00\x00\x00\x40\x00\x00\x00\
        STRG\x00\x00\x00\x08\x04\x00\x00\x00\xbf\x80\x00\x00\
        STRG\x00\x00\x00\x08\x05\x00\x00\x00\xc0\x80\x00\x00";

    let collection = Wb2TuningCollection::parse(EXPECTED).unwrap();
    assert_eq!(collection.version(), 2);
    assert_eq!(collection.target_words, [0x0123_4567, 0x89ab_cdef]);
    assert_eq!(
        collection.tunings,
        [
            Wb2Tuning {
                name_payload: b"\0\0\0\0A\0\0\0",
                offset_bits: [
                    0x8000_0000,
                    0x3f80_0000,
                    0xc000_0000,
                    0x3f00_0000,
                    0x0000_0001,
                    0x40a0_0000,
                ],
            },
            Wb2Tuning {
                name_payload: b"\0\0\0\0Open D\0\0",
                offset_bits: [
                    0xc000_0000,
                    0x0000_0000,
                    0x3f80_0000,
                    0x4000_0000,
                    0xbf80_0000,
                    0xc080_0000,
                ],
            },
        ],
    );
    assert_eq!(collection.to_bytes().unwrap(), EXPECTED);
}
