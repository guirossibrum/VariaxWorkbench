//! Test-only #175 host checks and #25 application receiver observations.

mod preset_store;
#[path = "../../crates/line6-devices/src/family/variax/write/receiver_model.rs"]
mod receiver_model;
use receiver_model::{EditReceiver, Effect, Outcome};

use super::{ModelError, Profile, Receiver, Stage, VirtualControl, VirtualSessionState};
use std::collections::BTreeSet;

const BRIDGE_ON: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7];
const BRIDGE_OFF: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7];
const FULL_COUNT: &[u8] = &[4, 4, 4, 0, 0, 0]; // 1092 low-first nibbles

#[derive(Debug, PartialEq, Eq)]
enum ReplayError {
    Framing,
    Truncated,
    WrongCount,
    InvalidShape,
    StoreWithoutFull,
}

fn replay(
    chunks: impl IntoIterator<Item = Vec<u8>>,
    mut observe_frame: impl FnMut(&[u8]),
) -> Result<BTreeSet<u8>, ReplayError> {
    let mut control = VirtualControl::new([0; 192]).unwrap();
    // The virtual read-session fixture requires identification before 0x2A.
    // #175 assumes a known target and contains no identity request.
    control
        .route(1, &crate::read_session::IDENTITY_REQUEST)
        .unwrap();
    let mut frame = Vec::new();
    let mut gaps = BTreeSet::new();
    let mut full_seen = false;
    for chunk in chunks {
        match chunk.as_slice() {
            [0xb0, 79, 0..=127] | [0xc0, 0..=127] if frame.is_empty() => continue,
            _ => {}
        }
        for byte in chunk {
            match byte {
                0xf0 if frame.is_empty() => frame.push(byte),
                0..=127 if !frame.is_empty() && frame.len() < 8192 => frame.push(byte),
                0xf7 if !frame.is_empty() => {
                    frame.push(byte);
                    if frame == BRIDGE_ON || frame == BRIDGE_OFF {
                        full_seen = false;
                    } else {
                        check_frame(&frame, &mut control, &mut full_seen, &mut gaps)?;
                        observe_frame(&frame);
                    }
                    frame.clear();
                }
                _ => return Err(ReplayError::Framing),
            }
        }
    }
    if !frame.is_empty() {
        return Err(ReplayError::Truncated);
    }
    assert_eq!(control.state(), VirtualSessionState::Disabled);
    Ok(gaps)
}

fn check_frame(
    frame: &[u8],
    control: &mut VirtualControl,
    full_seen: &mut bool,
    gaps: &mut BTreeSet<u8>,
) -> Result<(), ReplayError> {
    if frame.len() < 8 || !frame.starts_with(&crate::HEADER) {
        return Err(ReplayError::Framing);
    }
    let command = frame[6];
    let body = &frame[7..frame.len() - 1];
    match command {
        0x2a => {
            control
                .route(1, frame)
                .map_err(|_| ReplayError::InvalidShape)?;
            if body == [0] {
                *full_seen = false;
            }
            return Ok(());
        }
        0x43 => {
            let count = body.get(..6).ok_or(ReplayError::Truncated)?;
            if count != FULL_COUNT {
                return Err(ReplayError::WrongCount);
            }
            if body.len() < 6 + 1092 * 6 {
                return Err(ReplayError::Truncated);
            }
            if body.len() != 6 + 1092 * 6 || body.iter().any(|&byte| byte > 15) {
                return Err(ReplayError::InvalidShape);
            }
            *full_seen = true;
        }
        0x3b if body.len() >= 18
            && body.len().is_multiple_of(6)
            && body.iter().all(|&byte| byte <= 15) => {}
        0x4c if matches!(body, [0 | 1]) => {}
        0x61 if matches!(body, [0..=59]) => {
            if !*full_seen {
                return Err(ReplayError::StoreWithoutFull);
            }
            *full_seen = false;
        }
        0x6c if body.len() == 18 => {}
        0x6d if body.is_empty() => {}
        _ => return Err(ReplayError::InvalidShape),
    }

    // No application write op is a Variax updater receiver stage. Keep that
    // boundary explicit instead of inferring firmware behavior from the host.
    let mut receiver = Receiver::new(Profile::Variax600, Stage::MainCode).unwrap();
    assert_eq!(receiver.feed(frame), Err(ModelError::WrongStage));
    assert!(!receiver.report().possible_persistent_change());
    assert_eq!(receiver.report().modeled_acknowledgment(), None);
    gaps.insert(command);
    Ok(())
}

