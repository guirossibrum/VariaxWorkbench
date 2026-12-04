use super::*;
use std::{f64::consts::TAU, time::Instant};

const WINDOW_MS: usize = 80;
const BEND_TARGETS: [(usize, f64); 5] = [
    (0, 0.0),
    (200, 0.0),
    (600, 200.0),
    (850, 200.0),
    (1250, 0.0),
];

fn frames(ms: usize) -> usize {
    ms * RATE as usize / 1000
}

#[derive(Clone, Copy)]
struct Note {
    nominal_hz: f64,
    onset_ms: usize,
    mute_ms: usize,
    gain: f64,
    tau_ms: Option<f64>,
    bend: &'static [(usize, f64)],
}

fn render(note: Note, duration_ms: usize) -> Vec<f64> {
    let mut phase: f64 = 0.0;
    let onset = frames(note.onset_ms);
    let end = frames(note.mute_ms + 20);
    let mut segments = note.bend.windows(2).peekable();
    (0..frames(duration_ms))
        .map(|sample| {
            if !(onset..end).contains(&sample) {
                return 0.0;
            }
            let age = sample - onset;
            while segments.peek().is_some_and(|k| age >= frames(k[1].0)) {
                segments.next();
            }
            let cents = segments.peek().map_or(0.0, |k| {
                let (start, a) = k[0];
                let (end, b) = k[1];
                let progress = (age - frames(start)) as f64 / frames(end - start) as f64;
                a + (b - a) * progress
            });
            let hz = note.nominal_hz * 2.0f64.powf(cents / 1200.0);
            let decay = note.tau_ms.map_or(1.0, |tau| {
                (-(age as f64) / (RATE as f64 * tau / 1000.0)).exp()
            });
            let attack = (age as f64 / frames(4) as f64).min(1.0);
            let release = ((end - sample) as f64 / frames(20) as f64).min(1.0);
            let value = phase.sin() * note.gain * attack * release * decay;
            phase = (phase + TAU * hz / RATE as f64).rem_euclid(TAU);
            value
        })
        .collect()
}

// The fixture uses the same WAV entry point as #266. Stems are kept separate,
// with the same signal in both PCM channels. Only the decoded PCM is measured.
fn decode_stem(bytes: &[u8]) -> Vec<f64> {
    let wav = parse_wav(bytes).unwrap();
    assert_eq!(wav.sample_rate_hz, RATE);
    wav.data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[lo, hi, right_lo, right_hi]| {
            assert_eq!([lo, hi], [right_lo, right_hi]);
            f64::from(i16::from_le_bytes([lo, hi])) / 32768.0
        })
        .collect()
}

fn window(samples: &[f64], center_ms: usize) -> &[f64] {
    let half = WINDOW_MS / 2;
    &samples[frames(center_ms - half)..frames(center_ms + half)]
}

