//! Deterministic transcripts for the checked, DSP-bypassed library read.
use super::*;
use std::{collections::HashSet, panic, time::Instant};

#[derive(Default, Debug, PartialEq, Eq, Hash)]
struct Input {
    wire: Script,
    fail_writes: Vec<usize>,
    cancel_after_presets: Option<usize>,
    denied_operation: Option<usize>,
}

impl From<Script> for Input {
    fn from(wire: Script) -> Self {
        Self {
            wire,
            ..Self::default()
        }
    }
}

#[derive(Debug)]
enum Expected {
    Complete,
    Silent,
    IncompleteIdentity,
    UnsupportedIdentity,
    Blocked(usize),
    Interrupted {
        processed: usize,
        reason: &'static str,
        return_verified: bool,
        bridge_error: bool,
    },
    Ambiguous,
    UnverifiedReturn,
    BridgeError,
    Cleanup(&'static str),
}

fn full(original: u8) -> Script {
    refresh_identity(whole_sweep(original, false, true))
}

fn finish_partial(wire: &mut Script, reached_start: bool) {
    dsp(wire, false);
    if reached_start {
        select(wire, 4, 4);
    }
    end(wire);
}

fn bank_reply_writes(wire: &Script) -> impl Iterator<Item = usize> + '_ {
    wire.iter()
        .enumerate()
        .filter_map(|(i, (request, _))| (request == &[0x6d]).then_some(i + 1))
}

fn preset_writes(wire: &Script) -> impl Iterator<Item = usize> + '_ {
    wire.iter()
        .enumerate()
        .filter_map(|(i, (request, _))| (request.first() == Some(&0xc0)).then_some(i))
}

fn missing_bank(wire: &Script, bank: usize) -> Script {
    let at = bank_reply_writes(wire).nth(bank).unwrap();
    let mut partial = wire[..=at].to_vec();
    partial[at].1.clear();
    finish_partial(&mut partial, true);
    partial
}

fn stopped(wire: &Script, count: usize) -> Script {
    let stop = if count.is_multiple_of(5) {
        bank_reply_writes(wire).nth(count / 5 - 1).unwrap() - 2
    } else {
        preset_writes(wire).nth(count).unwrap()
    };
    let mut partial = wire[..stop].to_vec();
    finish_partial(&mut partial, true);
    partial
}

fn interrupted(processed: usize, reason: &'static str) -> Expected {
    Expected::Interrupted {
        processed,
        reason,
        return_verified: true,
        bridge_error: false,
    }
}

// v1 pins the distinct inputs covered before the expansion. Quiet/observed
// reruns in diagnostics use the same key. The operation is fixed by this module.
fn baseline_v1() -> Vec<(&'static str, Input, Expected)> {
    let wire = full(4);
    let silent = (IDENTITY.into(), vec![]);
    let tail = (IDENTITY.into(), vec![vec![0xf7]]);
    let mut retry = full(85);
    retry.insert(0, silent.clone());
    let mut rows = vec![
        ("full", full(85).into(), Expected::Complete),
        ("silent then verified", retry.into(), Expected::Complete),
        (
            "two silent replies",
            vec![silent.clone(); 2].into(),
            Expected::Silent,
        ),
        (
            "incomplete retry",
            vec![
                (IDENTITY.into(), vec![VARIAX_600[6..].to_vec()]),
                (IDENTITY.into(), vec![VARIAX_600[..6].to_vec()]),
            ]
            .into(),
            Expected::IncompleteIdentity,
        ),
        (
            "unsupported",
            vec![(IDENTITY.into(), packets(&VARIAX_600))].into(),
            Expected::UnsupportedIdentity,
        ),
        (
            "stop after two",
            Input {
                wire: stopped(&wire, 2),
                cancel_after_presets: Some(2),
                ..Input::default()
            },
            interrupted(2, "cancelled"),
        ),
        (
            "missing first bank",
            missing_bank(&wire, 0).into(),
            interrupted(5, "Timed out"),
        ),
        (
            "ambiguous",
            refresh_identity(whole_sweep(4, true, true)).into(),
            Expected::Ambiguous,
        ),
        (
            "bridge release",
            Input {
                fail_writes: vec![wire.len() - 1],
                wire: wire.clone(),
                ..Input::default()
            },
            Expected::BridgeError,
        ),
        (
            "orphan then incomplete",
            vec![
                tail.clone(),
                (IDENTITY.into(), vec![VARIAX_600_310[..10].to_vec()]),
            ]
            .into(),
            Expected::IncompleteIdentity,
        ),
        (
            "silent then orphan",
            vec![silent, tail].into(),
            Expected::IncompleteIdentity,
        ),
    ];
    let partial = missing_bank(&wire, 0);
    rows.push((
        "missing first bank and bridge failure",
        Input {
            fail_writes: vec![partial.len() - 1],
            wire: partial,
            ..Input::default()
        },
        Expected::Interrupted {
            processed: 5,
            reason: "Timed out",
            return_verified: true,
            bridge_error: true,
        },
    ));
    rows.extend(OPERATIONS.iter().enumerate().map(|(index, _)| {
        (
            "denied gate",
            Input {
                denied_operation: Some(index),
                ..Input::default()
            },
            Expected::Blocked(index),
        )
    }));
    rows
}

