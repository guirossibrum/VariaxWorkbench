//! Distinct synthetic VWM case inventory and optional original-reader comparison.

use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::PathBuf,
    process::Command,
    time::Instant,
};
use variax_workbench::preset::{PresetFile, PresetText};

#[path = "../common/vwm_matrix.rs"]
mod matrix;
use crate::vwm_mutations as mutations;
#[path = "../common/vwm_truncations.rs"]
mod truncations;

use matrix::{Case, Expected, Operation};

type Key = (Operation, Vec<u8>);

fn digest(keys: impl IntoIterator<Item = Key>) -> String {
    let mut hash = Sha256::new();
    for (operation, bytes) in keys {
        hash.update([operation as u8]);
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    }
    format!("{:x}", hash.finalize())
}

fn baseline() -> BTreeSet<Key> {
    truncations::rejected_inputs()
        .into_iter()
        .chain(mutations::mutated_inputs())
        .chain([
            truncations::example(),
            include_bytes!("../fixtures/editor-preset.vwm").to_vec(),
            include_bytes!("../fixtures/synthetic-host-preset.vwm").to_vec(),
        ])
        .map(|bytes| (Operation::Parse, bytes))
        .collect()
}

fn check(case: &Case<'_>, index: usize) {
    let parsed = PresetFile::parse(case.bytes.clone());
    let label = format!(
        "case {index} {} {:?} sha256={:x}",
        case.class,
        case.operation,
        Sha256::digest(&case.bytes)
    );
    if matches!(
        (case.operation, case.expected),
        (Operation::Parse, Expected::Reject)
    ) {
        let error = parsed
            .err()
            .unwrap_or_else(|| panic!("{label}: accepted malformed input"));
        let expected = match case.class {
            "form-length-mismatch" => Some("FORM length"),
            "missing-odd-padding" => Some("missing odd-length chunk padding"),
            "malformed-name" => Some("invalid UTF-16 preset name"),
            _ => None,
        };
        if let Some(expected) = expected {
            assert!(error.contains(expected), "{label}: {error}");
        }
        return;
    }
    let mut preset = parsed.unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(preset.as_bytes(), case.bytes, "{label}: lost input bytes");
    match (case.operation, case.expected) {
        (
            Operation::Parse,
            Expected::Preset {
                name,
                models,
                parameters,
            },
        ) => {
            assert_eq!(preset.name(), name, "{label}");
            assert_eq!(preset.device_id(), 0x0007_0004, "{label}");
            assert_eq!(preset.device_version(), 0x0310_0000, "{label}");
            assert_eq!(preset.models().len(), models, "{label}");
            for (index, model) in preset.models().iter().enumerate() {
                assert_eq!(model.slot, 0x0201_0001 + index as u32, "{label}");
                assert_eq!(model.id, 0x0311_0004 + index as u32, "{label}");
                assert_eq!(model.ordinal, index as u8, "{label}");
                assert_eq!(model.enabled, index % 2 == 0, "{label}");
                assert_eq!(model.parameters.len(), parameters, "{label}");
                for (index, param) in model.parameters.iter().enumerate() {
                    assert_eq!(param.id, 0x200000 + index as u32, "{label}");
                    assert_eq!(param.value_type, 1, "{label}");
                    assert_eq!(param.bits, (2.5_f32 + index as f32).to_bits(), "{label}");
                }
            }
        }
        (Operation::Author | Operation::Notes, expected) => {
            let field = if case.operation == Operation::Author {
                PresetText::Author
            } else {
                PresetText::Notes
            };
            let text = preset.metadata(field);
            match expected {
                Expected::Text(value) => assert_eq!(text.as_deref(), Ok(value), "{label}"),
                Expected::Reject => {
                    assert!(text.is_err(), "{label}: read malformed text");
                    assert!(
                        preset.set_metadata(field, "Replacement").is_err(),
                        "{label}: edited malformed text"
                    );
                    assert_eq!(
                        preset.as_bytes(),
                        case.bytes,
                        "{label}: changed input on error"
                    );
                }
                Expected::Preset { .. } => unreachable!(),
            }
        }
        _ => unreachable!(),
    }
}

