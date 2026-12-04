use super::*;
use std::{collections::HashSet, time::Instant};

const APPLICATION: OperatingMode = OperatingMode::Application;
const BOOT: OperatingMode = OperatingMode::BootCode;
const FAULTS: [Fault; 3] = [Fault::Timeout, Fault::Disconnect, Fault::PowerLoss];
const CODE_START: usize = 13;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Operation {
    CheckFrame,
    Timeout,
    Disconnect,
    PowerLoss,
    RefuseProfile,
    RefuseUnalignedSource,
}

impl From<Fault> for Operation {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Timeout => Self::Timeout,
            Fault::Disconnect => Self::Disconnect,
            Fault::PowerLoss => Self::PowerLoss,
        }
    }
}

#[derive(Debug, Hash, PartialEq, Eq)]
struct ScenarioKey {
    boot_mode: bool,
    operation: Operation,
    bytes: [u8; 32],
}

impl ScenarioKey {
    // The suite fixes the receiver stage to MainCode. Repartitioning the same
    // bytes does not add a case. Interrupted streams use only the fed prefix.
    fn new(mode: OperatingMode, operation: Operation, bytes: &[u8]) -> Self {
        Self {
            boot_mode: mode == BOOT,
            operation,
            bytes: Sha256::digest(bytes).into(),
        }
    }
}

fn code_frame(words: usize) -> Vec<u8> {
    wire::variax(Stage::MainCode, &main_payload(words))
        .unwrap()
        .concat()
}

// Preserve the original test functions and replay them against the v1 inventory.
// Tests also exercise other stages or software subsystems. Those inputs are
// retained in their original tests and do not contribute to the main-code count.
fn baseline_v1() -> HashSet<ScenarioKey> {
    original_host_word_boundaries_match_independent_receiver();
    malformed_main_streams_fail_without_inventing_a_write_or_rollback();
    additive_checksum_is_not_authentication_or_content_identity();
    model_stage_and_bounds_guards_are_not_claimed_as_hardware_protection();
    boot_mode_is_an_assumption_and_rom_recovery_remains_unsupported();
    every_single_bit_mutation_of_a_small_code_transfer_is_declined();

    let mut known = HashSet::new();
    let mut add = |mode, operation, bytes: &[u8]| {
        assert!(known.insert(ScenarioKey::new(mode, operation, bytes)));
    };
    add(
        APPLICATION,
        Operation::CheckFrame,
        &code_frame(0)[..CODE_START],
    );
    for words in [1, 2, 31, 32, 33, 64, 65] {
        add(APPLICATION, Operation::CheckFrame, &code_frame(words));
    }
    let frame = code_frame(33);
    for at in [0, 1, 6, 7, 12, 13, 30, frame.len() - 1] {
        add(APPLICATION, Operation::CheckFrame, &frame[..at]);
    }
    let mut corrupted = frame.clone();
    corrupted[CODE_START] ^= 1;
    add(APPLICATION, Operation::CheckFrame, &corrupted);
    for fault in FAULTS {
        add(APPLICATION, fault.into(), &frame[..20]);
    }
    for payload in [[1, 0, 0, 2, 0, 0], [2, 0, 0, 1, 0, 0]] {
        let frame = wire::variax(Stage::MainCode, &payload).unwrap().concat();
        add(APPLICATION, Operation::CheckFrame, &frame);
    }
    add(APPLICATION, Operation::RefuseProfile, &[]);
    let wrong = wire::variax(Stage::EraseUser, &[]).unwrap();
    add(APPLICATION, Operation::CheckFrame, &wrong[0]);
    add(APPLICATION, Operation::CheckFrame, &[0; 8193]);
    add(APPLICATION, Operation::RefuseUnalignedSource, &[1, 2, 3, 4]);
    let mut bad = code_frame(1)[..CODE_START].to_vec();
    bad.push(0x10);
    add(APPLICATION, Operation::CheckFrame, &bad);
    add(BOOT, Operation::PowerLoss, &code_frame(2));
    let small = code_frame(1);
    for at in 0..small.len() {
        for bit in 0..8 {
            let mut corrupted = small.clone();
            corrupted[at] ^= 1 << bit;
            add(APPLICATION, Operation::CheckFrame, &corrupted);
        }
    }
    assert_eq!(known.len(), 236);
    known
}