// Reuse the analyzer's Goertzel probe on a centered, Hann-weighted window.
// A fixed search band relative to the declared open pitch is the same for every
// measurement. The estimator does not receive the target bend curve.
fn measure_pitch(samples: &[f64], center_ms: usize, nominal: f64) -> f64 {
    let segment = window(samples, center_ms);
    let span = (segment.len() - 1) as f64;
    let weighted: Vec<_> = segment
        .iter()
        .enumerate()
        .map(|(i, sample)| sample * 0.5 * (1.0 - (TAU * i as f64 / span).cos()))
        .collect();
    let score = |cents| {
        let hz = nominal * 2.0f64.powf(f64::from(cents) / 1200.0);
        goertzel(&weighted, f64::from(RATE), hz)
    };
    let best = |bins: std::ops::RangeInclusive<i32>, step| {
        bins.step_by(step)
            .map(|cents| (cents, score(cents)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0
    };
    let coarse = best(-100..=300, 4);
    f64::from(best((coarse - 4).max(-100)..=(coarse + 4).min(300), 1))
}

fn near(label: &str, measured: f64, expected: f64, tolerance: f64) {
    assert!(
        (measured - expected).abs() <= tolerance,
        "{label}: got {measured:.4}, expected {expected:.4} ± {tolerance}"
    );
}

fn check_pitch(case: &str, note: Note, samples: &[f64], targets: &[(usize, f64)]) -> f64 {
    let mut largest: f64 = 0.0;
    for &(age_ms, expected) in targets {
        let center = note.onset_ms + age_ms;
        let measured = measure_pitch(samples, center, note.nominal_hz);
        near(
            &format!("{case}, pitch at {center} ms (cents)"),
            measured,
            expected,
            5.0,
        );
        largest = largest.max((measured - expected).abs());
    }
    largest
}

fn check_onset(case: &str, bytes: &[u8], expected_ms: usize) -> f64 {
    let observed = analyze_wav(bytes).unwrap();
    let onset_ms = observed
        .onset_s
        .unwrap_or_else(|| panic!("{case}: missed onset"))
        * 1000.0;
    near(
        &format!("{case}, onset (ms)"),
        onset_ms,
        expected_ms as f64,
        5.0,
    );
    onset_ms
}

fn check_release(case: &str, samples: &[f64], end_ms: usize) -> f64 {
    let end = samples
        .iter()
        .rposition(|&sample| sample != 0.0)
        .unwrap_or_else(|| panic!("{case}: silent stem"));
    let release_ms = (end + 1) as f64 * 1000.0 / f64::from(RATE);
    near(
        &format!("{case}, mute release end (ms)"),
        release_ms,
        end_ms as f64,
        5.0,
    );
    assert!(end < frames(end_ms), "{case}: nonzero PCM after release");
    release_ms
}

fn bent() -> Note {
    Note {
        nominal_hz: 220.0 / 2.0f64.powf(2.0 / 12.0),
        onset_ms: 160,
        mute_ms: 1690,
        gain: 0.25,
        tau_ms: None,
        bend: &BEND_TARGETS,
    }
}

#[test]
fn synthetic_bend_tracks_attack_hold_and_release() {
    let start = Instant::now();
    let note = bent();
    let bytes = wav(&render(note, 1800));
    let onset = check_onset("isolated bend", &bytes, 160);
    let stem = decode_stem(&bytes);
    // Values follow the fixed cents/second ramps. They are specified separately
    // from the input knots, including fractional and whole semitone targets.
    let maximum = check_pitch(
        "isolated bend",
        note,
        &stem,
        &[
            (100, 0.0),
            (300, 50.0),
            (400, 100.0),
            (500, 150.0),
            (720, 200.0),
            (950, 150.0),
            (1050, 100.0),
            (1150, 50.0),
            (1350, 0.0),
        ],
    );
    let release = check_release("isolated bend", &stem, 1710);
    // A phase reset at a bend join can introduce a sample discontinuity.
    // The largest sine increment is amplitude × phase step, plus PCM rounding.
    let step_limit = 0.25 * TAU * 220.0 / f64::from(RATE) + 2.0 / 32768.0;
    for at in [360, 760, 1010, 1410] {
        let i = frames(at);
        assert!(
            (stem[i] - stem[i - 1]).abs() <= step_limit,
            "phase jump at {at} ms"
        );
    }
    eprintln!(
        "isolated bend: onset {onset:.1} ms, release {release:.2} ms, nine pitch windows, max error {maximum:.1} cents in {:?}",
        start.elapsed()
    );
}

#[test]
fn synthetic_unison_preserves_independent_stem_timing() {
    let start = Instant::now();
    let first = bent();
    let second = Note {
        nominal_hz: 220.0,
        onset_ms: 650,
        mute_ms: 1460,
        gain: 0.2,
        bend: &[],
        tau_ms: None,
    };
    let moving = render(first, 1800);
    let held = render(second, 1800);
    let a = wav(&moving);
    let b = wav(&held);
    let onset_a = check_onset("moving stem", &a, 160);
    let onset_b = check_onset("held stem", &b, 650);
    near("stem onset separation (ms)", onset_b - onset_a, 490.0, 5.0);

    let moving_pcm = decode_stem(&a);
    let held_pcm = decode_stem(&b);
    check_release("moving stem", &moving_pcm, 1710);
    check_release("held stem", &held_pcm, 1480);
    let first_error = check_pitch(
        "moving stem",
        first,
        &moving_pcm,
        &[(740, 200.0), (1040, 105.0)],
    );
    let second_error = check_pitch("held stem", second, &held_pcm, &[(250, 0.0), (550, 0.0)]);
    let unison_a =
        first.nominal_hz * 2.0f64.powf(measure_pitch(&moving_pcm, 900, first.nominal_hz) / 1200.0);
    let unison_b =
        second.nominal_hz * 2.0f64.powf(measure_pitch(&held_pcm, 900, second.nominal_hz) / 1200.0);
    near(
        "unison separation at 900 ms (Hz)",
        unison_a - unison_b,
        0.0,
        0.65,
    );

    let mixed: Vec<_> = moving
        .iter()
        .zip(&held)
        .map(|(left, right)| left + right)
        .collect();
    assert!(
        mixed.iter().all(|sample| sample.abs() < 1.0),
        "synthetic mix clips"
    );
    check_onset("mixed overlapping note", &wav(&mixed), 160);
    eprintln!(
        "overlapping unison: onset separation {:.1} ms, four pitch windows, max error {:.1} cents in {:?}",
        onset_b - onset_a,
        first_error.max(second_error),
        start.elapsed()
    );
}

#[test]
fn synthetic_pluck_preserves_calibrated_bend_and_quiet_tail() {
    let start = Instant::now();
    let note = Note {
        nominal_hz: 110.0,
        onset_ms: 240,
        mute_ms: 3040,
        gain: 0.42,
        tau_ms: Some(450.0),
        bend: &BEND_TARGETS,
    };
    let bytes = wav(&render(note, 4600));
    check_onset("decaying pluck", &bytes, 240);
    let stem = decode_stem(&bytes);
    let pitch_error = check_pitch(
        "decaying pluck",
        note,
        &stem,
        &[(300, 50.0), (720, 200.0), (1050, 100.0), (1350, 0.0)],
    );
    let mut levels = Vec::new();
    let mut error: f64 = 0.0;
    for age_ms in [150, 430, 720, 960, 1400, 1900, 2400] {
        let rms = analyze(window(&stem, note.onset_ms + age_ms), RATE).rms_dbfs;
        // The target is the RMS of a sinusoid of the calibrated amplitude at
        // the window center. The tolerance allows finite-window and PCM effects.
        let expected = 20.0 * (0.42 / 2.0f64.sqrt()).log10()
            - 20.0 * std::f64::consts::LOG10_E * age_ms as f64 / 450.0;
        near(
            &format!("pluck RMS at age {age_ms} ms (dBFS)"),
            rms,
            expected,
            0.35,
        );
        error = error.max((rms - expected).abs());
        levels.push(rms);
    }
    let slope_db_per_ms = (levels[6] - levels[0]) / (2400.0 - 150.0);
    let tau_ms = -20.0 * std::f64::consts::LOG10_E / slope_db_per_ms;
    near("pluck e-fold decay (ms)", tau_ms, 450.0, 7.0);
    assert!(
        levels.windows(2).all(|pair| pair[1] < pair[0]),
        "decay levels did not fall: {levels:?}"
    );
    assert!(
        levels[6] < -50.0,
        "expected a measurable quiet tail: {levels:?}"
    );
    let release = check_release("decaying pluck", &stem, 3060);
    eprintln!(
        "decaying pluck: seven level windows, max error {error:.2} dB, e-fold {tau_ms:.1} ms, release {release:.2} ms, four pitch windows, max error {pitch_error:.1} cents in {:?}",
        start.elapsed()
    );
}
