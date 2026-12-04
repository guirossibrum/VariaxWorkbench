use super::*;
use crate::recording::{ClockSelection, Panel, STREAM_CHUNK_BYTES_MAX, aiff, sha256_hex};
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::Path, time::Instant};

const GENERATION: u64 = 70;
const ROUTE: RecordRoute = RecordRoute::SendCleanGuitar;
const SEED: u32 = 0x33a1_5eed;
const CAP: u64 = 2 * 1024 * 1024;
const SCHEDULES: [[usize; 4]; 3] = [
    [11, 127, 1_301, 67],
    [33, 513, 257, 89],
    [97, 1_023, 19, 123],
];
const MAPS: [(u8, u8, u8); 4] = [(2, 0, 1), (2, 1, 0), (3, 2, 0), (8, 7, 3)];
const S16_RATES: [u32; 3] = [22_050, 44_100, 96_000];
const SOURCE_LABEL: &str = "generated source.wav";

// Each capsule runs the unchanged source test(s) for the pinned historical
// scenarios. Repeated generation numbers with the same relative-age input,
// stop/disconnect retries, and save/byte assertions are part of one script.
type BaselineGroup = (&'static [&'static str], fn());
const BASELINE_V1: &[BaselineGroup] = &[
    (
        &["32 repeated stereo frames, drain, stop, late callback"],
        software_file_session_bounds_buffers_meters_and_stops,
    ),
    (
        &["stale zero stereo frame"],
        stale_callback_and_unsupported_external_are_retained_as_errors,
    ),
    (
        &["two 3-channel frames, map 2/0, drain"],
        callback_applies_an_explicit_map_before_recording,
    ),
    (
        &["full queue with repeated 0x11 chunks, two rejected 0x22 chunks, drain, trailing frame"],
        overflow_gaps_preserve_chronology_across_drains_and_later_callbacks,
    ),
    (
        &["one stereo frame, explicit three-frame gap, one stereo frame"],
        explicit_adapter_dropout_stays_between_accepted_audio_events,
    ),
    (
        &["S24 11 committed frames, one short accepted frame, drain failure, recovery and save"],
        queued_chunk_failure_freezes_callbacks_and_stop_preserves_recorded_audio,
    ),
    (
        &["one queued stereo frame, stop, repeated stop/drain/disconnect and late callback"],
        successful_stop_drain_and_disconnect_retries_are_idempotent,
    ),
    (
        &["one queued stereo frame, disconnect and repeat finalizers"],
        disconnect_retry_keeps_disconnected_as_the_stable_terminal_cause,
    ),
    (
        &[
            "8-byte take, one committed frame, reject two frames",
            "64-KiB take, full queue of 0x5a bytes, reject another chunk",
        ],
        cap_failures_freeze_input_but_keep_recorded_and_queued_work_recoverable,
    ),
    (
        &["64-KiB-plus-frame take, full queue of 0x6b bytes, overflow gap exceeds remaining cap"],
        overflow_gap_that_exceeds_take_cap_is_terminal_without_losing_queued_audio,
    ),
    (
        &["stale frame, current frame, drain, stop and cancel"],
        invalid_shapes_external_routes_late_callbacks_and_lifecycle_are_explicit,
    ),
    (
        &[
            "queued frame, reject foreign-thread disconnect, drain and stop",
            "restart, stale frame, current frame, drain and stop",
        ],
        wrong_thread_disconnect_does_not_mutate_and_old_generations_are_rejected,
    ),
];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Case {
    File {
        rate: u32,
        frames: usize,
    },
    StereoMap {
        rate: u32,
        map: usize,
        schedule: usize,
    },
    Gap {
        overflow: bool,
        at: usize,
        schedule: usize,
    },
    Terminal {
        discontinuity: bool,
        at: usize,
        drain_before: bool,
    },
    Exact {
        frames: usize,
        schedule: usize,
    },
    PrefixSave {
        at: usize,
        short: usize,
    },
}

fn sample(frame: usize, channel: u8, frames: usize, bits: u32) -> i32 {
    // The tail is sparse and quiet but contains unequal channel markers, so a
    // silent fill, trimmed tail, duplicated frame or swapped channel is visible.
    if frame >= frames / 3 {
        return if (frame + usize::from(channel) * 43).is_multiple_of(251) || frame + 1 == frames {
            (1 + i32::from(channel)) * if frame.is_multiple_of(2) { 1 } else { -1 }
        } else {
            0
        };
    }
    let index = frame as u32;
    let channel = u32::from(channel);
    let mask = (1 << bits) - 1;
    let word = index.wrapping_mul(0x9e37_79b9).rotate_left(7 + channel)
        ^ SEED.wrapping_add(channel * 65_537);
    (word & mask) as i32 - (1 << (bits - 1))
}