fn run(label: &str, test: impl FnOnce() + std::panic::UnwindSafe) {
    if let Err(payload) = std::panic::catch_unwind(test) {
        eprintln!("Variax receiver simulation, {label}");
        std::panic::resume_unwind(payload);
    }
}

fn feed_parts(receiver: &mut Receiver, input: &[u8]) -> Result<(), ModelError> {
    let mut consumed = 0;
    for width in [1, 5, 17, 191, 4093].into_iter().cycle() {
        let end = (consumed + width).min(input.len());
        receiver.feed(&input[consumed..end])?;
        consumed = end;
        if consumed == input.len() {
            return Ok(());
        }
    }
    unreachable!("the finite input cannot exhaust the chunk schedule")
}

fn buffered_at(at: usize, frame_len: usize) -> usize {
    at.saturating_sub(CODE_START)
        .min(frame_len - CODE_START - 1)
}

fn assert_boundary(report: &ReceiverReport, mode: OperatingMode, received: usize) {
    assert_eq!(report.stage(), Stage::MainCode);
    assert_eq!(report.mode(), mode);
    assert_eq!(report.received_nibbles(), received);
    assert!(!report.erase_intent());
    assert!(!report.hardware_safe());
    assert!(!report.durability_known());
    assert!(!report.peripheral_helpers_modeled());
}

fn assert_completed(report: &ReceiverReport, words: usize) {
    assert_eq!(report.integrity(), Integrity::Additive24Matched);
    assert_eq!(report.programming_intent_bytes(), words * 3);
    assert!(report.possible_persistent_change());
    assert_eq!(report.modeled_acknowledgment(), Some(0x71));
}

fn assert_refused_or_uncommitted(report: &ReceiverReport) {
    assert_eq!(report.integrity(), Integrity::NotChecked);
    assert_eq!(report.programming_intent_bytes(), 0);
    assert!(!report.possible_persistent_change());
    assert_eq!(report.modeled_acknowledgment(), None);
}

fn assert_rejected(
    mode: OperatingMode,
    input: &[u8],
    during_feed: bool,
    error: ModelError,
    received: usize,
) {
    let mut receiver = Receiver::in_mode(Profile::Variax600, mode, Stage::MainCode).unwrap();
    let feed = feed_parts(&mut receiver, input);
    if during_feed {
        assert_eq!(feed, Err(error.clone()));
    } else {
        feed.unwrap();
    }
    assert_eq!(receiver.finish(), Err(error.clone()));
    let report = receiver.report();
    assert_eq!(report.phase(), Phase::Rejected);
    assert_eq!(report.rejection(), Some(&error));
    assert_eq!(report.fault(), None);
    assert_boundary(&report, mode, received);
    assert_refused_or_uncommitted(&report);
    assert_eq!(receiver.feed(&[1]), Err(error));
    assert_eq!(receiver.recover(), Err(ModelError::UnsupportedRecovery));
    assert_eq!(receiver.report(), report);
}

