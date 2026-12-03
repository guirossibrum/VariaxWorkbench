use super::Wb2Tuning;
use crate::workbench_hd_preset::PresetParameter;

mod collection;

// Synthetic THDR with odd length, and STRG values covering signed zero,
// a NaN payload, a fractional negative, a subnormal, and both slot endpoints.
const STREAM: &[u8] = b"LIST\x00\x00\x00pTUNE\
    THDR\x00\x00\x00\x03X\xff\x00\x00\
    STRG\x00\x00\x00\x08\x00\x00\x00\x00\x80\x00\x00\x00\
    STRG\x00\x00\x00\x08\x01\x00\x00\x00\x7f\x80\x12\x34\
    STRG\x00\x00\x00\x08\x02\x00\x00\x00\xbf\xc0\x00\x00\
    STRG\x00\x00\x00\x08\x03\x00\x00\x00\x00\x00\x00\x01\
    STRG\x00\x00\x00\x08\x04\x00\x00\x00\x40\x30\x00\x00\
    STRG\x00\x00\x00\x08\x05\x00\x00\x00\x41\xe8\x00\x00";
const FIRST_STRG: usize = 24;
const STRG_SPAN: usize = 16;

#[test]
fn stream_round_trips_name_and_float_bits() {
    let expected = Wb2Tuning {
        name_payload: b"X\xff\0",
        offset_bits: [
            0x8000_0000,
            0x7f80_1234,
            0xbfc0_0000,
            0x0000_0001,
            0x4030_0000,
            0x41e8_0000,
        ],
    };
    assert_eq!(Wb2Tuning::parse(STREAM).unwrap(), expected);
    assert_eq!(expected.to_bytes().unwrap(), STREAM);

    let even_name = Wb2Tuning {
        name_payload: b"A\0",
        ..expected
    };
    assert_eq!(
        Wb2Tuning::parse(&even_name.to_bytes().unwrap()).unwrap(),
        even_name
    );
}

#[test]
fn each_slot_maps_to_the_next_altt_index_as_type_one() {
    let tuning = Wb2Tuning::parse(STREAM).unwrap();
    for (slot, value_bits) in tuning.offset_bits.into_iter().enumerate() {
        assert_eq!(
            tuning.altt_parameter(slot).unwrap(),
            PresetParameter {
                group: *b"ALTT",
                index: slot as u32 + 1,
                type_tag: 1,
                value_bits,
            }
        );
    }
    for invalid in [6, usize::MAX] {
        assert!(
            tuning
                .altt_parameter(invalid)
                .unwrap_err()
                .contains("out of range")
        );
    }
}

#[test]
fn stream_assigns_by_slot_and_last_duplicate_wins() {
    let mut stream = STREAM.to_vec();
    stream[FIRST_STRG..].rotate_left(STRG_SPAN);
    let original = Wb2Tuning::parse(STREAM).unwrap();
    assert_eq!(Wb2Tuning::parse(&stream).unwrap(), original);

    // The reordered last record originally carried slot 0. Assign its value to slot 1.
    let last_slot = FIRST_STRG + 5 * STRG_SPAN + 8;
    stream[last_slot] = 1;
    let tuning = Wb2Tuning::parse(&stream).unwrap();
    let mut expected = original.offset_bits;
    expected[1] = expected[0];
    expected[0] = 0;
    assert_eq!(tuning.offset_bits, expected);
}

#[test]
fn stream_rejects_out_of_range_slots() {
    for invalid in [6, 127, 255] {
        let mut stream = STREAM.to_vec();
        stream[FIRST_STRG + 8] = invalid;
        assert_eq!(
            Wb2Tuning::parse(&stream).unwrap_err(),
            format!("TUNE STRG slot {invalid} is out of range")
        );
    }
}

#[test]
fn stream_rejects_malformed_records() {
    let mut stream = STREAM.to_vec();
    stream[FIRST_STRG + 7] = 7; // Same padded span, wrong payload size.
    assert!(
        Wb2Tuning::parse(&stream)
            .unwrap_err()
            .contains("eight-byte")
    );

    let mut stream = STREAM.to_vec();
    stream[FIRST_STRG..FIRST_STRG + 4].copy_from_slice(b"PARM");
    assert!(Wb2Tuning::parse(&stream).unwrap_err().contains("STRG"));

    let mut stream = STREAM[..STREAM.len() - STRG_SPAN].to_vec();
    stream[7] -= STRG_SPAN as u8;
    assert!(Wb2Tuning::parse(&stream).unwrap_err().contains("six STRG"));

    let mut stream = STREAM.to_vec();
    stream.extend_from_slice(&STREAM[FIRST_STRG..FIRST_STRG + STRG_SPAN]);
    stream[7] += STRG_SPAN as u8;
    assert!(Wb2Tuning::parse(&stream).unwrap_err().contains("six STRG"));
}

#[test]
fn stream_requires_one_complete_list_with_a_tuning_header() {
    for len in 0..STREAM.len() {
        assert!(Wb2Tuning::parse(&STREAM[..len]).is_err(), "prefix {len}");
    }
    for (start, replacement) in [(0, b"FORM"), (8, b"WB2B"), (12, b"INAM")] {
        let mut stream = STREAM.to_vec();
        stream[start..start + 4].copy_from_slice(replacement);
        assert!(Wb2Tuning::parse(&stream).is_err());
    }
    let mut stream = STREAM.to_vec();
    stream.extend_from_slice(STREAM);
    assert!(Wb2Tuning::parse(&stream).is_err());
}
