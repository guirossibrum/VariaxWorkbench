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
                group: group.as_bytes().try_into().unwrap(),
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

#[test]
fn edited_parameters_feed_the_same_program_writer_through_history() {
    use crate::{
        HistoryAction::*,
        session_log::{Disposition, Endpoint, Operation, WidgetInput},
        workbench_hd_editor::{Action, Document, ParameterKey, ParameterValue::*},
    };

    let body = [0; PROGRAM_WORDS * 4];
    let flagged_body = {
        let mut words = [0; PROGRAM_WORDS];
        words[1] = PITCH_FX_FLAG;
        le_bytes(&words)
    };
    let pickup = [0; PICKUP_WORDS * 4];
    let replacement_pickup = {
        let mut words = [0; PICKUP_WORDS];
        words[0] = 0xff;
        le_bytes(&words)
    };
    let models = [
        model(BODY_ID, &body),
        model(BODY_ID + 1, &flagged_body),
        model(PICKUP_ID, &pickup),
        model(PICKUP_ID + 1, &pickup),
        model(PICKUP_ID + 2, &pickup),
        model(PICKUP_ID + 3, &replacement_pickup),
    ];
    let eq = [123; DEFAULT_EQ_WORDS];
    let mut preset = fixture(42, false);
    preset.parameters.insert(
        0,
        PresetParameter {
            group: *b"BODY",
            index: 5,
            type_tag: 1,
            value_bits: 0,
        },
    );
    let original = render_program(&preset, &models, &eq).unwrap();
    let mut document = Document::new(preset.clone());
    let operation = Operation::begin(Endpoint::WorkbenchHd);
    let apply = |document: &mut Document, action| {
        assert_eq!(
            document
                .apply(action, WidgetInput::Other, &operation)
                .unwrap(),
            Disposition::Applied
        );
    };
    for (group, index, value) in [
        ("BODY", 0, Integer(BODY_ID + 1)),
        ("BODY", 1, Integer(77)),
        ("BODY", 5, Float(0.25)),
        ("PUP1", 0, Integer(PICKUP_ID + 3)),
        ("PUP2", 3, Float(1.0)),
        ("PUP3", 1, Integer(0)),
        ("STRG", 0, Float(0.0)),
        ("ALTT", 1, Float(12.0)),
        ("PIFX", 0, Integer(1)),
    ] {
        let key = ParameterKey::new(group, index).unwrap();
        apply(&mut document, Action::SetParameter { key, value });
    }
    let edited = document.render(&models, &eq).unwrap();
    assert_eq!(edited[1], PITCH_FX_FLAG);
    assert_eq!(edited[36], 64);
    assert_eq!(edited[692], 0);
    assert_eq!(edited[905], 0xff);
    assert_eq!(edited[998], 4);
    assert_eq!(edited[1000], 77);
    assert_eq!(edited[1019..1021], [128, 0x400000]);
    assert_eq!(edited[1052], 0x7fffff);
    assert_eq!(edited[1059], 0);
    assert_eq!(edited[851..857], original[851..857]);
    assert_eq!(edited[1091], original[1091]);
    assert_eq!(document.parameters()[0], preset.parameters[0]);
    assert!(document.is_dirty());

    apply(&mut document, Action::History(Undo));
    assert_eq!(document.render(&models, &eq).unwrap()[1], 0);
    apply(&mut document, Action::History(Redo));
    assert_eq!(document.render(&models, &eq).unwrap(), edited);
    apply(&mut document, Action::History(RevertToOriginal));
    assert_eq!(document.parameters(), preset.parameters);
    assert_eq!(document.render(&models, &eq).unwrap(), original);
    assert!(!document.is_dirty());
    apply(&mut document, Action::History(Undo));
    assert_eq!(document.render(&models, &eq).unwrap(), edited);
}

#[test]
fn rejected_and_noop_edits_preserve_redo_and_a_gesture_is_one_step() {
    use crate::{
        HistoryAction::*,
        session_log::{Disposition, Endpoint, Operation, WidgetInput},
        workbench_hd_editor::{Action, Document, ParameterKey, ParameterValue::*},
    };

    let mut preset = fixture(42, false);
    preset.parameters.retain(|p| p.group != *b"STRG");
    let mut document = Document::new(preset);
    let operation = Operation::begin(Endpoint::WorkbenchHd);
    let tone = ParameterKey::new("BODY", 5).unwrap();
    let set = |key, value| Action::SetParameter { key, value };
    let apply =
        |document: &mut Document, action| document.apply(action, WidgetInput::Other, &operation);

    document.begin_gesture();
    apply(&mut document, set(tone, Float(0.25))).unwrap();
    apply(&mut document, set(tone, Float(0.75))).unwrap();
    document.end_gesture();
    assert_eq!(
        apply(&mut document, Action::History(Undo)),
        Ok(Disposition::Applied)
    );
    assert!(!document.can_restore(Undo));
    assert!(document.can_restore(Redo));
    assert!(!document.is_dirty());

    let body_asset = ParameterKey::new("BODY", 0).unwrap();
    let absent = ParameterKey::new("STRG", 0).unwrap();
    for action in [
        set(tone, Integer(1)),
        set(tone, Float(f32::NAN)),
        set(body_asset, Integer(PICKUP_ID)),
        set(absent, Float(0.0)),
    ] {
        assert!(apply(&mut document, action).is_err());
    }
    assert!(ParameterKey::new("PUP2", 5).is_err());
    assert!(ParameterKey::new("SYST", 0).is_err());
    assert_eq!(
        apply(&mut document, set(tone, Float(0.5))),
        Ok(Disposition::NoOp)
    );
    assert_eq!(
        apply(&mut document, Action::History(Redo)),
        Ok(Disposition::Applied)
    );
    assert_eq!(
        document.parameter(tone).unwrap().value_bits,
        0.75_f32.to_bits()
    );

    apply(&mut document, Action::History(Undo)).unwrap();
    apply(&mut document, set(tone, Float(0.125))).unwrap();
    assert_eq!(
        apply(&mut document, Action::History(Redo)),
        Ok(Disposition::NoOp)
    );
}