fn assert_interrupted(mode: OperatingMode, input: &[u8], words: usize, at: usize, fault: Fault) {
    let mut receiver = Receiver::in_mode(Profile::Variax600, mode, Stage::MainCode).unwrap();
    feed_parts(&mut receiver, &input[..at]).unwrap();
    let before = receiver.report();
    let expected_phase = match at {
        0..=6 => Phase::Header,
        7..=12 => Phase::Count,
        completed if completed == input.len() => Phase::ModeledReply,
        _ => Phase::Payload,
    };
    assert_eq!(before.phase(), expected_phase);
    assert_boundary(&before, mode, buffered_at(at, input.len()));
    if expected_phase == Phase::ModeledReply {
        assert_completed(&before, words);
    } else {
        assert_refused_or_uncommitted(&before);
    }
    assert_eq!(before.fault(), None);
    assert_eq!(before.rejection(), None);

    receiver.interrupt(fault);
    let interrupted = receiver.report();
    assert_eq!(interrupted.phase(), Phase::Interrupted);
    assert_eq!(interrupted.fault(), Some(fault));
    assert_eq!(interrupted.rejection(), None);
    assert_boundary(&interrupted, mode, before.received_nibbles());
    assert_eq!(interrupted.integrity(), before.integrity());
    assert_eq!(
        interrupted.modeled_acknowledgment(),
        before.modeled_acknowledgment()
    );
    assert_eq!(
        interrupted.programming_intent_bytes(),
        before.programming_intent_bytes()
    );
    assert_eq!(
        interrupted.possible_persistent_change(),
        before.possible_persistent_change()
    );
    assert_eq!(receiver.finish(), Err(ModelError::Interrupted));
    assert_eq!(receiver.feed(&[1]), Err(ModelError::Interrupted));
    assert_eq!(receiver.recover(), Err(ModelError::UnsupportedRecovery));
    assert_eq!(receiver.report(), interrupted);
}