fn guitar(command: u8, body: &[u8]) -> Vec<u8> {
    [crate::HEADER.as_slice(), &[command], body, &[0xf7]].concat()
}

fn full() -> Vec<u8> {
    guitar(0x43, &[FULL_COUNT, &[0; 1092 * 6]].concat())
}

#[test]
fn host_shape_checks_reject_short_full_wrong_count_missing_eox_and_store_without_full() {
    let mut short = full();
    short.drain(20..26);
    let mut wrong_count = full();
    wrong_count[7] = 5;
    let mut missing_eox = full();
    missing_eox.pop();
    let store = guitar(0x61, &[50]);

    for (frames, expected) in [
        (vec![short], ReplayError::Truncated),
        (vec![wrong_count], ReplayError::WrongCount),
        (vec![missing_eox], ReplayError::Truncated),
        (vec![store.clone()], ReplayError::StoreWithoutFull),
        (
            vec![full(), guitar(0x2a, &[0]), store],
            ReplayError::StoreWithoutFull,
        ),
    ] {
        let chunks = frames
            .into_iter()
            .flat_map(|frame| frame.chunks(256).map(<[u8]>::to_vec).collect::<Vec<_>>());
        assert_eq!(replay(chunks, |_| {}), Err(expected));
    }
}

// Static trace expectations use literal words and effects. No production
// encoder prepares these bodies. Send-side checks live in replay() above.
fn receiver() -> EditReceiver {
    EditReceiver {
        words: [9; 1092],
        session_enabled: false,
        dsp_bypass: 0,
        selected_bank_name: None,
    }
}

#[test]
fn application_session_flag_changes_before_the_trailing_read() {
    for (body, initial, enabled, outcome) in [
        (&[][..], true, true, Outcome::Waiting),
        (&[1][..], false, true, Outcome::Waiting),
        (&[1, 0xff, 0xff][..], false, true, Outcome::Waiting),
        (&[0, 0xff, 0xf7][..], true, false, Outcome::Complete(&[])),
        (&[0, 0xf7][..], true, false, Outcome::Complete(&[])),
        (&[1, 0xf7][..], false, true, Outcome::Complete(&[])),
        (&[2, 0][..], true, false, Outcome::Complete(&[])),
    ] {
        let mut model = receiver();
        model.session_enabled = initial;
        assert_eq!(model.receive(0x2a, body), outcome);
        assert_eq!(model.session_enabled, enabled);
        assert_eq!(model.words, [9; 1092]);
    }
}

#[test]
fn application_dsp_bypass_clear_requires_a_parsed_argument() {
    let mut model = receiver();
    let clear = guitar(0x4c, &[0]);
    let chunks = [
        guitar(0x2a, &[1]),
        guitar(0x4c, &[1]),
        clear.clone(),
        guitar(0x2a, &[0]),
    ];

    // The host replay observes an attempted clear. Simulate that one frame
    // failing to reach its handler while the other frames are delivered.
    assert_eq!(
        replay(chunks, |frame| {
            if frame != clear.as_slice() {
                assert_eq!(model.receive(frame[6], &frame[7..]), Outcome::Complete(&[]));
            }
        }),
        Ok(BTreeSet::from([0x4c]))
    );
    assert!(!model.session_enabled);
    assert_eq!(model.dsp_bypass, 1);

    assert_eq!(model.receive(clear[6], &clear[7..]), Outcome::Complete(&[]));
    assert_eq!(model.dsp_bypass, 0);
    assert!(!model.session_enabled);
    assert_eq!(model.words, [9; 1092]);
}

#[test]
fn application_dsp_bypass_updates_before_the_trailing_poll_finishes() {
    // Each row starts at handler entry. The next nonempty poll may be
    // a byte other than EOX, and is consumed by the same handler.
    for (body, bypass, outcome) in [
        (&[][..], 1, Outcome::Waiting),
        (&[2, 0xff, 0xff][..], 2, Outcome::Waiting),
        (&[2, 0xff, 0x4c][..], 2, Outcome::Complete(&[])),
        (&[0, 0xff][..], 0, Outcome::Waiting),
        (&[0, 0xff, 0xf7][..], 0, Outcome::Complete(&[])),
    ] {
        let mut model = receiver();
        model.session_enabled = true;
        model.dsp_bypass = 1;
        assert_eq!(model.receive(0x4c, body), outcome);
        assert_eq!(model.dsp_bypass, bypass);
        assert!(model.session_enabled);
        assert_eq!(model.words, [9; 1092]);
    }
}

