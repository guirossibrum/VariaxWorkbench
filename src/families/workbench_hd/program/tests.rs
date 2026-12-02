use super::*;
use crate::workbench_hd_preset::PresetInfo;

const BODY_ID: u32 = 0x0310_0100;
const PICKUP_ID: u32 = 0x0311_0200;

fn fixture(model_byte: u8, pitch_enabled: bool) -> Wb2Preset<'static> {
    let mut parameters = Vec::new();
    for (group, writers) in GROUPS.into_iter().rev() {
        for (index, writer) in writers.iter().enumerate().rev() {
            let (type_tag, value_bits) = match writer {
                BodyAsset => (0, BODY_ID),
                PickupAsset(position) => (0, PICKUP_ID + *position as u32),
                ToneGate | PickupEnable(_) => (0, 1),
                PitchEnable => (0, u32::from(pitch_enabled)),
                Integer(word) => (0, 0xff00_0000 | *word as u32),
                Tone | Scalar(_) | ScalarWithComplement(..) => (1, 0.5_f32.to_bits()),
                Pitch(_) => (1, (-6.0_f32).to_bits()),
                Decibels(..) => (1, 0),
                VxFloat(_) => (1, (-1.0_f32).to_bits()),
            };
            parameters.push(PresetParameter {
                group,
                index: index as u32,
                type_tag,
                value_bits,
            });
        }
    }
    Wb2Preset {
        info: PresetInfo {
            version: 4,
            opaque_words: [u32::from(model_byte), 0],
        },
        parameters,
        name: Some(b"Test!"),
    }
}

fn model(id: u32, bytes: &[u8]) -> CallerSuppliedDecodedModel<'_> {
    CallerSuppliedDecodedModel {
        model_id: AssetModelId(id),
        bytes,
    }
}

fn le_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

#[test]
fn renders_every_word_and_selects_eq_from_the_body_before_applying_pitch_fx() {
    let eq = std::array::from_fn(|index| 0x020000 + index as u32);
    let pickups: [[u32; PICKUP_WORDS]; 3] = std::array::from_fn(|position| {
        std::array::from_fn(|index| 0x030000 + (position * 0x100 + index) as u32)
    });
    let pickup_bytes = pickups.map(|words| le_bytes(&words));

    for body_flagged in [false, true] {
        let mut body: [u32; PROGRAM_WORDS] = std::array::from_fn(|index| 0x010000 + index as u32);
        if body_flagged {
            body[1] |= 0x80010;
        }
        let body_bytes = le_bytes(&body);
        let models = [
            model(BODY_ID, &body_bytes),
            model(PICKUP_ID, &pickup_bytes[0]),
            model(PICKUP_ID + 1, &pickup_bytes[1]),
            model(PICKUP_ID + 2, &pickup_bytes[2]),
        ];
        // Set pitch FX opposite to the body flag so the overlay test also
        // detects accidentally using the edited flag to choose the EQ.
        let mut expected = body;
        expected[1] ^= 0x80010;
        expected[36] = 0x010080;
        expected[680..686].fill(0xc00000);
        if !body_flagged {
            expected[686..692].copy_from_slice(&[0x174, 0x174, 0x174, 0x151, 0x151, 0x14f]);
            expected[692..752].copy_from_slice(&eq);
        }
        expected[752..764].fill(0x400000);
        expected[771..774].fill(0x080000);
        expected[851..857]
            .copy_from_slice(&[0x546573, 0x742120, 0x202020, 0x202020, 0x202020, 0x202020]);
        expected[875] = 0x400000;
        for (position, words) in pickups.iter().enumerate() {
            expected[905 + position] = words[0];
            let start = 911 + 29 * position;
            expected[start..start + 29].copy_from_slice(&words[1..]);
        }
        expected[998] = 6;
        expected[999..1004].copy_from_slice(&[999, 1000, 1001, 1002, 1003]);
        expected[1005] = 1005;
        for word in (1011..1023).step_by(2) {
            expected[word..word + 2].copy_from_slice(&[128, 0xbfffff]);
        }
        expected[1052..1058].fill(0xc00000);
        expected[1058] = 1058;
        expected[1059..1065].fill(0x400000);
        expected[1066..1068].fill(0x400000);
        expected[1091] = 1091;

        for model_byte in [0, 1, 2, 3, 4, 5, 6, 7, 255] {
            let preset = fixture(model_byte, !body_flagged);
            assert_eq!(render_program(&preset, &models, &eq).unwrap(), expected);
        }
    }
}

#[test]
fn rejects_missing_or_wrong_model_payloads() {
    let preset = fixture(0, false);
    let eq = [0; DEFAULT_EQ_WORDS];
    assert!(
        render_program(&preset, &[], &eq)
            .unwrap_err()
            .contains("missing WB2P Body asset")
    );
    let models = [model(BODY_ID, &[0; 4])];
    assert!(
        render_program(&preset, &models, &eq)
            .unwrap_err()
            .contains("must contain 1092 words")
    );
}

#[test]
fn rejects_incomplete_parameters_and_invalid_values() {
    let bytes = [0; PROGRAM_WORDS * 4];
    let models = [model(BODY_ID, &bytes)];
    let eq = [0; DEFAULT_EQ_WORDS];
    let mut preset = fixture(0, false);
    preset
        .parameters
        .retain(|p| p.group != *b"BODY" || p.index != 6);
    assert_eq!(
        render_program(&preset, &models, &eq).unwrap_err(),
        "WB2P BODY parameter 6: missing"
    );

    let tone = preset
        .parameters
        .iter_mut()
        .find(|p| p.group == *b"BODY" && p.index == 5)
        .unwrap();
    tone.value_bits = f32::NAN.to_bits();
    assert_eq!(
        render_program(&preset, &models, &eq).unwrap_err(),
        "WB2P BODY parameter 5: non-finite float"
    );
}
