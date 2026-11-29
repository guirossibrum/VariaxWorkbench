use super::EngineFloat;
use crate::{
    host::{HostEngine, ModelLibrary, WorkbenchSettings},
    preset::PresetFile,
    variax_live_buffer,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::PathBuf,
};

#[derive(Deserialize)]
struct Tuple {
    function: String,
    input_bits: Vec<String>,
    result_bits: String,
}

fn corpus() -> PathBuf {
    PathBuf::from(std::env::var_os("VARIAX_PINNED_MATH_CORPUS").expect("provide the staged corpus"))
}

fn sha256(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn read_trace() -> Vec<Tuple> {
    let trace = fs::read(corpus().join("observed-math-inputs.json")).unwrap();
    assert_eq!(
        sha256(&trace),
        "13dcfbf977114421578f4430f411eb64167a513af6ed774105b3ddb5f0a882ec"
    );
    serde_json::from_slice(&trace).unwrap()
}

fn little_endian_word(hex: &str, width: usize) -> u64 {
    assert_eq!(hex.len(), width * 2);
    let mut bytes = [0; 8];
    for (i, byte) in bytes.iter_mut().take(width).enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    u64::from_le_bytes(bytes)
}

#[test]
#[ignore = "requires the private #424 corpus"]
fn recorded_tuples() {
    let records = read_trace();
    let mut counts = BTreeMap::new();
    let mut mismatches = BTreeMap::new();
    for record in records {
        let Tuple {
            function,
            input_bits,
            result_bits,
        } = record;
        let width = result_bits.len() / 2;
        assert!(matches!(width, 4 | 8));
        let operands: Vec<_> = input_bits
            .iter()
            .map(|text| little_endian_word(text, width))
            .collect();
        let actual = match (function.as_str(), operands.as_slice()) {
            ("cosf", &[x]) => u64::from(f32::from_bits(x as u32).engine_cos().to_bits()),
            ("sinf", &[x]) => u64::from(f32::from_bits(x as u32).engine_sin().to_bits()),
            ("powf", &[x, y]) => u64::from(
                f32::from_bits(x as u32)
                    .engine_powf(f32::from_bits(y as u32))
                    .to_bits(),
            ),
            ("expf", &[x]) => u64::from(f32::from_bits(x as u32).engine_exp().to_bits()),
            ("log10f", &[x]) => u64::from(f32::from_bits(x as u32).engine_log10().to_bits()),
            ("tanf", &[x]) => u64::from(f32::from_bits(x as u32).engine_tan().to_bits()),
            ("exp", &[x]) => f64::from_bits(x).engine_exp().to_bits(),
            ("log", &[x]) => f64::from_bits(x).engine_ln().to_bits(),
            ("pow", &[x, y]) => f64::from_bits(x).engine_powf(f64::from_bits(y)).to_bits(),
            ("tan", &[x]) => f64::from_bits(x).engine_tan().to_bits(),
            _ => panic!("unexpected tuple for {function}: {operands:x?}"),
        };
        let expected = little_endian_word(&result_bits, width);
        if actual != expected {
            let count = mismatches.entry(function.clone()).or_insert(0);
            if *count < 3 {
                eprintln!("{function}({operands:x?}): {actual:x} != {expected:x}");
            }
            *count += 1;
        }
        *counts.entry(function).or_insert(0) += 1;
    }
    assert_eq!(
        counts
            .iter()
            .map(|(name, count)| (name.as_str(), *count))
            .collect::<Vec<_>>(),
        [
            ("cosf", 96808),
            ("exp", 75),
            ("expf", 1728),
            ("log", 1681),
            ("log10f", 3131),
            ("pow", 407),
            ("powf", 3898),
            ("sinf", 96808),
            ("tan", 848),
            ("tanf", 844),
        ],
    );
    assert!(mismatches.is_empty(), "{mismatches:?}");
    println!(
        "Matched all {} recorded tuples",
        counts.values().sum::<usize>()
    );
}

#[test]
fn tangent_reference_exceptions_preserve_odd_symmetry() {
    for (input, expected) in [
        (0x3fe0_6cd6_4000_0000, 0x3fe2_09ab_a7fd_2dc2),
        (0x3fdc_7344_6000_0000, 0x3fde_7c3d_3647_f39c),
    ] {
        for sign in [0, 1 << 63] {
            assert_eq!(
                f64::from_bits(input | sign).engine_tan().to_bits(),
                expected | sign
            );
        }
    }
}

#[derive(Deserialize)]
struct GeneratorReport {
    records: Vec<GeneratorCase>,
}

#[derive(Deserialize)]
struct GeneratorCase {
    case: String,
    status: String,
    fixture_stem: String,
    input_sha256: String,
    output_sha256: String,
}

#[test]
#[ignore = "requires the private #424 corpus"]
fn recorded_generator_programs() {
    let directory = corpus();
    let report = fs::read(directory.join("generator-report.json")).unwrap();
    assert_eq!(
        sha256(&report),
        "8289f2af4fb61d8dbc700d02d8d8326668d1105850686a17883be07ca280e219"
    );
    let GeneratorReport { records } = serde_json::from_slice(&report).unwrap();
    assert_eq!(records.len(), 110);
    let models = ModelLibrary::built_in().unwrap();
    let mut engine = HostEngine::new(models);
    let mut failures = Vec::new();
    for record in records {
        assert_eq!(record.status, "pass", "{}", record.case);
        let file = format!("{}.input.bin", record.fixture_stem);
        let input = fs::read(directory.join("generator").join(file)).unwrap();
        assert_eq!(sha256(&input), record.input_sha256, "{}", record.case);
        let settings = WorkbenchSettings {
            native: input.try_into().unwrap(),
            block_mask: u32::MAX,
        };
        let program = engine.generate(&settings).unwrap().packed();
        let actual = sha256(&program);
        if actual != record.output_sha256 {
            failures.push((record.case, actual, record.output_sha256));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    println!("Matched all 110 recorded whole-generator programs");
}

#[derive(Deserialize)]
struct FactoryReport {
    slots: Vec<FactorySlot>,
}

#[derive(Deserialize)]
struct FactorySlot {
    slot: usize,
    preset_sha256: String,
    program_sha256: FactoryPrograms,
}

#[derive(Deserialize)]
struct FactoryPrograms {
    host_std: String,
    original: String,
}

#[test]
#[ignore = "requires the private #424 corpus"]
fn recorded_factory_programs() {
    let directory = corpus();
    let report = include_bytes!("../../docs/factory-program-parity.json");
    let FactoryReport { slots } = serde_json::from_slice(report).unwrap();
    assert!(slots.iter().map(|row| row.slot).eq(0..60));
    let models = ModelLibrary::built_in().unwrap();
    let mut failures = Vec::new();
    for row in slots {
        let input = fs::read(
            directory
                .join("factory")
                .join(format!("slot-{:02}.vwm", row.slot)),
        )
        .unwrap();
        assert_eq!(sha256(&input), row.preset_sha256, "slot {}", row.slot);
        assert_eq!(row.program_sha256.host_std, row.program_sha256.original);
        let preset = PresetFile::parse(input).unwrap();
        let program = variax_live_buffer::render(&preset, models, false).unwrap();
        let actual = sha256(&program);
        if actual != row.program_sha256.original {
            failures.push((row.slot, actual, row.program_sha256.original));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    println!("Matched all 60 recorded original Java/native factory programs");
}

#[test]
#[ignore = "exploratory comparison with Linux host tan, requires the private #424 corpus"]
fn compare_unrecorded_host_tangent() {
    assert_eq!(std::env::consts::OS, "linux");
    let recorded: HashSet<_> = read_trace()
        .into_iter()
        .filter(|tuple| tuple.function == "tan")
        .map(|tuple| little_endian_word(&tuple.input_bits[0], 8))
        .collect();
    let upper = f64::from_bits(*recorded.iter().max().unwrap());
    const INTERVALS: u32 = 1 << 18;
    let mut compared = 0;
    let mut different = 0;
    let mut max_ulp = 0;

    for index in 0..=INTERVALS {
        let x = upper * (f64::from(index) / f64::from(INTERVALS));
        if recorded.contains(&x.to_bits()) {
            continue;
        }
        let pinned = x.engine_tan().to_bits();
        let host = x.tan().to_bits();
        compared += 1;
        if pinned != host {
            different += 1;
            max_ulp = max_ulp.max(pinned.abs_diff(host));
            if different <= 3 {
                println!(
                    "arg {:016x}, pinned {pinned:016x}, host {host:016x}",
                    x.to_bits()
                );
            }
        }
    }
    println!(
        "{different}/{compared} unrecorded tan results differ from host std over \
         [0, {upper}] radians. Maximum difference {max_ulp} ULP."
    );
}