#[test]
fn application_full_upload_keeps_accepted_words_across_rejection_and_waiting() {
    let valid = [3, 0, 0, 0, 0, 0];
    let mut body = [FULL_COUNT, &[0; 1092 * 6], &[0xf7]].concat();
    body[6..12].copy_from_slice(&valid);
    body[6 * 1092..6 * 1093].copy_from_slice(&valid);

    // The checksum covers indices 1089 and 1090 as well as the host sum.
    let mut bad_checksum = body.clone();
    bad_checksum[6 * 1091] = 1;
    let mut bad_trailer = body.clone();
    *bad_trailer.last_mut().unwrap() = 0;

    let mut expected = [0; 1092];
    expected[0] = 3;
    expected[1091] = 3;
    for (body, outcome) in [
        (body.as_slice(), Outcome::Complete(&[Effect::Reload])),
        (&body[..body.len() - 1], Outcome::Waiting),
        (&bad_trailer, Outcome::Complete(&[Effect::Reply(0x66)])),
    ] {
        let mut model = receiver();
        // The static dispatcher does not require the editor-session flag
        // for 0x43. Keep it off in these fixtures.
        assert_eq!(model.receive(0x43, body), outcome);
        assert_eq!(model.words, expected);
        assert!(!model.session_enabled);
    }

    let mut model = receiver();
    assert_eq!(model.receive(0x43, &bad_checksum), Outcome::Complete(&[]));
    expected[1090] = 1;
    assert_eq!(model.words, expected);

    let mut model = receiver();
    let prefix = [&body[..12], &[0xf7]].concat();
    assert_eq!(model.receive(0x43, &prefix), Outcome::Waiting);
    let mut expected = [9; 1092];
    expected[0] = 3;
    assert_eq!(model.words, expected);
}

#[test]
fn application_difference_distinguishes_run_boundaries_from_partial_words() {
    let run = [
        1, 0, 0, 0, 0, 0, // count
        2, 0, 0, 0, 0, 0, // start
        5, 0, 0, 0, 0, 0, // data
    ];
    let terminal = [
        1, 0, 0, 0, 0, 0, // count
        2, 4, 4, 0, 0, 0, // last editable word, 1090
        8, 0, 0, 0, 0, 0, // data
    ];

    let empty_run = [0; 12];
    for (body, terminal_word, outcome) in [
        (
            [&empty_run[..], &run, &terminal, &[0xf7]].concat(),
            8,
            Outcome::Complete(&[Effect::Reply(0x71), Effect::Reload]),
        ),
        ([&run[..], &terminal[..8]].concat(), 9, Outcome::Waiting),
        (
            [&run[..], &terminal[..13], &[0xf7]].concat(),
            9,
            Outcome::Waiting,
        ),
        (
            [&run[..], &terminal[..17], &[0xf7]].concat(),
            0x700008,
            Outcome::Waiting,
        ),
        (run.to_vec(), 9, Outcome::Waiting),
    ] {
        let mut model = receiver();
        model.session_enabled = true;
        assert_eq!(model.receive(0x3b, &body), outcome);
        let mut expected = [9; 1092];
        expected[2] = 5;
        expected[1090] = terminal_word;
        assert_eq!(model.words, expected);
        assert!(model.session_enabled);
    }
}

const PRIOR_BANK_NAME: [u8; 18] = *b"Prior bank\0\0\0\0\0\0\0\0";
const REQUESTED_BANK_NAME: [u8; 18] = *b"Updated bank\0\0\0\0\0\0";

#[test]
fn application_bank_write_intent_precedes_the_trailing_read() {
    for (body, expected_ram, outcome) in [
        (&[][..], Some(PRIOR_BANK_NAME), Outcome::Waiting),
        (&REQUESTED_BANK_NAME[..17], None, Outcome::Waiting),
        (
            REQUESTED_BANK_NAME.as_slice(),
            Some(REQUESTED_BANK_NAME),
            Outcome::BankTableCommitIntent {
                trailer_available: false,
            },
        ),
        (
            &[REQUESTED_BANK_NAME.as_slice(), &[0xff, 0xff]].concat(),
            Some(REQUESTED_BANK_NAME),
            Outcome::BankTableCommitIntent {
                trailer_available: false,
            },
        ),
        (
            &[REQUESTED_BANK_NAME.as_slice(), &[0xff, 0xf7]].concat(),
            Some(REQUESTED_BANK_NAME),
            Outcome::BankTableCommitIntent {
                trailer_available: true,
            },
        ),
    ] {
        let mut model = receiver();
        model.selected_bank_name = Some(PRIOR_BANK_NAME);
        assert_eq!(model.receive(0x6c, body), outcome);
        assert_eq!(model.selected_bank_name, expected_ram);
        assert_eq!(model.words, [9; 1092]);
    }
}