fn exercise(input: &Input, expected: &Expected) {
    let mut quiet = Quiet;
    let policy = Policy(input.denied_operation.map(|index| OPERATIONS[index]));
    let mut fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, input.wire.clone());
    fake.fail_at.clone_from(&input.fail_writes);
    let mut session = Session::new(fake, &policy, &mut quiet);
    let count = Cell::new(0);
    let mut progress = Vec::new();
    let result = refresh_on_with_dsp(
        &mut session,
        || input.cancel_after_presets == Some(count.get()),
        |preset| {
            progress.push(preset);
            count.set(count.get() + 1);
        },
        true,
    );
    session.link.assert_finished();
    assert_eq!(session.link.writes.len(), input.wire.len());
    assert!(
        progress
            .iter()
            .copied()
            .eq(Preset::all().take(progress.len()))
    );
    match (expected, result) {
        (
            Expected::Complete
            | Expected::UnverifiedReturn
            | Expected::BridgeError
            | Expected::Ambiguous,
            Ok(capture),
        ) => {
            assert_eq!(progress.len(), 60);
            assert_eq!(capture.identified.reply, VARIAX_600_310);
            assert_eq!(capture.library.bank_names.len(), 12);
            for (index, (bank, name)) in capture.library.bank_names.iter().enumerate() {
                assert_eq!(usize::from(*bank), index);
                assert_eq!(name.reply, bank_reply(format!("Bank {index}").as_bytes()));
            }
            let original = capture.library.original.unwrap().raw;
            let original_program = original[191];
            assert_eq!(original, metadata(original_program));
            assert_eq!(capture.library.presets.len(), 60);
            for ((preset, data), visited) in capture.library.presets.iter().zip(progress) {
                assert_eq!(*preset, visited);
                let program =
                    if matches!(expected, Expected::Ambiguous) && preset.program_number() == 3 {
                        4
                    } else {
                        preset.program_number()
                    };
                assert_eq!(data.raw, metadata(program));
            }
            let to = Preset::all()
                .find(|preset| preset.program_number() == original_program)
                .unwrap();
            let expected_return = if matches!(expected, Expected::Ambiguous) {
                Restore::NoUniqueMatch { matches: 2 }
            } else {
                Restore::Switched {
                    to,
                    verified: !matches!(expected, Expected::UnverifiedReturn),
                }
            };
            assert_eq!(capture.restore, expected_return);
            if matches!(expected, Expected::BridgeError) {
                assert!(
                    capture
                        .release_error
                        .unwrap()
                        .contains("PODxt Variax-messages release failed")
                );
            } else {
                assert_eq!(capture.release_error, None);
            }
        }
        (
            Expected::Interrupted {
                processed,
                reason,
                return_verified,
                bridge_error,
            },
            Err(RefreshError::Incomplete {
                reason: actual,
                restore,
                release_error,
            }),
        ) => {
            assert_eq!(progress.len(), *processed);
            assert!(actual.contains(reason), "{actual}");
            let returned = Preset::new(0, 0).unwrap();
            if *return_verified {
                assert_eq!(
                    restore,
                    Restore::Switched {
                        to: returned,
                        verified: true
                    }
                );
            } else {
                assert_eq!(restore, Restore::NoUniqueMatch { matches: 0 });
            }
            assert_eq!(release_error.is_some(), *bridge_error, "{release_error:?}");
            if let Some(error) = release_error {
                assert!(
                    error.contains("PODxt Variax-messages release failed"),
                    "{error}"
                );
            }
        }
        (
            Expected::Cleanup(reason),
            Err(RefreshError::Preparation {
                message,
                cleanup_failed: true,
            }),
        ) => {
            assert!(message.contains(reason), "{message}");
        }
        (Expected::Silent, Err(RefreshError::PreflightMiss(PreflightMiss::Silent)))
        | (
            Expected::IncompleteIdentity,
            Err(RefreshError::PreflightMiss(PreflightMiss::IncompleteSecondReply)),
        ) => assert!(progress.is_empty()),
        (Expected::UnsupportedIdentity, Err(RefreshError::Read(error))) => {
            assert!(error.contains("Expected Variax 300/600"), "{error}");
            assert!(progress.is_empty());
        }
        (Expected::Blocked(index), Err(RefreshError::Read(error))) => {
            assert!(
                error.contains(&format!("{:?}", OPERATIONS[*index])),
                "{error}"
            );
            assert!(progress.is_empty());
        }
        (expected, actual) => panic!("expected {expected:?}, got {:?}", actual.err()),
    }
}