fn pcm(frames: usize, channels: impl IntoIterator<Item = u8> + Clone, width: usize) -> Vec<u8> {
    (0..frames)
        .flat_map(|frame| {
            channels.clone().into_iter().flat_map(move |channel| {
                let bytes = sample(frame, channel, frames, (width * 8) as u32).to_le_bytes();
                bytes.into_iter().take(width)
            })
        })
        .collect()
}

fn wav_bytes(rate: u32, pcm: &[u8]) -> Vec<u8> {
    let len = u32::try_from(pcm.len()).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + len).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 4).to_le_bytes());
    wav.extend(b"\x04\0\x10\0data");
    wav.extend(len.to_le_bytes());
    wav.extend(pcm);
    wav
}

fn failure_context(case: Case, assertions: impl FnOnce() + std::panic::UnwindSafe) {
    if let Err(failure) = std::panic::catch_unwind(assertions) {
        eprintln!("synthetic stream {case:?} with seed 0x{SEED:08x}");
        std::panic::resume_unwind(failure);
    }
}

fn assert_bytes(actual: &[u8], expected: &[u8], field: &str) {
    assert_eq!(actual.len(), expected.len(), "{field} length");
    if let Some(offset) = actual.iter().zip(expected).position(|(a, b)| a != b) {
        panic!(
            "{field} at byte {offset}: got {:02x}, expected {:02x}",
            actual[offset], expected[offset]
        );
    }
}

fn wav_sidecar(path: &Path, rate: u32, expected: &[u8], gaps: &[Value], label: Option<&str>) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(
        bytes,
        wav_bytes(rate, expected),
        "WAV header or sample payload"
    );
    let metadata = read_sidecar(path);
    assert_eq!(metadata["sample_rate_hz"], rate);
    assert_eq!(metadata["mode_number"], 2);
    assert_eq!(
        metadata["input"],
        if label.is_some() { "file" } else { "synthetic" }
    );
    assert_eq!(metadata["file_label"], label.unwrap_or_default());
    assert_eq!(metadata["wav_sha256"], sha256_hex(&bytes));
    check_sidecar(&metadata, expected, 4, gaps);
}

fn read_sidecar(path: &Path) -> Value {
    let sidecar = crate::recording::sidecar_path(path).unwrap();
    serde_json::from_slice(&fs::read(sidecar).unwrap()).unwrap()
}

fn check_sidecar(metadata: &Value, expected: &[u8], frame_bytes: usize, gaps: &[Value]) {
    assert_eq!(metadata["kind"], "offline-test-recording");
    assert_eq!(metadata["channels"], 2);
    assert_eq!(metadata["frames"], expected.len() / frame_bytes);
    assert_eq!(metadata["pcm_bytes"], expected.len());
    assert_eq!(metadata["dropout_count"], gaps.len());
    assert_eq!(metadata["dropouts"], json!(gaps));
    assert_eq!(metadata["pcm_sha256"], sha256_hex(expected));
    for key in [
        "device_recording",
        "device_opened",
        "live_route_changed",
        "live_monitor_changed",
    ] {
        assert_eq!(metadata[key], false, "{key}");
    }
    assert_eq!(metadata["outbound_bytes"], 0);
}

fn save_exact(session: &CaptureSession, expected: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let wrong = dir.path().join("wrong.wav");
    assert!(matches!(
        session.take().save(&wrong),
        Err(TakeError::RationalClockNotWav {
            numerator: 78_125,
            denominator: 2
        })
    ));
    assert!(!wrong.exists());
    assert!(!crate::recording::sidecar_path(&wrong).unwrap().exists());
    let path = dir.path().join("exact.aiff");
    session.take().save_aiff(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    let frame_count = (expected.len() / 6) as u32;
    assert_eq!(&bytes[..4], b"FORM");
    assert_eq!(&bytes[4..8], &((expected.len() + 46) as u32).to_be_bytes());
    assert_eq!(&bytes[8..22], b"AIFFCOMM\0\0\0\x12\0\x02");
    assert_eq!(&bytes[22..26], &frame_count.to_be_bytes());
    assert_eq!(
        &bytes[26..38],
        &[0, 24, 0x40, 0x0e, 0x98, 0x96, 0x80, 0, 0, 0, 0, 0]
    );
    assert_eq!(&bytes[38..42], b"SSND");
    assert_eq!(&bytes[42..46], &((expected.len() + 8) as u32).to_be_bytes());
    assert_eq!(&bytes[46..54], &[0; 8]);
    let big_endian: Vec<_> = expected
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|sample| [sample[2], sample[1], sample[0]])
        .collect();
    assert_bytes(&bytes[54..], &big_endian, "AIFF stored samples");
    assert_bytes(
        &aiff::decode(&bytes).unwrap(),
        expected,
        "decoded AIFF samples",
    );
    let metadata = read_sidecar(&path);
    assert_eq!(metadata["input"], "synthetic");
    assert!(metadata.get("sample_rate_hz").is_none());
    assert_eq!(metadata["source_clock"]["numerator"], 78_125);
    assert_eq!(metadata["source_clock"]["denominator"], 2);
    assert_eq!(metadata["resampled"], false);
    assert_eq!(metadata["aiff_sha256"], sha256_hex(&bytes));
    check_sidecar(&metadata, expected, 6, &[]);
}