#[test]
fn main_receiver_fault_matrix() {
    let start = Instant::now();
    let mut known = baseline_v1();
    let baseline = known.len();
    let baseline_elapsed = start.elapsed();
    let start = Instant::now();
    let mut totals = [0; 10];
    let lengths = [
        3, 4, 7, 8, 15, 16, 17, 30, 34, 63, 66, 127, 128, 129, 191, 192, 193, 255, 256, 257, 511,
        512, 513, 1023, 1024, 1025, 8191, 8192, 8193, 32767, 32768,
    ];

    for (index, words) in lengths.into_iter().enumerate() {
        let mode = if index.is_multiple_of(2) {
            APPLICATION
        } else {
            BOOT
        };
        let frame = code_frame(words);
        let checksum = frame.len() - 7;
        let middle = CODE_START + words * 3;
        assert_eq!(frame.len(), CODE_START + words * 6 + 7);

        assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, &frame)));
        run(&format!("{mode:?}, {words} words, complete input"), || {
            let mut receiver =
                Receiver::in_mode(Profile::Variax600, mode, Stage::MainCode).unwrap();
            feed_parts(&mut receiver, &frame).unwrap();
            let report = receiver.finish().unwrap();
            assert_eq!(report.phase(), Phase::ModeledReply);
            assert_eq!(report.fault(), None);
            assert_eq!(report.rejection(), None);
            assert_boundary(&report, mode, frame.len() - CODE_START - 1);
            assert_completed(&report, words);
        });
        totals[0] += 1;

        // Count exit, first-word boundary, interior word boundary,
        // and every boundary from the last payload nibble through the checksum.
        for at in [
            CODE_START,
            CODE_START + 1,
            CODE_START + 5,
            CODE_START + 6,
            middle - 1,
            middle,
            middle + 1,
            checksum - 1,
            checksum,
            checksum + 1,
            checksum + 2,
            checksum + 3,
            checksum + 4,
            checksum + 5,
            checksum + 6,
        ] {
            let input = &frame[..at];
            assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, input)));
            run(
                &format!("{mode:?}, {words} words, finalizer after prefix at byte {at}"),
                || {
                    assert_rejected(
                        mode,
                        input,
                        false,
                        ModelError::Truncated,
                        buffered_at(at, frame.len()),
                    );
                },
            );
            totals[1] += 1;
        }

        for at in [
            CODE_START,
            CODE_START + 1,
            checksum - 2,
            checksum - 1,
            checksum,
            checksum + 1,
            checksum + 2,
            checksum + 3,
            checksum + 4,
            checksum + 5,
        ] {
            let mut corrupted = frame.clone();
            corrupted[at] ^= 1;
            assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, &corrupted)));
            run(
                &format!("{mode:?}, {words} words, checksum mismatch from byte {at}"),
                || {
                    assert_rejected(
                        mode,
                        &corrupted,
                        true,
                        ModelError::Checksum,
                        frame.len() - CODE_START - 1,
                    );
                },
            );
            totals[2] += 1;
        }

        for at in [
            CODE_START,
            CODE_START + 5,
            middle,
            checksum,
            checksum + 5,
            frame.len() - 1,
            frame.len(),
        ] {
            for fault in FAULTS {
                assert!(known.insert(ScenarioKey::new(mode, fault.into(), &frame[..at])));
                run(
                    &format!("{mode:?}, {words} words, {fault:?} after prefix at byte {at}"),
                    || {
                        assert_interrupted(mode, &frame, words, at, fault);
                    },
                );
                totals[if at == frame.len() { 4 } else { 3 }] += 1;
            }
        }
    }

    for mode in [APPLICATION, BOOT] {
        let frame = code_frame(7);
        for at in [0, 1, 5, 6, 7, 8, 10, 12, 13, 17, 25, frame.len() - 2] {
            let mut malformed = frame[..=at].to_vec();
            // Invalid header, wrong command, or a noncanonical data byte.
            malformed[at] = 0x10;
            let error = match at {
                0..=5 => ModelError::InvalidHeader,
                6 => ModelError::WrongStage,
                _ => ModelError::NonCanonicalNibble,
            };
            assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, &malformed)));
            run(
                &format!("{mode:?}, seven words, malformed byte at {at}"),
                || {
                    assert_rejected(mode, &malformed, true, error, at.saturating_sub(CODE_START));
                },
            );
            totals[5] += 1;
        }
        for stage in [
            Stage::BootRegion,
            Stage::UserPatches,
            Stage::FactoryTemplates,
            Stage::EraseFactory,
        ] {
            let mut wrong = frame[..7].to_vec();
            wrong[6] = stage.command();
            assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, &wrong)));
            run(
                &format!("{mode:?}, {stage:?} command presented to MainCode"),
                || {
                    assert_rejected(mode, &wrong, true, ModelError::WrongStage, 0);
                },
            );
            totals[6] += 1;
        }
    }
    // All seven early cuts share the same fixture. Varying unsent payload
    // bytes after these positions would not make a distinct input.
    for mode in [APPLICATION, BOOT] {
        let frame = code_frame(16);
        for at in [0, 1, 5, 6, 7, 8, 12] {
            for fault in FAULTS {
                assert!(known.insert(ScenarioKey::new(mode, fault.into(), &frame[..at])));
                run(
                    &format!("{mode:?}, {fault:?} during header/count at byte {at}"),
                    || {
                        assert_interrupted(mode, &frame, 16, at, fault);
                    },
                );
                totals[7] += 1;
            }
        }

        // The original zero-word frame already exercises the encoded count
        // of one in application mode. Exercise the other invalid counts here.
        for count in [0, 32_770, 32_771, 0xff_ffffu32] {
            let mut input = frame[..7].to_vec();
            input.extend((0..6).map(|digit| ((count >> (4 * digit)) & 15) as u8));
            assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, &input)));
            run(
                &format!("{mode:?}, rejected synthetic word count {count}"),
                || {
                    assert_rejected(mode, &input, true, ModelError::UnsupportedCount, 0);
                },
            );
            totals[8] += 1;
        }
        for words in [16, 128, 32768] {
            let frame = code_frame(words);
            let checksum = frame.len() - 7;
            for at in [CODE_START, checksum - 1, checksum + 5] {
                let mut early_end = frame[..at].to_vec();
                early_end.push(0xf7);
                assert!(known.insert(ScenarioKey::new(mode, Operation::CheckFrame, &early_end)));
                run(
                    &format!("{mode:?}, {words} words, early end at byte {at}"),
                    || {
                        assert_rejected(
                            mode,
                            &early_end,
                            true,
                            ModelError::Truncated,
                            at - CODE_START,
                        );
                    },
                );
                totals[9] += 1;
            }
        }
    }
    assert_eq!(totals, [31, 465, 310, 558, 93, 24, 8, 42, 8, 18]);
    assert_eq!(known.len(), baseline + totals.iter().sum::<usize>());
    assert!(known.len() >= baseline * 5);
    eprintln!(
        "main-code receiver v1: {baseline} baseline in {baseline_elapsed:?}, {totals:?} new by class, {} total in {:?}",
        known.len(),
        start.elapsed()
    );
}
