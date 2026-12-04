use super::*;
use crate::shared::iff::{chunks, container};
use line6_devices::family::pod2::{ReadRequest, Slot};

fn fixture_payload() -> [u8; 71] {
    let mut bytes = [0; 71];
    for (offset, value) in [
        (0, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (6, 1),
        (8, 13),
        (9, 21),
        (10, 63),
        (16, 48),
        (18, 127),
        (23, 127),
        (24, 1),
        (34, 63),
        (36, 63),
        (38, 1),
        (40, 63),
        (43, 63),
        (44, 5),
        (45, 63),
        (46, 7),
        (48, 77),
    ] {
        bytes[offset] = value;
    }
    bytes[26..30].copy_from_slice(&[0, 1, 0, 1]);
    // These positions are not read by the compressor's parameter definitions.
    bytes[47] = 0xa6;
    bytes[49..55].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
    bytes[55..].copy_from_slice(b"Fixture 499    \0");
    bytes
}

fn fixture_frame(prefix: &[u8], payload: &[u8; 71]) -> Vec<u8> {
    let mut frame = [0xf0, 0, 1, 0x0c, 1].to_vec();
    frame.extend(prefix);
    frame.extend(payload.iter().flat_map(|&byte| [byte >> 4, byte & 15]));
    frame.push(0xf7);
    frame
}

fn original_metadata() -> Pod2ToneMetadata<'static> {
    Pod2ToneMetadata {
        creator: "Line 6 Edit",
        version: "3.06.00",
        modified_unix_seconds: 1_800_000_000,
    }
}

fn assert_original_content(file: &PresetFile) {
    // Independently calculated from Line 6 Edit 3.06 build 104, rather than
    // deriving expectations from the Rust field tables. These compare every
    // record for this compressor/post-amp input, including zero-valued fields.
    assert_eq!(file.name(), "Fixture 499");
    assert_eq!(file.device_id(), 768);
    assert_eq!(file.device_version(), 0);
    assert_eq!(file.models().len(), 9);
    type ExpectedModel<'a> = (u32, u32, bool, &'a [(u32, u32)]);
    let expected: &[ExpectedModel<'_>] = &[
        (
            0x030000,
            13,
            true,
            &[
                (0x100003, 0x3eaaaaab),
                (0x100006, 0x3f800000),
                (0x100000, 0),
                (0x100001, 0),
                (0x100002, 0),
                (0x100004, 0),
                (0x100005, 0),
                (7, 1),
                (8, 0),
                (9, 1),
                (10, 0),
            ],
        ),
        (0x030001, 0x01000005, true, &[]),
        (0x030003, 0x020b0002, true, &[(0x100000, 0x3f800000)]),
        (0x020000, 0x02000001, true, &[(0, 0xc2400000), (3, 0)]),
        (
            0x020002,
            0x02060001,
            false,
            &[(1, 0x3f800000), (3, 0), (2, 0)],
        ),
        (0x050002, 0x02070001, true, &[(3, 0), (4, 0x3f800000)]),
        (
            0x050004,
            0x02020000,
            true,
            &[
                (0x100000, 0x45034000),
                (0x100001, 0x3f800000),
                (0x010001, 0x3f800000),
            ],
        ),
        (
            0x050005,
            0x02040000,
            false,
            &[
                (0x100000, 0),
                (0x100002, 0x3f800000),
                (0x100003, 0),
                (0x100004, 0),
                (0x010002, 0x3f800000),
            ],
        ),
        (0x050003, 0x02000000, true, &[(0x100000, 3)]),
    ];
    for &(slot, id, enabled, params) in expected {
        let model = file.model(slot).unwrap();
        assert_eq!((model.id, model.ordinal, model.enabled), (id, 0, enabled));
        assert_eq!(model.parameters.len(), params.len());
        for &(id, bits) in params {
            let parameter = file.parameter(slot, id).unwrap();
            assert_eq!((parameter.value_type, parameter.bits), (0, bits));
        }
    }

    let bytes = file.as_bytes();
    let children = chunks(bytes, 12..bytes.len()).unwrap();
    assert_eq!(&bytes[8..12], b"L6PA");
    let unfo = children
        .iter()
        .find(|entry| container(bytes, entry, b"UNFO"))
        .unwrap();
    let tags = chunks(bytes, unfo.data.start + 4..unfo.data.end).unwrap();
    assert_eq!(tags.len(), 4);
    for (tag, text) in [
        (b"IAPP", "Line 6 Edit"),
        (b"IAPV", "3.06.00"),
        (b"IAMP", "Treadplate"),
        (b"IDAT", "1800000000"),
    ] {
        let entry = tags.iter().find(|entry| &entry.id == tag).unwrap();
        let value: Vec<u16> = bytes[entry.data.clone()]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_be_bytes)
            .collect();
        assert_eq!(String::from_utf16(&value).unwrap(), text);
    }
}

