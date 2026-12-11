use super::*;
use std::{collections::HashSet, ops::Range, time::Instant};

const NOTES: &str = "Keep notes & tags";
const AUTHOR: &str = "A. Éditeur";
const OPAQUE: &[u8] = b"JUNK\0\0\0\x03abc\xa5";
const AMP_SLOT: u32 = 0x0003_0000;
const DRIVE_PARM: u32 = 0x3f10_0003;
const BASS_PARM: u32 = 0x3f10_0000;

#[derive(Default)]
struct Suite {
    keys: HashSet<(Vec<u8>, Vec<String>, bool)>,
    accepted: usize,
    refused: usize,
}

impl Suite {
    fn edit(
        &mut self,
        source: &[u8],
        options: &[&str],
        refused_message: Option<&str>,
        occupied: bool,
    ) -> Option<Vec<u8>> {
        // The offline parser accepts these compatibility flags as no-ops.
        let normalized = options
            .iter()
            .filter(|&&arg| arg != "--keep-amp-settings")
            .map(|arg| (*arg).to_owned())
            .collect();
        assert!(
            self.keys.insert((source.to_vec(), normalized, occupied)),
            "duplicate input for {options:?}"
        );
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input.l6t");
        let output = dir.path().join("output.l6t");
        fs::write(&input, source).unwrap();
        if occupied {
            fs::write(&output, b"occupied").unwrap();
        }
        let args = ["edit", input.to_str().unwrap(), output.to_str().unwrap()];
        let result = cli(args.into_iter().chain(options.iter().copied()));
        assert_eq!(
            fs::read(&input).unwrap(),
            source,
            "input changed for {options:?}"
        );
        if let Some(message) = refused_message {
            assert!(!result.status.success(), "accepted {options:?}: {result:?}");
            assert!(result.stdout.is_empty(), "{options:?}: {result:?}");
            let stderr = String::from_utf8(result.stderr).unwrap();
            assert!(stderr.contains(message), "{options:?}: {stderr:?}");
            if occupied {
                assert_eq!(fs::read(output).unwrap(), b"occupied");
            } else {
                assert!(!output.exists(), "published output for {options:?}");
            }
            assert_eq!(
                fs::read_dir(dir.path()).unwrap().count(),
                1 + usize::from(occupied)
            );
            self.refused += 1;
            None
        } else {
            assert!(result.status.success(), "refused {options:?}: {result:?}");
            assert!(result.stderr.is_empty(), "{options:?}: {result:?}");
            self.accepted += 1;
            Some(fs::read(output).unwrap())
        }
    }
}

fn add_opaque(mut bytes: Vec<u8>, opaque: &[u8]) -> Vec<u8> {
    bytes.extend_from_slice(opaque);
    let size = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&size.to_be_bytes());
    bytes
}

