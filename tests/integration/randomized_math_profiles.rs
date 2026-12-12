//! Step 2b of #424. Run twice on the Linux GNU reference host, with one
//! temporary file shared by the host-std and pinned-math test executables.
#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Read, Write},
};
use variax_workbench::{
    dsp::{DATA_WORDS, PACKED_BYTES},
    edit::{self, BODY, Domain, PICKUP1, PICKUP2, SYSTEM, TUNING, WIRING},
    host::ModelLibrary,
    math::PROFILE,
    preset::PresetFile,
    variax_live_buffer,
};

const CASES: usize = 100_000;
const SEED: u64 = 0x4242_b75c_6000_0001;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let value = self.0;
        let value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    fn index(&mut self, len: usize) -> usize {
        (self.next() % len as u64) as usize
    }

    fn flag(&mut self) -> bool {
        self.index(2) != 0
    }

    fn float(&mut self, min: f32, max: f32) -> f32 {
        let fraction = (self.next() >> 40) as f32 / 16_777_215.0;
        (min + (max - min) * fraction).clamp(min, max)
    }

    fn parameter(&mut self, preset: &mut PresetFile, slot: u32, id: u32) {
        let (kind, bits) = match edit::domain(slot, id).unwrap() {
            Domain::Float { min, max, .. } => (1, self.float(min, max).to_bits()),
            Domain::Integer { min, max } => (
                0,
                (min + self.index((max - min + 1) as usize) as i32) as u32,
            ),
            Domain::Choices(values) => (1, values[self.index(values.len())].to_bits()),
        };
        preset.set_parameter(slot, id, kind, bits).unwrap();
    }
}

fn randomized_preset(
    template: &PresetFile,
    models: &ModelLibrary,
    pickups: &[u32],
    body: u32,
    random: &mut SplitMix64,
) -> PresetFile {
    let mut preset = template.clone();
    preset.select_model(BODY, body).unwrap();
    random.parameter(&mut preset, SYSTEM, 0x200000);

    if !edit::is_acoustic(body) {
        let [bridge, _, neck] = models.bodies[&body]
            .pickup_defaults
            .each_ref()
            .map(|p| p.position);
        for slot in [PICKUP1, PICKUP2] {
            preset
                .select_model(slot, pickups[random.index(pickups.len())])
                .unwrap();
            if random.flag() {
                // Sample within the interpolation span as well as the full
                // control range, which includes positions clamped to anchors.
                let position = random.float(bridge, neck).clamp(0.1, 9.5);
                preset
                    .set_parameter(slot, 0x200000, 1, position.to_bits())
                    .unwrap();
            } else {
                random.parameter(&mut preset, slot, 0x200000);
            }
            for id in [0x200001, 0x200003] {
                random.parameter(&mut preset, slot, id);
            }
        }
        preset.set_enabled(PICKUP1, true).unwrap();
        preset.set_enabled(PICKUP2, true).unwrap();
        match random.index(3) {
            0 => preset.set_enabled(PICKUP1, false).unwrap(),
            1 => preset.set_enabled(PICKUP2, false).unwrap(),
            _ => {}
        }
        for id in [0x200002, 0x200004] {
            random.parameter(&mut preset, PICKUP2, id);
        }
        for id in [0x200000, 0x200001, 0x200002, 0x200003, 0x200005] {
            random.parameter(&mut preset, WIRING, id);
        }
        if preset.edit_availability(WIRING, Some(0x200004)).is_ok() {
            random.parameter(&mut preset, WIRING, 0x200004);
        }
    }
    if preset.edit_availability(TUNING, None).is_ok() {
        preset.set_enabled(TUNING, random.flag()).unwrap();
        for id in 0x200000..=0x200005 {
            random.parameter(&mut preset, TUNING, id);
        }
        if edit::is_twelve_string(body) {
            for id in 0x200006..=0x200012 {
                random.parameter(&mut preset, TUNING, id);
            }
        }
    }
    preset
}

#[derive(Deserialize)]
struct WordMap {
    ranges: Vec<WriterRange>,
}

#[derive(Deserialize)]
struct WriterRange {
    first_word: usize,
    last_word: usize,
    writers: Vec<String>,
}

fn differing_word_categories(words: &BTreeMap<usize, usize>) -> BTreeMap<String, usize> {
    let map: WordMap = serde_json::from_str(include_str!("../../docs/dsp-word-map.json")).unwrap();
    let mut categories = BTreeMap::new();
    for (&index, &count) in words {
        let category = match index {
            851..=889 => "name / model metadata".into(),
            DATA_WORDS => "final checksum".into(),
            _ => {
                let writers = &map
                    .ranges
                    .iter()
                    .find(|range| (range.first_word..=range.last_word).contains(&index))
                    .expect("native word map covers the whole program")
                    .writers;
                if writers.is_empty() {
                    "unclassified native word".into()
                } else {
                    writers.join(" / ")
                }
            }
        };
        *categories.entry(category).or_insert(0) += count;
    }
    categories
}