#[test]
fn source_verified_tone_reopens_with_the_same_content_for_all_three_products() {
    let payload = fixture_payload();
    let working = fixture_frame(&[1, 1, 0], &payload);
    // Both selectors reach the same original compressor branch.
    let mut stored_payload = payload;
    stored_payload[46] = 11;
    let stored = fixture_frame(&[1, 0, 35, 0], &stored_payload);
    let mut first_file: Option<Vec<u8>> = None;
    for (id, product) in [
        (768, Product::Pod20),
        (1024, Product::PodPro),
        (512, Product::FlextoneII),
    ] {
        for (target, frame) in [
            (ReadTarget::Working, &working),
            (ReadTarget::Stored(Slot::new(0, 35).unwrap()), &stored),
        ] {
            let read = ReadRequest::new(product, id, target)
                .unwrap()
                .decode_reply(frame)
                .unwrap();
            let tone = normalize_pod2_tone(&read, original_metadata()).unwrap();
            assert_eq!((tone.source, tone.location), (product, target));
            assert_original_content(&tone.file);

            let saved = tone.file.as_bytes();
            assert_eq!(
                first_file.get_or_insert_with(|| saved.to_vec()).as_slice(),
                saved
            );
            let reopened = PresetFile::parse(saved.to_vec()).unwrap();
            assert_original_content(&reopened);
            assert_eq!(reopened.as_bytes(), saved);
        }
        for other_id in [768, 1024, 512].into_iter().filter(|&other| other != id) {
            assert!(ReadRequest::new(product, other_id, ReadTarget::Working).is_err());
        }
    }
}

#[test]
fn unverified_mappings_refuse_conversion_instead_of_dropping_content() {
    for (offset, value, reason) in [
        (46, 16, "outside the verified mappings"),
        (46, 0xff, "outside the verified mappings"),
        (24, 0, "pre-amp volume"),
        (8, 32, "amp index"),
        (44, 16, "cab index"),
        (56, 0, "ASCII file mapping"),
        (55, 0x80, "ASCII file mapping"),
    ] {
        let mut read = ReadTone {
            source: Product::PodPro,
            location: ReadTarget::Working,
            packed: fixture_payload(),
        };
        read.packed[offset] = value;
        assert!(
            matches!(normalize_pod2_tone(&read, original_metadata()), Err(error) if error.contains(reason))
        );
    }

    // None of these positions has a traced parameter definition. A
    // nonzero sentinel must still block conversion in a supported bypass tone.
    for offset in [21, 25, 30, 31, 32, 33, 35, 37] {
        let mut packed = fixture_payload();
        packed[46] = 6;
        packed[offset] = 0xa5;
        let read = ReadTone {
            source: Product::PodPro,
            location: ReadTarget::Working,
            packed,
        };
        let reason = format!("payload byte {offset}");
        assert!(
            matches!(normalize_pod2_tone(&read, original_metadata()), Err(error) if error.contains(&reason))
        );
    }
}

fn assert_effect_round_trip(
    payload: &[u8; 71],
    source_id: u32,
    source: Product,
    target: ReadTarget,
    prefix: &[u8],
    id: u32,
    expected_parameters: &[(u32, u32)],
) {
    let frame = fixture_frame(prefix, payload);
    let read = ReadRequest::new(source, source_id, target)
        .unwrap()
        .decode_reply(&frame)
        .unwrap();
    let tone = normalize_pod2_tone(&read, original_metadata()).unwrap();
    assert_eq!((tone.source, tone.location), (source, target));
    let saved = tone.file.as_bytes();
    let reopened = PresetFile::parse(saved.to_vec()).unwrap();
    assert_eq!(reopened.as_bytes(), saved);

    for file in [&tone.file, &reopened] {
        assert_eq!((file.device_id(), file.device_version()), (768, 0));
        assert_eq!(file.name(), "Fixture 499");
        let effect = file.model(0x050003).unwrap();
        assert_eq!(
            (effect.id, effect.ordinal, effect.enabled),
            (id, 0, payload[4] != 0)
        );
        assert_eq!(effect.parameters.len(), expected_parameters.len());
        for &(parameter, bits) in expected_parameters {
            let value = file.parameter(effect.slot, parameter).unwrap();
            assert_eq!((value.value_type, value.bits), (0, bits));
        }

        let delay = file.model(0x050004).unwrap();
        assert_eq!(delay.enabled, payload[3] != 0);
        assert_eq!(
            file.parameter(delay.slot, 0x100000).unwrap().bits,
            0x45034000
        );
    }
}