#[test]
fn application_bank_readback_observes_the_fixture_ram_entry() {
    let mut model = receiver();
    model.selected_bank_name = Some(PRIOR_BANK_NAME);
    let request = guitar(0x6d, &[]);
    let rename = guitar(0x6c, &REQUESTED_BANK_NAME);

    // The host trace includes the rename request. In this fixture only the
    // read reaches the model, so the observed RAM name differs from the request.
    assert_eq!(
        replay(
            [
                guitar(0x2a, &[1]),
                rename.clone(),
                request.clone(),
                guitar(0x2a, &[0]),
            ],
            |frame| {
                if frame[6] == 0x6d {
                    let observed = model.receive(frame[6], &frame[7..]);
                    assert_eq!(observed, Outcome::BankNameReplyFromRam(PRIOR_BANK_NAME));
                    assert_ne!(observed, Outcome::BankNameReplyFromRam(REQUESTED_BANK_NAME));
                }
            },
        ),
        Ok(BTreeSet::from([0x6c, 0x6d]))
    );
    assert_eq!(model.selected_bank_name, Some(PRIOR_BANK_NAME));

    assert_eq!(
        model.receive(rename[6], &rename[7..]),
        Outcome::BankTableCommitIntent {
            trailer_available: true
        }
    );
    assert_eq!(model.receive(0x6d, &[]), Outcome::Waiting);
    assert_eq!(model.receive(0x6d, &[0]), Outcome::Unknown);
    assert_eq!(
        model.receive(request[6], &request[7..]),
        Outcome::BankNameReplyFromRam(REQUESTED_BANK_NAME)
    );
    assert_eq!(model.selected_bank_name, Some(REQUESTED_BANK_NAME));
    assert_eq!(model.words, [9; 1092]);
}

#[test]
#[ignore = "requires original Workbench transcripts generated by verify_variax_write.py"]
fn original_write_transcripts() {
    let root = std::env::var_os("VARIAX_WRITE_REFERENCE").expect("run verify_variax_write.py");
    let root = std::path::Path::new(&root);
    for index in 0..60 {
        for (kind, expected) in [
            ("edit", &[0x3b, 0x43, 0x4c][..]),
            ("store", &[0x43, 0x4c, 0x61]),
            ("bank", &[0x4c, 0x6c, 0x6d]),
        ] {
            let path = root.join(format!("reference-{index}-{kind}.txt"));
            let transcript = std::fs::read_to_string(path).unwrap();
            let chunks = transcript.lines().filter_map(|line| {
                let (action, data) = line.split_once(' ').unwrap();
                match action {
                    "out" => Some(
                        data.as_bytes()
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|pair| {
                                u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()
                            })
                            .collect::<Vec<_>>(),
                    ),
                    "pause" => None,
                    _ => panic!("unknown transcript event {action}"),
                }
            });
            let mut model = receiver();
            let mut sessions = Vec::new();
            let mut edits = Vec::new();
            let gaps = replay(chunks, |frame| {
                let command = frame[6];
                let expected = match command {
                    0x2a => &[][..],
                    0x43 => &[Effect::Reload],
                    0x3b => &[Effect::Reply(0x71), Effect::Reload],
                    _ => return,
                };
                assert_eq!(
                    model.receive(command, &frame[7..]),
                    Outcome::Complete(expected),
                    "slot {index} {kind}, opcode {command:#04x}"
                );
                if command == 0x2a {
                    sessions.push(model.session_enabled);
                } else {
                    assert!(model.session_enabled);
                    edits.push(command);
                }
            })
            .unwrap_or_else(|error| panic!("slot {index} {kind}: {error:?}"));
            assert_eq!(gaps, expected.iter().copied().collect());
            assert_eq!(sessions, [true, false], "slot {index} {kind}");
            let expected_edits: &[_] = match kind {
                "edit" => &[0x43, 0x3b, 0x3b, 0x43],
                "store" => &[0x43],
                "bank" => &[],
                _ => unreachable!(),
            };
            assert_eq!(edits, expected_edits, "slot {index} {kind}");
        }
    }
}