#[test]
fn vwm_file_matrix_reaches_fivefold_distinct_inputs() {
    let started = Instant::now();
    let baseline = baseline();
    let baseline_digest = digest(baseline.iter().cloned());
    assert_eq!(baseline.len(), 4432);
    assert_eq!(
        baseline_digest,
        "bb511bfff97cbc85a01ed7ed2f767ebca8b473c115fa9fd84dfeb1292017cd26"
    );
    // The existing seeded suite only promises no panic. Report the current
    // parser result separately from the structure-built expectations below.
    let baseline_valid = baseline
        .iter()
        .filter(|(_, b)| PresetFile::parse(b.clone()).is_ok())
        .count();
    let mut counted = baseline.clone();
    let mut classes = BTreeMap::new();
    let mut new_valid = 0;
    let mut new_rejected = 0;
    for (index, case) in matrix::cases().into_iter().enumerate() {
        check(&case, index);
        let key = (case.operation, case.bytes);
        if counted.insert(key) {
            *classes.entry(case.class).or_insert(0) += 1;
            if matches!(case.expected, Expected::Reject) {
                new_rejected += 1;
            } else {
                new_valid += 1;
            }
        }
    }
    let manifest = json!({
        "schema": 1,
        "environment": {"architecture": env::consts::ARCH, "os": env::consts::OS},
        "baseline": {
            "structural_generator": "vwm_truncations::rejected_inputs",
            "deterministic_seeded_generator": "vwm_mutations::mutated_inputs",
            "mutation_seed": mutations::SEED,
            "distinct": baseline.len(),
            "accepted_by_rust": baseline_valid,
            "rejected_by_rust": baseline.len() - baseline_valid,
            "sha256": baseline_digest,
        },
        "expanded": {
            "distinct": counted.len(),
            "new_distinct": counted.len() - baseline.len(),
            "new_valid": new_valid,
            "new_rejected": new_rejected,
            "new_by_class": classes,
            "new_sha256": digest(counted.difference(&baseline).cloned()),
            "total_sha256": digest(counted.iter().cloned()),
        },
        "elapsed_seconds": started.elapsed().as_secs_f64(),
    });
    println!("{manifest:#}");
    assert!(
        counted.len() >= 5 * baseline.len(),
        "expected at least fivefold distinct coverage: {manifest}"
    );
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
#[ignore = "requires the local, hash-pinned Workbench 1.75 JAR and JDK"]
fn vwm_file_matrix_matches_original_read_scope() {
    let started = Instant::now();
    let jdk = PathBuf::from(env::var_os("VARIAX_WORKBENCH_JDK").unwrap());
    let jar = PathBuf::from(env::var_os("VARIAX_WORKBENCH_JAR").unwrap());
    let jar_sha = format!("{:x}", Sha256::digest(fs::read(&jar).unwrap()));
    assert_eq!(
        jar_sha,
        "053b1a9c469472d4733711a102a3bddb9f4a105d1cdd70c3936a5885139f16ba"
    );
    let temporary = tempfile::tempdir().unwrap();
    let helper = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts/InspectPreset.java");
    let compile = Command::new(jdk.join("javac"))
        .arg("-cp")
        .arg(&jar)
        .arg("-d")
        .arg(temporary.path())
        .arg(helper)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let classpath = env::join_paths([temporary.path(), jar.as_path()]).unwrap();
    let mut exact = 0;
    let mut filename_fallback = 0;
    let mut original_eof = 0;
    let mut hashes = BTreeSet::new();
    for (name, bytes, expect_original_eof) in matrix::original_cases() {
        let path = temporary.path().join(format!("{name}.vwm"));
        fs::write(&path, &bytes).unwrap();
        let preset = PresetFile::parse(bytes.clone()).unwrap();
        assert_eq!(preset.as_bytes(), bytes, "{name}: Rust preservation");
        let output = Command::new(jdk.join("java"))
            .args(["-Djava.awt.headless=true", "-Dfile.encoding=UTF-8", "-cp"])
            .arg(&classpath)
            .args(["InspectPreset", "--metadata"])
            .arg(&path)
            .output()
            .unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            bytes,
            "{name}: original reader modified the input"
        );
        if expect_original_eof {
            assert!(
                !output.status.success(),
                "{name}: original odd-extension behavior changed"
            );
            assert!(
                String::from_utf8_lossy(&output.stderr).contains("java.io.EOFException"),
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            original_eof += 1;
        } else {
            assert!(
                output.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let author = hex(&preset.metadata(PresetText::Author).unwrap());
            let notes = hex(&preset.metadata(PresetText::Notes).unwrap());
            // The original file overload supplies the filename stem when its
            // stored PINF name is empty. Rust's parser returns the stored name.
            let summary = if preset.name().is_empty() {
                filename_fallback += 1;
                preset
                    .summary()
                    .replacen("name\t\n", &format!("name\t{name}\n"), 1)
            } else {
                exact += 1;
                preset.summary()
            };
            let expected = format!("{summary}author\t{author}\nnotes\t{notes}\n");
            let original = String::from_utf8(output.stdout)
                .unwrap()
                .replace("\r\n", "\n");
            for (index, (rust, java)) in expected.lines().zip(original.lines()).enumerate() {
                assert_eq!(rust, java, "{name}: summary line {}", index + 1);
            }
            assert_eq!(expected, original, "{name}: original summary length");
        }
        hashes.insert((Operation::Parse, bytes));
    }
    println!(
        "{:#}",
        json!({
            "schema": 1,
            "jar_sha256": jar_sha,
            "exact": exact,
            "original_empty_name_filename_fallback": filename_fallback,
            "known_original_odd_extension_eof": original_eof,
            "case_sha256": digest(hashes.into_iter()),
            "elapsed_seconds": started.elapsed().as_secs_f64(),
        })
    );
    assert_eq!((exact, filename_fallback, original_eof), (9, 9, 6));
}
