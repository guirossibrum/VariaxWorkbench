# Rig Check audio and DAW steps 8.2–8.5 (design)

[#265](https://github.com/guirossibrum/VariaxWorkbench/issues/265) ·
**Not available in this version.** Opening an audio stream needs the owner's
separate approval (AGENTS.md, "Product scope"). Until then the catalogue
marks 8.2–8.5 "not available in this version", the runner never offers them,
`APPROVED_STEP_8_x` and `AUDIO_STREAMS_APPROVED` are `false`, and the code
path (`rig_check::audio::record_or_play`) returns before any stream is opened.
Step 8.1 (device and formats, no stream) is implemented (#264).

## Common rules

- Each step shows its card and waits for Run, like every other step.
- Streams use the existing recording core (`src/recording`, `CaptureSession`
  and `Take`, #98) through the PODxt Live's own audio device. No resampling;
  the PODxt clock is 78125/2 Hz (S24_3LE, 2 channels, `pod_audio`).
- Level warning first: "Turn your amplifier and headphones down" with a
  default of No.
- Clips go to the evidence folder only, never into the report. The report
  records numbers (levels, rates, xruns, latency) and file hashes.

## 8.2 Play a test tone

- **Does:** plays a 1 kHz sine at -24 dBFS for 2 s through the PODxt Live
  outputs, after 0.5 s of silence and a 50 ms fade in and out.
- **Asks:** "Did you hear a short beep?" Yes / No / Not sure.
- **Records:** device, format, actual rate reported by the stream, xruns,
  the answer.
- **Stops on:** stream open failure, any xrun count above zero is reported,
  not retried.

## 8.3 Record 10 seconds while you strum

- **Does:** records 10 s from the PODxt Live with a live level meter.
- **Records:** peak and RMS per channel (dBFS), samples at full scale
  (clipping), dropouts/xruns with their time, the frame count against the
  expected 10 s at 78125/2 Hz (actual rate), and the clip's SHA-256.
- **Hints:** no signal (check the PODxt input and the guitar volume), clipping
  (lower the PODxt channel volume).

## 8.4 Measure latency

- **Preferred:** loop the 8.2 tone back through the PODxt's monitoring path
  and find its onset in the recording (cross-correlation), reporting the
  round trip in ms and in frames.
- **Fallback:** "Tap along" — the person taps a key with a metronome click;
  reported as a rough estimate only, labelled as such.

## 8.5 Record each test model

- **Needs:** 4.3 (test models) and 8.3.
- **Does:** for each 4.3 test model: audition it in the working buffer (the
  4.3 procedure), ask the person to strum the open strings, record 5 s, then
  return to the starting preset (verified).
- **Records:** one clip per model in the evidence folder with its hash and
  levels. The comparison across operating systems is #266
  (`rig_check::compare`), which runs offline on these clips.

## Before the first run

1. Owner approval for audio streams, recorded in AGENTS.md.
2. `AUDIO_STREAMS_APPROVED` and each `APPROVED_STEP_8_x` set to `true` by the
   owner's decision.
3. A hardware test card like the other test cards, with the level warning.

## Offline synthetic measurement fixtures (#33)

Three test-only signals use 48 kHz stereo PCM WAV with identical channels
per stem. The fixture renders each stem with a continuous oscillator phase.
Piecewise cents targets and a calibrated exponential envelope define the
reference values independently of the decoded samples. The existing WAV
analyzer measures onset and RMS. A test-only adapter reuses its Goertzel
probe with 80 ms centered Hann windows and a fixed −100…+300 cent search
relative to the nominal pitch. The production analyzer still reports
a near-open-string summary using the first second after onset.

| Fixture | Analytical target and checked quantities |
| --- | --- |
| Isolated bend | Onset at 160 ms, a rise from 0 to 200 cents, a hold and controlled return to 0. Nine pitch windows include a 50-cent fractional bend and a 100-cent whole semitone. Sample continuity is checked at bend joins. The mute ends at 1,710 ms. |
| Overlapping unison | Stem onsets at 160 and 650 ms, with both at 220 Hz at 900 ms. The first stem resumes its downward ramp while the second holds. Separate stems check pitch, onset and mute timing. The mix checks earliest onset and sample headroom. |
| Decaying pluck | Onset at 240 ms, amplitude 0.42 full scale at the envelope origin and a 450 ms e-fold time. Seven RMS windows check the unnormalized level through the bend and quiet tail. The 4.6 s clip checks that the samples fall quiet and end after the mute. |

Tolerances are 5 cents per pitch window, 5 ms for onset, onset separation
and the last nonzero PCM sample, and 0.35 dB for pluck RMS. The e-fold
estimate must be within 7 ms. These tolerances are specific to the fixtures.
The test output reports error and elapsed time by case.

```sh
cargo test --offline --locked --all-features --lib rig_check::compare::tests::trajectory -- --nocapture
```

Pitch checks require labeled, isolated stems and the supplied nominal
frequencies. The mixed test does not separate strings at unison. The test
set leaves vibrato, alternate tuning and model/POD processing in combination,
physical bend-range limits, clipping and artifact detection, measured
latency, cross-string leakage, and body-specific harmonic decay and
resonance unverified. Those comparisons need aligned independent source
and processed audio with provenance, measured levels and timing. The
[#128 capture checkpoint](https://github.com/guirossibrum/VariaxWorkbench/issues/128)
is a separate route and format check.