fn file_round_trip(rate: u32, frames: usize) {
    let dir = tempfile::tempdir().unwrap();
    let pcm = pcm(frames, 0..2, 2);
    let source = dir.path().join(SOURCE_LABEL);
    let source_bytes = wav_bytes(rate, &pcm);
    fs::write(&source, &source_bytes).unwrap();
    let mut panel = Panel::new();
    panel.select_route(ROUTE).unwrap();
    panel.select_clock(ClockSelection::Integer(rate)).unwrap();
    panel.load_wav_file(&source).unwrap();
    panel.start().unwrap();
    let feeds = frames.div_ceil(crate::recording::FEED_FRAMES as usize);
    for feed in 0..feeds {
        panel
            .feed()
            .unwrap_or_else(|error| panic!("WAV feed {feed}/{feeds}: {error}"));
    }
    assert_eq!(panel.feed(), Err(TakeError::NothingLeft));
    panel.stop().unwrap();
    let path = dir.path().join("take.wav");
    panel.save(&path).unwrap();
    assert!(!panel.has_unsaved_take());
    assert_bytes(
        &fs::read(source).unwrap(),
        &source_bytes,
        "unchanged WAV source",
    );
    wav_sidecar(&path, rate, &pcm, &[], Some(SOURCE_LABEL));
}

fn submit(
    session: &mut CaptureSession,
    input: &[u8],
    frame_bytes: usize,
    schedule: usize,
    drain: bool,
) {
    let mut frame = 0;
    let frames = input.len() / frame_bytes;
    let max_frames = STREAM_CHUNK_BYTES_MAX / frame_bytes;
    let minimum = if session.plan().format == SampleFormat::S24ThreeByteLe {
        11
    } else {
        1
    };
    for (operation, count) in SCHEDULES[schedule].into_iter().cycle().enumerate() {
        let end = (frame + count.min(max_frames)).min(frames);
        let end = if (1..minimum).contains(&(frames - end)) {
            if frames - frame <= max_frames {
                frames
            } else {
                frames - minimum
            }
        } else {
            end
        };
        let bytes = &input[frame * frame_bytes..end * frame_bytes];
        session
            .callback_chunk(GENERATION, bytes)
            .unwrap_or_else(|error| {
                panic!(
                    "callback {operation}, input frames {frame}..{end}, {} queued bytes: {error}",
                    session.queued_bytes()
                )
            });
        if drain && operation % (schedule + 2) == schedule + 1 {
            session.drain().unwrap_or_else(|error| {
                panic!("drain after callback {operation}, source frame {end}: {error}")
            });
        }
        frame = end;
        if frame == frames {
            return;
        }
    }
}

fn integer_session(rate: u32, channels: u8, left: u8, right: u8) -> CaptureSession {
    let plan =
        ValidatedPlan::software_synthetic(rate, channels, ChannelMap { left, right }, ROUTE, CAP)
            .unwrap();
    CaptureSession::start(plan, GENERATION).unwrap()
}

fn exact_session() -> CaptureSession {
    let plan = ValidatedPlan::software_synthetic_podxt_clock(ROUTE, CAP).unwrap();
    CaptureSession::start(plan, GENERATION).unwrap()
}

