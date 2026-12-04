//! Distinct file/operation coverage for synthetic Workbench bundles and collections.

use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
use variax_workbench::{
    bundle::BundleFile,
    document::EditorDocument,
    firmware::{VARIAX_300_600_PRODUCT_ID, VARIAX_500_700_PRODUCT_ID},
    preset::PresetFile,
};

use super::chunk;

const LAYOUTS: &[&[usize]] = &[
    &[],
    &[0],
    &[0, 0],
    &[1],
    &[0, 1],
    &[1, 0],
    &[0, 2, 0],
    &[2, 0, 1],
    &[5],
    &[3, 0, 4],
    &[0, 2, 0, 3],
    &[1, 2, 3, 4],
];

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
struct Identity {
    fixed: bool,
    operation: &'static str,
    options: Vec<u8>,
    bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Cases(BTreeSet<Identity>);

impl Cases {
    pub(super) fn add(
        &mut self,
        fixed: bool,
        operation: &'static str,
        options: impl Serialize,
        bytes: &[u8],
    ) {
        self.0.insert(Identity {
            fixed,
            operation,
            options: serde_json::to_vec(&options).unwrap(),
            bytes: bytes.to_vec(),
        });
    }
}

fn manifest(keys: impl Iterator<Item = Identity>) -> serde_json::Value {
    let mut counts = BTreeMap::new();
    let mut hash = Sha256::new();
    let mut total = 0;
    for key in keys {
        total += 1;
        *counts.entry(key.operation).or_insert(0) += 1;
        hash.update([u8::from(key.fixed)]);
        for field in [key.operation.as_bytes(), &key.options, &key.bytes] {
            hash.update((field.len() as u64).to_be_bytes());
            hash.update(field);
        }
    }
    json!({"distinct": total, "by_operation": counts, "sha256": format!("{:x}", hash.finalize())})
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Extension {
    None,
    Even,
    Odd,
}

impl Extension {
    fn chunk(self, tag: &[u8; 4]) -> Vec<u8> {
        match self {
            Self::None => Vec::new(),
            Self::Even => chunk(tag, &[0x63, 0x71]),
            Self::Odd => chunk(tag, &[0x63, 0x71, 0xb2]),
        }
    }
}

fn set_length(bytes: &mut [u8], start: usize, length: usize) {
    bytes[start + 4..start + 8].copy_from_slice(&(length as u32).to_be_bytes());
}

fn model(bank: usize, slot: usize, large: bool, extension: Extension) -> Vec<u8> {
    let mut bytes = if large {
        include_bytes!("../fixtures/synthetic-host-preset.vwm").to_vec()
    } else {
        include_bytes!("../fixtures/editor-preset.vwm").to_vec()
    };
    assert_eq!(&bytes[12..16], b"PINF");
    let target = if large {
        VARIAX_500_700_PRODUCT_ID
    } else {
        VARIAX_300_600_PRODUCT_ID
    };
    bytes[24..28].copy_from_slice(&target.to_be_bytes());
    let mut preset = PresetFile::parse(bytes).unwrap();
    preset.rename(&format!("Model {bank}:{slot}")).unwrap();
    let mut bytes = preset.as_bytes().to_vec();
    bytes.extend(extension.chunk(b"XPS1"));
    let length = bytes.len() - 8;
    set_length(&mut bytes, 0, length);
    bytes
}

#[derive(Clone)]
struct BankSpec {
    fixed: bool,
    name: String,
    presets: Vec<Vec<u8>>,
}

#[derive(Clone)]
struct Spec {
    fixed: bool,
    extension: Extension,
    banks: Vec<BankSpec>,
}

struct Serialized {
    bytes: Vec<u8>,
    bank_regions: Vec<Range<usize>>,
    bank_info_starts: Vec<usize>,
}

impl Spec {
    fn new(fixed: bool, extension: Extension, counts: &[usize]) -> Self {
        let banks = counts
            .iter()
            .copied()
            .enumerate()
            .map(|(bank, count)| BankSpec {
                fixed: fixed || (bank % 2 == 1 && !counts.iter().all(|&n| n == 0)),
                name: if bank % 2 == 0 {
                    format!("Bank {bank}")
                } else {
                    format!("Bank {bank} 🎸")
                },
                presets: (0..count)
                    .map(|slot| model(bank, slot, slot % 2 == 1, extension))
                    .collect(),
            })
            .collect();
        Self {
            fixed,
            extension,
            banks,
        }
    }

    fn serialize(&self) -> Serialized {
        let mut data = if self.fixed {
            b"L6BA".to_vec()
        } else {
            b"L6CO".to_vec()
        };
        data.extend(chunk(b"HEAD", &1u32.to_be_bytes()));
        data.extend(self.extension.chunk(b"XRT1"));
        let mut bank_regions = Vec::new();
        let mut bank_info_starts = Vec::new();
        for bank in &self.banks {
            let start = data.len() + 8;
            let mut body = if bank.fixed {
                b"BANK".to_vec()
            } else {
                b"FLDR".to_vec()
            };
            body.extend(self.extension.chunk(b"XBK1"));
            bank_info_starts.push(start + 8 + body.len());
            let mut bank_info = vec![0u8; 68];
            bank_info[..4].copy_from_slice(&0x1234_u32.to_be_bytes());
            for (unit, out) in bank
                .name
                .encode_utf16()
                .zip(bank_info[4..].as_chunks_mut::<2>().0)
            {
                *out = unit.to_be_bytes();
            }
            body.extend(chunk(b"BINF", &bank_info));
            for preset in &bank.presets {
                body.extend_from_slice(preset);
            }
            data.extend(chunk(b"LIST", &body));
            bank_regions.push(start..data.len() + 8);
        }
        Serialized {
            bytes: chunk(b"FORM", &data),
            bank_regions,
            bank_info_starts,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    bytes: Vec<u8>,
    bank: Option<usize>,
    preset: Option<(usize, usize)>,
    dirty: bool,
    undo: bool,
    redo: bool,
}

fn snapshot(doc: &EditorDocument) -> Snapshot {
    Snapshot {
        bytes: doc.as_bytes().to_vec(),
        bank: doc.selected_bank().map(|(index, _)| index),
        preset: doc.selection(),
        dirty: doc.is_dirty(),
        undo: doc.can_undo(),
        redo: doc.can_redo(),
    }
}

fn check_workflow(spec: &Spec, cases: &mut Cases, source: &Path, copy: &Path) {
    let bytes = spec.serialize().bytes;
    let fixed = spec.fixed;
    let label = format!(
        "fixed={fixed} {:?} {:?}",
        spec.extension,
        spec.banks
            .iter()
            .map(|b| b.presets.len())
            .collect::<Vec<_>>()
    );
    cases.add(fixed, "parse", (), &bytes);
    let parsed =
        BundleFile::parse(bytes.clone()).unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(parsed.as_bytes(), bytes, "{label}: parse byte preservation");
    assert_eq!(parsed.fixed, fixed, "{label}: root");
    assert_eq!(
        parsed.banks().len(),
        spec.banks.len(),
        "{label}: bank count"
    );
    for (index, (actual, expected)) in parsed.banks().iter().zip(&spec.banks).enumerate() {
        assert_eq!(actual.name, expected.name, "{label}: bank {index} name");
        assert_eq!(actual.fixed, expected.fixed, "{label}: bank {index} type");
        assert_eq!(
            actual.presets().len(),
            expected.presets.len(),
            "{label}: bank {index} slot count"
        );
        for (slot, original) in actual.presets().iter().zip(&expected.presets) {
            assert_eq!(
                slot.as_bytes(),
                original,
                "{label}: bank {index} preset bytes"
            );
        }
    }

    fs::write(source, &bytes).unwrap();
    cases.add(fixed, "open", (), &bytes);
    let first = spec
        .banks
        .iter()
        .position(|b| !b.presets.is_empty())
        .map(|bank| (bank, 0));
    let editable = first.is_some() || (!fixed && !spec.banks.is_empty());
    let opened = EditorDocument::open(source);
    if !editable {
        assert!(
            opened.is_err(),
            "{label}: accepted empty fixed file or root without banks"
        );
        assert_eq!(
            fs::read(source).unwrap(),
            bytes,
            "{label}: source modified on open rejection"
        );
        return;
    }
    let mut doc = opened.unwrap_or_else(|error| panic!("{label}: {error}"));
    assert_eq!(doc.selection(), first, "{label}: initial selection");
    assert_eq!(doc.as_bytes(), bytes, "{label}: open byte preservation");

    for (bank, expected) in spec.banks.iter().enumerate() {
        cases.add(fixed, "select-bank", bank, &bytes);
        doc.select_bank(bank).unwrap();
        assert_eq!(doc.selected_bank().unwrap().0, bank, "{label}");
        assert_eq!(
            doc.selection(),
            (!expected.presets.is_empty()).then_some((bank, 0)),
            "{label}"
        );
        for (slot, expected_bytes) in expected.presets.iter().enumerate() {
            cases.add(fixed, "select", (bank, slot), &bytes);
            doc.select(bank, slot).unwrap();
            assert_eq!(
                doc.selected_slot_model().unwrap().as_bytes(),
                expected_bytes,
                "{label}"
            );
            assert!(
                !doc.is_dirty() && !doc.can_undo() && !doc.can_redo(),
                "{label}"
            );
            assert_eq!(doc.as_bytes(), bytes, "{label}");

            let short_or_long = model(bank, slot + 60, slot % 2 == 0, spec.extension);
            let replacement = PresetFile::parse(short_or_long.clone()).unwrap();
            cases.add(
                fixed,
                "replace",
                (bank, slot, replacement.as_bytes()),
                &bytes,
            );
            let mut replaced = parsed.clone();
            replaced.replace(bank, slot, &replacement).unwrap();
            let mut expected_copy = spec.clone();
            expected_copy.banks[bank].presets[slot] = short_or_long;
            assert_eq!(
                replaced.as_bytes(),
                expected_copy.serialize().bytes,
                "{label}: replacement changed unrelated bytes at {bank}:{slot}"
            );
        }
        let before = snapshot(&doc);
        cases.add(fixed, "select", (bank, expected.presets.len()), &bytes);
        assert!(
            doc.select(bank, expected.presets.len()).is_err(),
            "{label}: accepted nonexistent slot"
        );
        assert_eq!(
            snapshot(&doc),
            before,
            "{label}: selection error committed a change"
        );
    }
    let before = snapshot(&doc);
    cases.add(fixed, "select-bank", spec.banks.len(), &bytes);
    assert!(
        doc.select_bank(spec.banks.len()).is_err(),
        "{label}: accepted nonexistent bank"
    );
    assert_eq!(
        snapshot(&doc),
        before,
        "{label}: invalid bank committed a change"
    );

    // Start each text operation from the same bytes and selected bank.
    for (bank, expected) in spec.banks.iter().enumerate() {
        let limited = fixed || expected.fixed;
        for (name, valid) in [
            ("123456789012345678", true),
            ("1234567890123456789", !limited),
            ("123456789012345678901234567890🎸", !limited),
            ("1234567890123456789012345678901🎸", false),
            ("Ångström", !limited),
            ("bad\0name", false),
        ] {
            let mut renamed = EditorDocument::open(source).unwrap();
            renamed.select_bank(bank).unwrap();
            cases.add(fixed, "rename-bank", (bank, name), &bytes);
            let before = snapshot(&renamed);
            let result = renamed.rename_selected_bank(name);
            assert_eq!(
                result.is_ok(),
                valid,
                "{label}: bank {bank} rename {name:?}: {result:?}"
            );
            if valid {
                let mut target = spec.clone();
                target.banks[bank].name = name.into();
                assert_eq!(
                    renamed.as_bytes(),
                    target.serialize().bytes,
                    "{label}: rename unrelated bytes"
                );
                assert!(
                    renamed.is_dirty() && renamed.can_undo(),
                    "{label}: missing undo step"
                );
                renamed.undo();
                assert_eq!(renamed.as_bytes(), bytes, "{label}: rename undo bytes");
            } else {
                assert_eq!(
                    snapshot(&renamed),
                    before,
                    "{label}: failed rename committed a change"
                );
            }
        }
    }

    if let Some((bank, slot)) = first {
        let mut replaced = EditorDocument::open(source).unwrap();
        let mut wrong_target = model(bank, slot, false, spec.extension);
        wrong_target[24..28].copy_from_slice(&0x0003_000a_u32.to_be_bytes());
        let invalid = PresetFile::parse(wrong_target).unwrap();
        let before = snapshot(&replaced);
        cases.add(
            fixed,
            "editor-replace",
            (bank, slot, invalid.as_bytes()),
            &bytes,
        );
        assert!(
            replaced.replace_slot_model(invalid).is_err(),
            "{label}: wrong target accepted"
        );
        assert_eq!(
            snapshot(&replaced),
            before,
            "{label}: wrong-target replacement committed"
        );

        let replacement = model(bank, slot + 60, true, spec.extension);
        cases.add(
            fixed,
            "editor-replace",
            (bank, slot, replacement.as_slice()),
            &bytes,
        );
        replaced
            .replace_slot_model(PresetFile::parse(replacement.clone()).unwrap())
            .unwrap();
        let mut expected = spec.clone();
        expected.banks[bank].presets[slot] = replacement;
        assert_eq!(replaced.as_bytes(), expected.serialize().bytes, "{label}");
        let changed = snapshot(&replaced);
        cases.add(fixed, "save-copy", "source", replaced.as_bytes());
        assert!(
            replaced.save_copy(source).is_err(),
            "{label}: source overwrite"
        );
        assert_eq!(
            snapshot(&replaced),
            changed,
            "{label}: failed source save committed"
        );
        cases.add(fixed, "save-copy", "new", replaced.as_bytes());
        replaced.save_copy(copy).unwrap();
        assert!(
            !replaced.is_dirty(),
            "{label}: save did not mark document clean"
        );
        assert_eq!(
            fs::read(copy).unwrap(),
            changed.bytes,
            "{label}: saved copy"
        );
        assert_eq!(
            fs::read(source).unwrap(),
            bytes,
            "{label}: changed original"
        );
        replaced.undo();
        let before_failed_copy = snapshot(&replaced);
        assert!(
            replaced.is_dirty(),
            "{label}: undo should differ from saved copy"
        );
        cases.add(fixed, "save-copy", "existing", replaced.as_bytes());
        assert!(
            replaced.save_copy(copy).is_err(),
            "{label}: existing output overwrite"
        );
        assert_eq!(
            snapshot(&replaced),
            before_failed_copy,
            "{label}: failed save committed"
        );
        assert_eq!(
            fs::read(copy).unwrap(),
            changed.bytes,
            "{label}: existing output bytes"
        );
        for kind in [b"L6FS", b"L6AS"] {
            let mut foreign_form = spec.clone();
            foreign_form.banks[bank].presets[slot][8..12].copy_from_slice(kind);
            let foreign_bytes = foreign_form.serialize().bytes;
            cases.add(fixed, "parse", (), &foreign_bytes);
            assert_eq!(
                BundleFile::parse(foreign_bytes.clone()).unwrap().as_bytes(),
                foreign_bytes
            );
            let foreign_path = source.with_extension(std::str::from_utf8(kind).unwrap());
            fs::write(&foreign_path, &foreign_bytes).unwrap();
            cases.add(fixed, "open", (), &foreign_bytes);
            let error = EditorDocument::open(&foreign_path)
                .err()
                .expect("reject non-model embedded form");
            assert!(
                error.contains("library of Variax models"),
                "{label}: {error}"
            );
            assert_eq!(fs::read(&foreign_path).unwrap(), foreign_bytes);
        }
    }
}

fn malformed(spec: &Spec, cases: &mut Cases) {
    let encoded = spec.serialize();
    let bytes = &encoded.bytes;
    let fixed = spec.fixed;
    let mut reject = |input: Vec<u8>, label: &str| {
        cases.add(fixed, "parse", (), &input);
        assert!(
            BundleFile::parse(input).is_err(),
            "fixed={fixed} {:?}: accepted {label}",
            spec.extension
        );
    };
    for declared in [0, bytes.len() - 9, bytes.len() - 7, u32::MAX as usize] {
        let mut changed = bytes.to_vec();
        set_length(&mut changed, 0, declared);
        reject(changed, "incorrect root length");
    }
    for cut in 0..12 {
        reject(bytes[..cut].to_vec(), "truncated FORM header");
    }
    let mut unpadded = bytes.clone();
    unpadded.extend(b"XPAD\0\0\0\x03abc");
    let unpadded_length = unpadded.len() - 8;
    set_length(&mut unpadded, 0, unpadded_length);
    reject(unpadded, "missing odd root padding");
    for (bank, &info) in encoded.bank_regions.iter().zip(&encoded.bank_info_starts) {
        // Each cut is at or next to an IFF field boundary, including the
        // reserved BINF word and both ends of the UTF-16 bank name field.
        let bank_cuts = [1, 3, 4, 7, 8, 11, 12].map(|at| bank.start + at);
        let binf_cuts = [0, 3, 4, 7, 8, 11, 12, 13, 44, 74, 75].map(|at| info + at);
        for cut in bank_cuts.into_iter().chain(binf_cuts) {
            let prefix = bytes[..cut].to_vec();
            reject(prefix.clone(), "truncated bank header or BINF");
            let mut repaired_root = prefix;
            set_length(&mut repaired_root, 0, cut - 8);
            reject(repaired_root, "truncated bank with repaired FORM length");
        }
        let mut bad_name = bytes.to_vec();
        bad_name[info + 12..info + 16].copy_from_slice(&[0xd8, 0, 0, 0]);
        reject(bad_name, "invalid bank UTF-16");
        let mut overrun = bytes.to_vec();
        set_length(&mut overrun, info, bank.end - (info + 8) + 1);
        reject(overrun, "BINF overruns its BANK/FLDR");
        // Repair all enclosing lengths, so the parser reaches BINF itself.
        for size in [0, 4, 66, 67] {
            let mut short = bytes.to_vec();
            let pad = size % 2 != 0;
            short.splice(info + 8 + size..info + 76, pad.then_some(0xa7));
            let removed = 68 - size - usize::from(pad);
            set_length(&mut short, info, size);
            set_length(&mut short, bank.start, bank.len() - 8 - removed);
            set_length(&mut short, 0, bytes.len() - 8 - removed);
            reject(short, "short BINF with consistent parent lengths");
        }
    }
}

#[test]
fn bank_and_collection_matrices_each_expand_fivefold() {
    let start = Instant::now();
    let baseline = super::historical_cases();
    let mut cases = Cases::default();
    for fixed in [true, false] {
        for counts in LAYOUTS {
            for extension in [Extension::None, Extension::Even, Extension::Odd] {
                let spec = Spec::new(fixed, extension, counts);
                let directory = tempfile::tempdir().unwrap();
                check_workflow(
                    &spec,
                    &mut cases,
                    &directory.path().join("source"),
                    &directory.path().join("copy"),
                );
                malformed(&spec, &mut cases);
            }
        }
    }
    let mut formats = BTreeMap::new();
    for (fixed, kind, count, digest) in [
        (
            true,
            "vwb",
            246,
            "42aa712cf71834fc67142af5e2f19a2a7f97fd52ad0714c0fb964acf5375ca67",
        ),
        (
            false,
            "l6c",
            22,
            "acc8cbfed31194c35214dc42e4919c545c97c3201f6f4a5c2d3cd3410b85c222",
        ),
    ] {
        let historical = manifest(baseline.0.iter().filter(|key| key.fixed == fixed).cloned());
        assert_eq!(
            historical["distinct"], count,
            "{kind}: baseline distinct count"
        );
        assert_eq!(historical["sha256"], digest, "{kind}: baseline digest");
        let added = manifest(
            cases
                .0
                .difference(&baseline.0)
                .filter(|key| key.fixed == fixed)
                .cloned(),
        );
        let combined = manifest(
            baseline
                .0
                .union(&cases.0)
                .filter(|key| key.fixed == fixed)
                .cloned(),
        );
        assert!(
            combined["distinct"].as_u64().unwrap() >= 5 * historical["distinct"].as_u64().unwrap(),
            "{kind}: insufficient expansion: {historical} -> {combined}"
        );
        formats.insert(
            kind,
            json!({"baseline": historical, "new": added, "combined": combined}),
        );
    }
    println!(
        "{:#}",
        json!({
            "schema": 1,
            "formats": formats,
            "environment": {"os": env::consts::OS, "architecture": env::consts::ARCH},
            "generator": "fixed layouts, no RNG",
            "elapsed_seconds": start.elapsed().as_secs_f64()
        })
    );
}

#[test]
#[ignore = "requires the local, hash-pinned Workbench 1.75 JAR and JDK"]
fn bank_and_collection_match_bounded_original_workbench_read_and_save() {
    let started = Instant::now();
    let jdk = PathBuf::from(env::var_os("VARIAX_WORKBENCH_JDK").unwrap());
    let jar = PathBuf::from(env::var_os("VARIAX_WORKBENCH_JAR").unwrap());
    let jar_hash = format!("{:x}", Sha256::digest(fs::read(&jar).unwrap()));
    assert_eq!(
        jar_hash,
        "053b1a9c469472d4733711a102a3bddb9f4a105d1cdd70c3936a5885139f16ba"
    );
    let temporary = tempfile::tempdir().unwrap();
    let helper = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts/InspectBundle.java");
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
    let java = || {
        let mut command = Command::new(jdk.join("java"));
        command
            .args(["-Djava.awt.headless=true", "-Dfile.encoding=UTF-8", "-cp"])
            .arg(&classpath)
            .arg("InspectBundle");
        command
    };
    let success = |operation: &str, command: &mut Command| {
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{operation}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n")
    };

    let mut measured = Cases::default();
    let mut exact = 0;
    let mut normalized = 0;
    let mut odd_rejected = 0;
    for fixed in [true, false] {
        let kind = if fixed { "vwb" } else { "l6c" };
        for (index, counts) in [vec![0], vec![0, 2, 0], vec![2, 1, 3]].iter().enumerate() {
            for extension in [Extension::None, Extension::Even] {
                let label = format!("{kind}-{index}-{extension:?}");
                let source = temporary.path().join(format!("{label}.{kind}"));
                let copy = temporary.path().join(format!("{label}.resaved.{kind}"));
                let mut spec = Spec::new(fixed, extension, counts);
                // The original reader also supports both non-Variax forms.
                for (slot, model) in spec
                    .banks
                    .iter_mut()
                    .flat_map(|bank| &mut bank.presets)
                    .enumerate()
                {
                    model[8..12].copy_from_slice([b"L6PA", b"L6FS", b"L6AS"][slot % 3]);
                }
                let bytes = spec.serialize().bytes;
                fs::write(&source, &bytes).unwrap();
                let rust = BundleFile::parse(bytes.clone()).unwrap();
                assert_eq!(
                    success(&label, java().arg("inspect").arg(&source)),
                    rust.summary(),
                    "{label}"
                );
                measured.add(fixed, "java-read", (), &bytes);
                exact += 1;
                assert_eq!(
                    success(&label, java().arg("resave").arg(&source).arg(&copy)),
                    rust.summary(),
                    "{label}"
                );
                assert_eq!(
                    fs::read(&source).unwrap(),
                    bytes,
                    "{label}: modified input on resave"
                );
                let saved = fs::read(&copy).unwrap();
                let resaved = BundleFile::parse(saved.clone()).unwrap();
                assert_eq!(
                    resaved.summary(),
                    rust.summary(),
                    "{label}: resaved semantic fields"
                );
                for (before, after) in rust.banks().iter().zip(resaved.banks()) {
                    assert_eq!(before.fixed, after.fixed, "{label}: resaved BANK/FLDR kind");
                    for (input, output) in before.presets().iter().zip(after.presets()) {
                        assert_eq!(
                            &input.as_bytes()[8..12],
                            &output.as_bytes()[8..12],
                            "{label}: resaved embedded FORM kind"
                        );
                    }
                }
                if extension == Extension::Even {
                    for tag in [b"XRT1", b"XBK1", b"XPS1"] {
                        assert!(
                            !saved.windows(4).any(|window| window == tag),
                            "{label}: original retained an opaque chunk"
                        );
                    }
                    normalized += 1;
                }
                measured.add(fixed, "java-resave", "new", &bytes);
            }
        }
        // One trailing odd root extension per type matches the documented
        // original padding-count behavior without sending malformed bytes.
        let mut bytes = Spec::new(fixed, Extension::None, &[0, 2, 3])
            .serialize()
            .bytes;
        bytes.extend(Extension::Odd.chunk(b"XRT1"));
        let length = bytes.len() - 8;
        set_length(&mut bytes, 0, length);
        let source = temporary.path().join(format!("{kind}-odd.{kind}"));
        fs::write(&source, &bytes).unwrap();
        let output = java().arg("inspect").arg(&source).output().unwrap();
        assert!(
            !output.status.success()
                && String::from_utf8_lossy(&output.stderr).contains("java.io.EOFException"),
            "{kind}: original odd-extension response changed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(BundleFile::parse(bytes.clone()).unwrap().as_bytes(), bytes);
        assert_eq!(fs::read(&source).unwrap(), bytes);
        measured.add(fixed, "java-read", (), &bytes);
        odd_rejected += 1;
    }
    assert_eq!((exact, normalized, odd_rejected), (12, 6, 2));
    println!(
        "{:#}",
        json!({
            "schema": 1,
            "jar_sha256": jar_hash,
            "exact_read_and_resave_summary": exact,
            "resaves_dropping_unknown_even_extensions": normalized,
            "known_odd_padding_eof": odd_rejected,
            "operations": manifest(measured.0.into_iter()),
            "elapsed_seconds": started.elapsed().as_secs_f64(),
        })
    );
}