fn verify(label: &str, input: &Input, expected: &Expected) {
    if let Err(failure) = panic::catch_unwind(|| exercise(input, expected)) {
        eprintln!(
            "checked sweep {label}: {expected:?}, {} writes, faults {:?}, cancel {:?}, denied {:?}",
            input.wire.len(),
            input.fail_writes,
            input.cancel_after_presets,
            input.denied_operation
        );
        panic::resume_unwind(failure);
    }
}

#[test]
fn checked_sweep_transport_baseline_and_matrix() {
    let start = Instant::now();
    let baseline = baseline_v1();
    let baseline_count = baseline.len();
    let mut distinct = HashSet::new();
    for (index, (label, input, expected)) in baseline.into_iter().enumerate() {
        let label = format!("v1/{index}/{label}");
        verify(&label, &input, &expected);
        assert!(distinct.insert(input), "{label} duplicates an earlier key");
    }
    assert_eq!(baseline_count, 17);
    let wire = full(4);
    let programs: Vec<_> = preset_writes(&wire).collect();
    let banks: Vec<_> = bank_reply_writes(&wire).collect();
    let mut counts = [0; 9];
    let mut run = |class: usize, label: String, input: Input, expected: Expected| {
        verify(&label, &input, &expected);
        assert!(distinct.insert(input), "{label} duplicates an earlier key");
        counts[class] += 1;
    };

    // Shift packet boundaries at identity, both metadata spans, names and
    // return readback while the expected outbound transcript stays fixed.
    let sites = [
        0,
        3,
        4,
        programs[16] + 1,
        programs[43] + 2,
        banks[0],
        banks[6],
        banks[11],
        programs[60] + 1,
        programs[60] + 2,
    ];
    for at in sites {
        let message = wire[at].1.concat();
        for width in [1, 5, 7, 13] {
            let mut fragmented = wire.clone();
            fragmented[at].1 = message.chunks(width).map(<[u8]>::to_vec).collect();
            run(
                0,
                format!("fragment/write {at}/width {width}"),
                fragmented.into(),
                Expected::Complete,
            );
        }
    }
    for (index, &at) in banks.iter().enumerate() {
        if index != 0 {
            run(
                1,
                format!("missing bank {index}/write {at}"),
                missing_bank(&wire, index).into(),
                interrupted(5 * (index + 1), "Timed out"),
            );
        }
        let mut bad = missing_bank(&wire, index);
        let mut message = wire[at].1.concat();
        message[7] = 0x01;
        bad[at].1 = packets(&message);
        run(
            2,
            format!("invalid bank ASCII {index}/write {at}/reply byte 7"),
            bad.into(),
            interrupted(5 * (index + 1), "Invalid ASCII"),
        );
    }
    for count in [
        1, 3, 4, 5, 6, 10, 11, 15, 20, 26, 30, 35, 40, 44, 45, 50, 55, 56, 57, 58, 59, 60,
    ] {
        run(
            3,
            format!("cancel after preset {count}"),
            Input {
                wire: stopped(&wire, count),
                cancel_after_presets: Some(count),
                ..Input::default()
            },
            interrupted(count, "cancelled"),
        );
    }
    for index in [0, 1, 4, 5, 19, 29, 42, 58, 59] {
        for offset in [0, 1, 2] {
            let at = programs[index] + offset;
            let mut partial = wire[..=at].to_vec();
            partial[at].1.clear();
            finish_partial(&mut partial, index != 0);
            run(
                4,
                format!("transport write error/preset {index}/write {at}"),
                Input {
                    wire: partial,
                    fail_writes: vec![at],
                    ..Input::default()
                },
                Expected::Interrupted {
                    processed: index,
                    reason: "simulated write failure",
                    return_verified: index != 0,
                    bridge_error: false,
                },
            );
        }
    }
    for wrong in [3, 59, 84, 108] {
        let mut mismatch = wire[..programs[60]].to_vec();
        select(&mut mismatch, 4, wrong);
        end(&mut mismatch);
        run(
            5,
            format!("unverified return/readback preset {wrong}"),
            mismatch.into(),
            Expected::UnverifiedReturn,
        );
    }
    for bank in [0, 4, 8, 11] {
        let partial = missing_bank(&wire, bank);
        let session_off = partial.len() - 2;
        let bridge_off = partial.len() - 1;
        let dsp_restore = partial.len() - 6;
        for at in [session_off, dsp_restore] {
            let (script, reason) = if at == dsp_restore {
                let mut failed = partial[..=at].to_vec();
                failed.push((vec![0xf7], vec![]));
                end(&mut failed);
                (failed, "Variax DSP restore failed")
            } else {
                (partial.clone(), "Session off failed")
            };
            run(
                6,
                format!("cleanup after bank {bank}/write {at}"),
                Input {
                    wire: script,
                    fail_writes: vec![at],
                    ..Input::default()
                },
                Expected::Cleanup(reason),
            );
        }
        if bank != 0 {
            run(
                6,
                format!("bridge cleanup after bank {bank}/write {bridge_off}"),
                Input {
                    wire: partial,
                    fail_writes: vec![bridge_off],
                    ..Input::default()
                },
                Expected::Interrupted {
                    processed: 5 * (bank + 1),
                    reason: "Timed out",
                    return_verified: true,
                    bridge_error: true,
                },
            );
        }
    }
    for index in [1, 17, 35, 59] {
        for offset in [1, 2] {
            let at = programs[index] + offset;
            let mut silent = wire[..=at].to_vec();
            silent[at].1.clear();
            finish_partial(&mut silent, true);
            run(
                7,
                format!("missing metadata/preset {index}/write {at}"),
                silent.into(),
                interrupted(index, "Timed out"),
            );
            let mut message = wire[at].1.concat();
            message.pop();
            let mut truncated = wire[..at].to_vec();
            truncated.extend(vec![(wire[at].0.clone(), packets(&message)); 3]);
            finish_partial(&mut truncated, true);
            run(
                8,
                format!(
                    "unterminated metadata/preset {index}/write {at}/omit F7 on all 3 attempts"
                ),
                truncated.into(),
                interrupted(index, "Failed after 3 attempts"),
            );
        }
    }
    assert_eq!(counts, [40, 11, 12, 22, 27, 4, 11, 8, 8]);
    assert!(distinct.len() >= baseline_count * 5);
    eprintln!(
        "checked sweep: {baseline_count} baseline + {counts:?} new = {} unique inputs in {:?}",
        distinct.len(),
        start.elapsed()
    );
}