#[test]
fn swell_reopens_with_one_scaled_parameter_and_independent_enable_flags() {
    let mut payload = fixture_payload();
    payload[46] = 14;
    payload[48] = 37;
    // HalfKnobCoder in SysEx mode yields f32(37 / 63).
    for (delay, effect) in [(0, 7), (1, 0)] {
        payload[3] = delay;
        payload[4] = effect;
        assert_effect_round_trip(
            &payload,
            1024,
            Product::PodPro,
            ReadTarget::Working,
            &[1, 1, 0],
            0x02000008,
            &[(0x100000, 0x3f165966)],
        );
    }
}

#[test]
fn tremolo_aliases_reopen_with_masked_speed_and_depth() {
    let mut payload = fixture_payload();
    payload[48..51].copy_from_slice(&[0xf1, 0x4d, 95]);
    let target = ReadTarget::Stored(Slot::new(0, 35).unwrap());
    // f32(1 / f32(333 / 1000)) differs from f32(1000 / 333).
    // Depth is f32(95 / 127). The other effect positions are still nonzero.
    for (selector, delay, effect) in [(5, 0, 1), (5, 1, 0), (9, 0, 0), (9, 1, 1)] {
        payload[46] = selector;
        payload[3] = delay;
        payload[4] = effect;
        assert_effect_round_trip(
            &payload,
            512,
            Product::FlextoneII,
            target,
            &[1, 0, 35, 0],
            0x02030003,
            &[(0x100000, 0x40403133), (0x100001, 0x3f3f7efe)],
        );
    }

    payload[48..50].copy_from_slice(&[0xf0, 0]);
    assert_effect_round_trip(
        &payload,
        768,
        Product::Pod20,
        target,
        &[1, 0, 35, 0],
        0x02030003,
        &[(0x100000, 0), (0x100001, 0x3f3f7efe)],
    );
}

#[test]
fn chorus_and_flanger_reopen_for_each_selector_and_delay_alias() {
    let mut payload = fixture_payload();
    // 333 ms, depth 201, feedback 81, predelay 512. Set all mask-excluded
    // bits to catch a reader using the full words.
    payload[48..55].copy_from_slice(&[0xe1, 0x4d, 0xfe, 0xc9, 81, 0xfe, 0]);
    let parameters = &[
        (0x100000, 0x40403133),
        (0x100001, 0x3f24ec4f),
        (0x100002, 0x3e8d1a34),
        (0x100003, 0x3f27ed99),
    ];
    for (selectors, id) in [
        ([8, 4], 0x02030000),
        ([0, 12], 0x0203000f),
        ([1, 13], 0x02030001),
        ([3, 15], 0x02030010),
    ] {
        for selector in selectors {
            payload[46] = selector;
            for (delay, effect) in [(0, 1), (1, 0)] {
                payload[3] = delay;
                payload[4] = effect;
                assert_effect_round_trip(
                    &payload,
                    1024,
                    Product::PodPro,
                    ReadTarget::Working,
                    &[1, 1, 0],
                    id,
                    parameters,
                );
            }
        }
    }
}

#[test]
fn rotary_reopens_with_depth_in_the_shared_slow_speed_parameter() {
    let mut payload = fixture_payload();
    payload[46] = 2;
    // Depth 41, fast flag 7, fast period 777 ms and slow period 1317 ms.
    payload[47..53].copy_from_slice(&[41, 7, 0xf3, 9, 0xe5, 0x25]);
    let stored = ReadTarget::Stored(Slot::new(0, 35).unwrap());
    for (delay, effect, fast_flag, slow_high, slow_low) in
        [(1, 0, 7, 0xe5, 0x25), (0, 1, 0, 0xf0, 0)]
    {
        payload[3] = delay;
        payload[4] = effect;
        payload[48] = fast_flag;
        payload[51] = slow_high;
        payload[52] = slow_low;
        assert_effect_round_trip(
            &payload,
            512,
            Product::FlextoneII,
            stored,
            &[1, 0, 35, 0],
            0x02030002,
            &[
                (0x100000, u32::from(fast_flag != 0)),
                (0x100001, 0x3fa4bc75),
                (0x100002, 0x3f269a6a),
            ],
        );
    }
}

#[test]
fn bypass_keeps_the_fx_record_without_parameters_for_both_aliases() {
    let mut payload = fixture_payload();
    // The bypass model has no parameter definitions for any of these bytes.
    payload[47..55].copy_from_slice(&[0xff, 77, 5, 6, 7, 8, 9, 0xff]);
    for selector in [6, 10] {
        payload[46] = selector;
        for (delay, effect) in [(0, 7), (1, 0)] {
            payload[3] = delay;
            payload[4] = effect;
            assert_effect_round_trip(
                &payload,
                1024,
                Product::PodPro,
                ReadTarget::Working,
                &[1, 1, 0],
                0x7fffffff,
                &[],
            );
        }
    }
}