#[test]
#[ignore = "renders 100,000 programs per profile on the Linux GNU reference host"]
fn compare_randomized_packed_programs() {
    let path = env::var_os("VARIAX_RANDOM_MATH_REFERENCE").expect("provide a fresh reference path");
    let (mut host_output, mut host_input) = match PROFILE {
        "host-std-v1" => (
            Some(BufWriter::new(
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .unwrap(),
            )),
            None,
        ),
        "pinned-glibc-corpus-v1" => (None, Some(BufReader::new(File::open(path).unwrap()))),
        _ => panic!("run with host-std-v1 or pinned-glibc-corpus-v1"),
    };
    let models = ModelLibrary::built_in().unwrap();
    let bodies: Vec<_> = models.bodies.keys().copied().collect();
    let pickups: Vec<_> = models
        .pickups
        .keys()
        .copied()
        .filter(|&id| edit::model_allowed(PICKUP1, id))
        .collect();
    assert_eq!(bodies.len(), 28);
    assert_eq!(pickups.len(), 32);
    let template = PresetFile::default_legacy_model().unwrap();
    let mut random = SplitMix64(SEED);
    let mut reference = [0; PACKED_BYTES];
    let mut input_sha = Sha256::new();
    let mut counts = BTreeMap::new();
    let mut different_settings = BTreeMap::new();
    let mut words = BTreeMap::new();
    let mut differing_programs = 0;

    for case in 0..CASES {
        let body = bodies[random.index(bodies.len())];
        let preset = randomized_preset(&template, models, &pickups, body, &mut random);
        let tuning = preset.model(TUNING).unwrap().enabled;
        let settings = (body, tuning);
        *counts.entry(settings).or_insert(0) += 1;
        input_sha.update(preset.as_bytes());
        let program = variax_live_buffer::render(&preset, models, false)
            .unwrap_or_else(|error| panic!("case {case}, body {body:#010x}: {error}"));

        if let Some(output) = &mut host_output {
            output.write_all(&program).unwrap();
        }
        if let Some(input) = &mut host_input {
            input.read_exact(&mut reference).unwrap();
            if program != reference {
                differing_programs += 1;
                *different_settings.entry(settings).or_insert(0) += 1;
                if differing_programs <= 5 {
                    println!(
                        "Differing case {case} (zero-based), body {body:#010x}, tuning enabled {tuning}"
                    );
                }
                for (index, (pinned, host)) in program
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(reference.as_chunks::<3>().0)
                    .enumerate()
                {
                    if pinned != host {
                        *words.entry(index).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let input_sha = input_sha.finalize();
    println!("{PROFILE}: {CASES} programs, seed {SEED:#018x}, preset SHA-256 {input_sha:x}");
    let coverage = |filter: fn(u32) -> bool| {
        let total: usize = counts
            .iter()
            .filter(|((body, _), _)| filter(*body))
            .map(|(_, count)| count)
            .sum();
        let tuned: usize = counts
            .iter()
            .filter(|((body, tuning), _)| filter(*body) && *tuning)
            .map(|(_, count)| count)
            .sum();
        (total, tuned)
    };
    println!(
        "(total, tuning enabled): all {:?}, acoustic {:?}, twelve-string {:?}, sitar {:?}",
        coverage(|_| true),
        coverage(edit::is_acoustic),
        coverage(edit::is_twelve_string),
        coverage(|body| body == 0x03100018)
    );
    assert!(
        bodies
            .iter()
            .all(|&body| counts.contains_key(&(body, false))
                && (body == 0x03100018 || counts.contains_key(&(body, true))))
    );
    if let Some(mut output) = host_output {
        output.write_all(&input_sha).unwrap();
        output.flush().unwrap();
    }
    if let Some(mut input) = host_input {
        let mut host_input_sha = [0; 32];
        input.read_exact(&mut host_input_sha).unwrap();
        assert_eq!(
            &host_input_sha,
            input_sha.as_slice(),
            "host and pinned generated different inputs"
        );
        assert_eq!(
            input.read(&mut [0]).unwrap(),
            0,
            "unexpected trailing reference data"
        );
        println!("{differing_programs}/{CASES} differing programs");
        println!("Differing word indices (zero-based, counts): {words:?}");
        println!(
            "Differing word categories (counts): {:?}",
            differing_word_categories(&words)
        );
        println!("Differing (body, tuning enabled) cases: {different_settings:x?}");
        assert_eq!(
            differing_programs, 0,
            "#424 step 3 requires zero differing programs"
        );
    }
}