// Replay the complete saved individual-tone CLI edit inventory at v1.
// Cancel with a missing input, bank/collection operations, in-memory model
// setters and interactive editor sessions are separate entry points.
fn baseline_v1(suite: &mut Suite) {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("stock.l6t");
    success(cli(["new-tone", original.to_str().unwrap()]));
    let stock = fs::read(original).unwrap();
    let source = add_opaque(stock.clone(), OPAQUE);
    let combined = suite
        .edit(
            &source,
            &[
                "--name",
                "Take <2>",
                "--metadata",
                "author",
                "A & B",
                "--set",
                "TEMPO",
                "137.5",
                "--choice",
                "AMP_MODEL",
                "0x20014",
                "--keep-amp-settings",
            ],
            None,
            false,
        )
        .unwrap();
    let tone = PodTone::parse(combined.clone()).unwrap();
    assert_eq!(tone.name(), "Take <2>");
    assert_eq!(
        tone.metadata(PodMetadata::Author).unwrap().as_deref(),
        Some("A & B")
    );
    assert_eq!(tone.amp_model_id(), Some(0x20014));
    assert!(combined.ends_with(OPAQUE));
    let reset = suite
        .edit(&combined, &["--reset-eq", "--confirm"], None, false)
        .unwrap();
    assert_eq!(PodTone::parse(reset).unwrap().name(), "Take <2>");

    for (args, message) in [
        (&["--reset-eq"][..], "requires --confirm"),
        (
            &["--name", "Draft", "--set", "TEMPO", "NaN"],
            "Stored tempo is outside 30–240 BPM",
        ),
        (&["--set", "MOD_PARAM5", "42"], "unavailable"),
        (&["--set", "DELAY_PARAM5", "42"], "unavailable"),
    ] {
        suite.edit(&stock, args, Some(message), false);
    }
    let fallback = suite
        .edit(&stock, &["--choice", "AMP_MODEL", "0x2002f"], None, false)
        .unwrap();
    assert_eq!(
        PodTone::parse(fallback).unwrap().amp_model_id(),
        Some(0x20000)
    );
    let volume = suite
        .edit(&stock, &["--set", "VOL_PEDAL_LEVEL", "42"], None, false)
        .unwrap();
    let volume = PodTone::parse(volume).unwrap();
    let level = volume.editor_control("VOL_PEDAL_LEVEL", 0).unwrap();
    assert_eq!(level.displayed(level.bits.unwrap()), Some(42.0));
    assert_eq!((suite.keys.len(), suite.accepted, suite.refused), (8, 4, 4));
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

// Walk only the small valid synthetic files used by the byte oracle. Build
// the expected output independently of the production writer and parser.
fn chunks(bytes: &[u8], region: Range<usize>) -> Vec<([u8; 4], Range<usize>)> {
    let mut next = region.start;
    let mut children = Vec::new();
    while next < region.end {
        let tag = bytes[next..next + 4].try_into().unwrap();
        let size = word(bytes, next + 4) as usize;
        let start = next + 8;
        let end = start + size;
        children.push((tag, start..end));
        next = end + (size & 1);
    }
    assert_eq!(next, region.end, "fixture chunk boundaries");
    children
}

fn find_one<T>(mut candidates: impl Iterator<Item = T>) -> T {
    let result = candidates
        .next()
        .expect("fixture contains the required field");
    assert!(candidates.next().is_none(), "ambiguous fixture field");
    result
}

fn payload(bytes: &[u8], region: Range<usize>, requested: &[u8; 4]) -> Range<usize> {
    find_one(
        chunks(bytes, region)
            .into_iter()
            .filter_map(|(tag, data)| (&tag == requested).then_some(data)),
    )
}

struct AmpFields {
    model: usize,
    drive: usize,
    bass: usize,
}

fn amp_fields(bytes: &[u8]) -> AmpFields {
    assert_eq!(&bytes[..4], b"FORM");
    assert_eq!(&bytes[8..12], b"L6PA");
    assert_eq!(word(bytes, 4) as usize + 8, bytes.len());
    let patch = find_one(
        chunks(bytes, 12..bytes.len())
            .into_iter()
            .filter_map(|(tag, data)| {
                (&tag == b"LIST" && &bytes[data.start..data.start + 4] == b"PATC")
                    .then_some(data.start + 4..data.end)
            }),
    );
    let (model, fields) = find_one(chunks(bytes, patch).into_iter().filter_map(|(tag, data)| {
        if &tag != b"LIST" || &bytes[data.start..data.start + 4] != b"MODL" {
            return None;
        }
        let fields = data.start + 4..data.end;
        let info = payload(bytes, fields.clone(), b"MINF");
        (word(bytes, info.start + 4) == AMP_SLOT).then_some((info.start, fields))
    }));
    let parm = |id| {
        find_one(
            chunks(bytes, fields.clone())
                .into_iter()
                .filter_map(|(tag, field)| {
                    if &tag == b"PARM" && field.len() == 12 && word(bytes, field.start) == id {
                        assert_eq!(word(bytes, field.start + 4), 1, "expected F32 parameter");
                        Some(field.start + 8)
                    } else {
                        None
                    }
                }),
        )
    };
    AmpFields {
        model,
        drive: parm(DRIVE_PARM),
        bass: parm(BASS_PARM),
    }
}

fn source(name: &str, model: u32, opaque: bool) -> Vec<u8> {
    let mut tone = PodTone::new_podxt_tone(name).unwrap();
    tone.set_metadata(PodMetadata::Author, AUTHOR).unwrap();
    tone.set_metadata(PodMetadata::Notes, NOTES).unwrap();
    // Keep this byte-exact edit matrix focused on edits after open-time reads.
    for key in variax_workbench::pod_preset::SOURCE_INITIALIZED_CONTROLS {
        tone.initialize_source_read(key).unwrap();
    }
    let bytes = tone.into_bytes();
    let mut bytes = if opaque {
        add_opaque(bytes, OPAQUE)
    } else {
        bytes
    };
    let fields = amp_fields(&bytes);
    write_word(&mut bytes, fields.model, model);
    write_word(&mut bytes, fields.drive, 0.3125f32.to_bits());
    write_word(&mut bytes, fields.bass, 0.6875f32.to_bits());
    bytes[fields.model + 9..fields.model + 11].copy_from_slice(&[0x54, 0x7a]);
    bytes
}

fn changes(source: &[u8], model: u32, drive: Option<f32>, bass: Option<f32>) -> Vec<u8> {
    let fields = amp_fields(source);
    let mut expected = source.to_vec();
    write_word(&mut expected, fields.model, model);
    if let Some(value) = drive {
        write_word(&mut expected, fields.drive, value.to_bits());
    }
    if let Some(value) = bass {
        write_word(&mut expected, fields.bass, value.to_bits());
    }
    expected
}

fn exact_tone(actual: Vec<u8>, expected: &[u8], name: &str, options: &[&str]) {
    assert_eq!(actual.len(), expected.len(), "{options:?}");
    if let Some(at) = actual.iter().zip(expected).position(|(a, b)| a != b) {
        panic!(
            "{options:?}: byte {at:#x} got {:02x}, expected {:02x}",
            actual[at], expected[at]
        );
    }
    let decoded = PodTone::parse(actual).unwrap();
    assert_eq!(decoded.name(), name, "{options:?}");
    assert_eq!(
        decoded.metadata(PodMetadata::Author).unwrap().as_deref(),
        Some(AUTHOR)
    );
    assert_eq!(
        decoded.metadata(PodMetadata::Notes).unwrap().as_deref(),
        Some(NOTES)
    );
}

#[test]
fn saved_tone_cli_edit_matrix() {
    let start = Instant::now();
    let mut suite = Suite::default();
    baseline_v1(&mut suite);
    let baseline_elapsed = start.elapsed();
    let baseline = suite.keys.len();
    let start = Instant::now();

    // A model edit and two knob edits must change only the three selected
    // words, including at both numeric boundaries.
    let first = source("Bänk Tone 01", 0x20000, true);
    for model in [0x20001, 0x20005, 0x20014, 0x2002e] {
        let id = format!("0x{model:x}");
        for (drive, bass) in [
            ("0", "100"),
            ("100", "0"),
            ("12.5", "87.5"),
            ("25", "75"),
            ("62.5", "37.5"),
        ] {
            let options = [
                "--choice",
                "AMP_MODEL",
                &id,
                "--set",
                "DRIVE",
                drive,
                "--set",
                "BASS",
                bass,
            ];
            let drive = drive.parse::<f32>().unwrap() / 100.0;
            let bass = bass.parse::<f32>().unwrap() / 100.0;
            let expected = changes(&first, model, Some(drive), Some(bass));
            let actual = suite.edit(&first, &options, None, false).unwrap();
            exact_tone(actual, &expected, "Bänk Tone 01", &options);
        }
    }

    let second = source("Second tone", 0x20001, false);
    for model in [0x20000, 0x20001, 0x20005, 0x20014, 0x2002e, 0x2002f] {
        let id = format!("0x{model:x}");
        let options = if model == 0x2002f {
            vec!["--packs", "1", "--choice", "AMP_MODEL", &id]
        } else {
            vec!["--choice", "AMP_MODEL", &id]
        };
        let expected = changes(&second, model, None, None);
        let actual = suite.edit(&second, &options, None, false).unwrap();
        exact_tone(actual, &expected, "Second tone", &options);
    }
    for (drive, drive_bits, bass, bass_bits) in [("50", 0.5, "75", 0.75), ("75", 0.75, "50", 0.5)] {
        let options = [
            "--set",
            "DRIVE",
            drive,
            "--set",
            "BASS",
            bass,
            "--choice",
            "AMP_MODEL",
            "0x20014",
        ];
        let actual = suite.edit(&second, &options, None, false).unwrap();
        let expected = changes(&second, 0x20014, Some(drive_bits), Some(bass_bits));
        exact_tone(actual, &expected, "Second tone", &options);
    }

    for key in ["DRIVE", "BASS"] {
        for (value, expected) in [("-0.125", 0.0_f32), ("100.125", 1.0_f32)] {
            let options = ["--choice", "AMP_MODEL", "0x20014", "--set", key, value];
            let mut tone = PodTone::parse(first.clone()).unwrap();
            tone.select_editor_model("AMP_MODEL", 0x20014, 0).unwrap();
            tone.set_table_parameter(key, expected.to_bits()).unwrap();
            let actual = suite.edit(&first, &options, None, false).unwrap();
            assert_eq!(actual, tone.as_bytes(), "{options:?}");
        }
        let options = ["--choice", "AMP_MODEL", "0x20014", "--set", key, "NaN"];
        suite.edit(&first, &options, None, false);
        let options = ["--choice", "AMP_MODEL", "0x20014", "--set", key, "inf"];
        suite.edit(&first, &options, Some("Invalid number"), false);
    }
    for id in ["0x200ff", "0x1020003"] {
        suite.edit(
            &second,
            &["--choice", "AMP_MODEL", id],
            Some("outside the catalog or requires an installed pack"),
            false,
        );
    }
    let fallback = suite
        .edit(&second, &["--choice", "AMP_MODEL", "0x2002f"], None, false)
        .unwrap();
    exact_tone(
        fallback,
        &changes(&second, 0x20000, None, None),
        "Second tone",
        &["uninstalled amp"],
    );
    for packs in ["2", "4", "8"] {
        let fallback = suite
            .edit(
                &second,
                &["--packs", packs, "--choice", "AMP_MODEL", "0x2002f"],
                None,
                false,
            )
            .unwrap();
        exact_tone(
            fallback,
            &changes(&second, 0x20000, None, None),
            "Second tone",
            &["uninstalled amp"],
        );
    }
    for (source, args, reason, occupied) in [
        (
            &first,
            &[
                "--choice",
                "AMP_MODEL",
                "0x20014",
                "--set",
                "MOD_PARAM5",
                "42",
            ][..],
            "unavailable",
            false,
        ),
        (
            &second,
            &["--set", "AMP_MODEL", "25"],
            "Use --choice",
            false,
        ),
        (&second, &["--choice", "DRIVE", "25"], "Use --set", false),
        (
            &second,
            &["--choice", "AMP_MODEL", "0x20014", "--set", "DRIVE", "50"],
            "output.l6t",
            true,
        ),
    ] {
        suite.edit(source, args, Some(reason), occupied);
    }
    assert_eq!(
        (suite.keys.len(), suite.accepted, suite.refused),
        (54, 42, 12)
    );
    assert!(suite.keys.len() >= baseline * 5);
    eprintln!(
        "PODxt saved tone CLI v1: {baseline} baseline in {baseline_elapsed:?}; 46 added in {:?} (42 accepted, 12 refused overall)",
        start.elapsed()
    );
}