fn mapped_wav(rate: u32, map: usize, schedule: usize) {
    let (channels, left, right) = MAPS[map];
    let frames = 96_179;
    let input = pcm(frames, 0..channels, 2);
    let expected = pcm(frames, [left, right], 2);
    let mut session = integer_session(rate, channels, left, right);
    submit(
        &mut session,
        &input,
        usize::from(channels) * 2,
        schedule,
        true,
    );
    session.stop().unwrap();
    assert_bytes(session.take().pcm(), &expected, "committed PCM");
    assert_eq!(session.pending_events(), 0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mapped.wav");
    session.take().save(&path).unwrap();
    wav_sidecar(&path, rate, &expected, &[], None);
}

fn gap_wav(overflow: bool, at: usize, schedule: usize) {
    let mut session = integer_session(48_000, 2, 0, 1);
    let source = pcm(103_579, 0..2, 2);
    let queue_frames = QUEUE_CAPACITY_BYTES / 4;
    let start = if overflow { at - queue_frames } else { at };
    submit(&mut session, &source[..start * 4], 4, schedule, true);
    session.drain().unwrap();
    let gap_frames = if overflow {
        submit(&mut session, &source[start * 4..at * 4], 4, schedule, false);
        assert_eq!(session.queued_bytes(), QUEUE_CAPACITY_BYTES);
        let drops = [37 + schedule, 2_035 - schedule];
        let mut frame = at;
        for drop in drops {
            let end = frame + drop;
            assert_eq!(
                session.callback_chunk(GENERATION, &source[frame * 4..end * 4]),
                Err(CaptureError::QueueFull),
                "overflow at source frame {frame}"
            );
            frame = end;
        }
        drops.into_iter().sum::<usize>()
    } else {
        let gap = [7, 2_049, 4_103][schedule];
        session.callback_dropout(GENERATION, gap as u64).unwrap();
        gap
    };
    session.drain().unwrap();
    let resumed = at + if overflow { gap_frames } else { 0 };
    submit(&mut session, &source[resumed * 4..], 4, schedule, true);
    session.stop().unwrap();
    let mut expected = source[..at * 4].to_vec();
    expected.resize(expected.len() + gap_frames * 4, 0);
    expected.extend_from_slice(&source[resumed * 4..]);
    let gaps: Vec<_> = (0..gap_frames)
        .step_by(2_048)
        .map(|offset| {
            json!({
                "at_frame": at + offset,
                "missing_frames": (gap_frames - offset).min(2_048)
            })
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gap.wav");
    session.take().save(&path).unwrap();
    wav_sidecar(&path, 48_000, &expected, &gaps, None);
}

fn terminal_wav(discontinuity: bool, at: usize, drain_before: bool) {
    let mut session = integer_session(44_100, 2, 0, 1);
    let source = pcm(105_389, 0..2, 2);
    let schedule = usize::from(drain_before);
    submit(&mut session, &source[..(at - 153) * 4], 4, schedule, true);
    session.drain().unwrap();
    session
        .callback_chunk(GENERATION, &source[(at - 153) * 4..at * 4])
        .unwrap();
    if drain_before {
        session.drain().unwrap();
    }
    let error = if discontinuity {
        let error = CaptureError::AdapterDiscontinuity(-32);
        assert_eq!(
            session.adapter_discontinuity(GENERATION, -32),
            Err(error.clone())
        );
        error
    } else {
        assert_eq!(session.disconnect(), Err(CaptureError::Disconnected));
        CaptureError::Disconnected
    };
    assert_eq!(
        session.callback_chunk(GENERATION, &source[at * 4..(at + 19) * 4]),
        Err(error.clone())
    );
    assert_eq!(session.stop(), Err(error.clone()));
    assert_eq!(session.retained_error(), Some(error));
    assert!(session.take_pending_events().unwrap().is_empty());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("partial.wav");
    session.take().save(&path).unwrap();
    // A terminal report gives no lost-frame count. Only accepted audio is saved.
    wav_sidecar(&path, 44_100, &source[..at * 4], &[], None);
}

fn exact_aiff(frames: usize, schedule: usize) {
    let mut session = exact_session();
    let source = pcm(frames, 0..2, 3);
    submit(
        &mut session,
        &source[..(frames - 17) * 6],
        6,
        schedule,
        true,
    );
    session
        .callback_chunk(GENERATION, &source[(frames - 17) * 6..])
        .unwrap();
    session.stop().unwrap();
    assert_bytes(session.take().pcm(), &source, "committed PCM");
    save_exact(&session, &source);
}

fn drain_prefix_aiff(at: usize, short: usize) {
    let mut session = exact_session();
    let source = pcm(139_589, 0..2, 3);
    submit(&mut session, &source[..(at - 101) * 6], 6, 2, true);
    session.drain().unwrap();
    let committed = &source[..at * 6];
    let short_pcm = &source[at * 6..(at + short) * 6];
    let following = &source[(at + short) * 6..(at + short + 47) * 6];
    session
        .callback_chunk(GENERATION, &source[(at - 101) * 6..at * 6])
        .unwrap();
    session.callback_chunk(GENERATION, short_pcm).unwrap();
    session.callback_dropout(GENERATION, 13).unwrap();
    session.callback_chunk(GENERATION, following).unwrap();
    let error = session
        .stop()
        .expect_err("a short exact-clock chunk must fail on drain");
    assert!(
        matches!(error, CaptureError::Take(TakeError::ChunkRejected(_))),
        "{error}"
    );
    assert_eq!(session.retained_error(), Some(error.clone()));
    assert_eq!(session.callback_chunk(GENERATION, following), Err(error));
    assert_bytes(session.take().pcm(), committed, "recovered PCM prefix");
    save_exact(&session, committed);
    assert_eq!(
        session.take_pending_events().unwrap(),
        [
            PendingCaptureEvent::Audio(short_pcm.to_vec()),
            PendingCaptureEvent::Dropout { frames: 13 },
            PendingCaptureEvent::Audio(following.to_vec()),
        ]
    );
    assert!(session.take_pending_events().unwrap().is_empty());
}

#[test]
fn synthetic_stream_baseline_and_matrix() {
    let baseline_start = Instant::now();
    let mut baseline = HashSet::new();
    for (scenarios, replay) in BASELINE_V1 {
        for scenario in *scenarios {
            assert!(
                baseline.insert(scenario),
                "duplicate v1 scenario {scenario}"
            );
        }
        replay();
    }
    assert_eq!(baseline.len(), 14);
    let baseline_elapsed = baseline_start.elapsed();

    let start = Instant::now();
    let mut unique = HashSet::new();
    let mut counts = [0; 8];
    let mut verify = |case| {
        assert!(unique.insert(case), "duplicate input {case:?}");
        let class = match case {
            Case::File { .. } => 0,
            Case::StereoMap { .. } => 1,
            Case::Gap {
                overflow: false, ..
            } => 2,
            Case::Gap { overflow: true, .. } => 3,
            Case::Terminal {
                discontinuity: true,
                ..
            } => 4,
            Case::Terminal {
                discontinuity: false,
                ..
            } => 5,
            Case::Exact { .. } => 6,
            Case::PrefixSave { .. } => 7,
        };
        failure_context(case, || match case {
            Case::File { rate, frames } => file_round_trip(rate, frames),
            Case::StereoMap {
                rate,
                map,
                schedule,
            } => mapped_wav(rate, map, schedule),
            Case::Gap {
                overflow,
                at,
                schedule,
            } => gap_wav(overflow, at, schedule),
            Case::Terminal {
                discontinuity,
                at,
                drain_before,
            } => terminal_wav(discontinuity, at, drain_before),
            Case::Exact { frames, schedule } => exact_aiff(frames, schedule),
            Case::PrefixSave { at, short } => drain_prefix_aiff(at, short),
        });
        counts[class] += 1;
    };
    for rate in crate::recording::INTEGER_WAV_RATES {
        for frames in [32_769, 65_547, 127_999, 212_333] {
            verify(Case::File { rate, frames });
        }
    }
    for schedule in 0..SCHEDULES.len() {
        for rate in S16_RATES {
            for map in 0..MAPS.len() {
                verify(Case::StereoMap {
                    rate,
                    map,
                    schedule,
                });
            }
        }
        for at in [17_053, 50_003, 100_003] {
            for overflow in [false, true] {
                verify(Case::Gap {
                    overflow,
                    at,
                    schedule,
                });
            }
        }
        for frames in [32_785, 56_773, 95_559, 140_017] {
            verify(Case::Exact { frames, schedule });
        }
    }
    for at in [8_203, 35_417, 98_121] {
        for discontinuity in [false, true] {
            for drain_before in [false, true] {
                verify(Case::Terminal {
                    discontinuity,
                    at,
                    drain_before,
                });
            }
        }
        for short in [1, 3, 7, 10] {
            verify(Case::PrefixSave { at, short });
        }
    }
    assert_eq!(counts, [20, 36, 9, 9, 6, 6, 12, 12]);
    assert!(unique.len() - counts[0] + baseline.len() >= baseline.len() * 5);
    eprintln!(
        "synthetic streams v1: {} baseline in {baseline_elapsed:?}; {} added {counts:?} in {:?}",
        baseline.len(),
        unique.len(),
        start.elapsed()
    );
}
