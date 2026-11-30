//! Recoverable library backups on disk, shared by every front end (the
//! `variax-probe` CLI and the app), so both write and read the same layout.
//!
//! A backup folder is written as `<name>.partial` and renamed to `<name>`
//! (or `<name>-INCOMPLETE`) only when finished. It holds every device reply
//! as an exact `.syx` file, `index.txt`, `log.txt`, `RESTORE.txt` and
//! `MANIFEST.sha256` (hashes read back from disk, `sha256sum -c` format).
//! Files keep their normal write permissions. New backups never overwrite
//! existing files. Loading checks the manifest before decoding anything.
//!
//! Each family defines its v1 layout. This module coordinates comparisons
//! and keeps the public backup API used by the app and owner probes.

use crate::family::{podxt, variax};
use crate::session::Log;
use sha2::{Digest, Sha256};
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

// Compatibility exports for callers of the original backup API (#214).
pub use podxt::backup::{
    LoadedPodxt, PODXT_RESTORE, load_podxt_library, podxt_entry_name, podxt_index_line,
    save_podxt_library,
};
pub use variax::backup::{
    LoadedVariax, VARIAX_RESTORE, load_variax_library, save_variax_library, variax_index_line,
    variax_preset_stem,
};

pub const FORMAT: &str = "line6-devices backup v1";

type Echo = Box<dyn FnMut(&str)>;

/// One run folder. Implements [`Log`], so it can be handed to a session.
pub struct BackupFolder {
    root: PathBuf,
    name: String,
    work: PathBuf,
    lines: Vec<String>,
    files: Vec<String>,
    restore_note: Option<String>,
    echo: Option<Echo>,
}

impl BackupFolder {
    /// A new `<name>.partial` under `root`. Fails if `<name>`,
    /// `<name>-INCOMPLETE` or `<name>.partial` already exists.
    pub fn create(root: &Path, name: &str) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
        for taken in [name.to_owned(), format!("{name}-INCOMPLETE")] {
            if root.join(&taken).exists() {
                return Err(format!("{} already exists", root.join(taken).display()));
            }
        }
        let work = root.join(format!("{name}.partial"));
        fs::create_dir(&work).map_err(|e| format!("{}: {e}", work.display()))?;
        Ok(Self {
            root: root.to_owned(),
            name: name.to_owned(),
            work,
            lines: Vec::new(),
            files: Vec::new(),
            restore_note: None,
            echo: None,
        })
    }

    /// Also passes every logged line to `echo` (for example to print it).
    pub fn with_echo(mut self, echo: impl FnMut(&str) + 'static) -> Self {
        self.echo = Some(Box::new(echo));
        self
    }

    /// Keeps a line for log.txt without echoing it.
    pub fn record(&mut self, text: String) {
        self.lines.push(text);
    }

    pub fn set_restore_note(&mut self, text: &str) {
        self.restore_note = Some(text.to_owned());
    }

    /// Writes one new file (create-new, synced). `name` may contain folders.
    pub fn file(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.work.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("{}: {e}", path.display()))?;
        self.files.push(name.to_owned());
        Ok(())
    }

    /// Writes log, restore note and manifest, then renames the folder
    /// (`-INCOMPLETE` unless `complete`). Returns the finished path.
    pub fn finish(mut self, complete: bool) -> Result<PathBuf, String> {
        let mut log = self.lines.join("\n");
        log.push('\n');
        self.file("log.txt", log.as_bytes())?;
        if let Some(note) = self.restore_note.take() {
            self.file("RESTORE.txt", note.as_bytes())?;
        }
        let mut files = self.files.clone();
        files.sort();
        let mut manifest = String::new();
        for name in &files {
            let bytes = fs::read(self.work.join(name)).map_err(|e| format!("{name}: {e}"))?;
            manifest.push_str(&format!("{}  {name}\n", digest(&bytes)));
        }
        self.file("MANIFEST.sha256", manifest.as_bytes())?;
        let target = self.root.join(if complete {
            self.name.clone()
        } else {
            format!("{}-INCOMPLETE", self.name)
        });
        if target.exists() {
            return Err(format!(
                "{} already exists; data left in {}",
                target.display(),
                self.work.display()
            ));
        }
        fs::rename(&self.work, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok(target)
    }
}

impl Log for BackupFolder {
    fn line(&mut self, text: String) {
        if let Some(echo) = self.echo.as_mut() {
            echo(&text);
        }
        self.lines.push(text);
    }
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn check_directory(path: &Path, snapshot: &str) -> Result<(), String> {
    if !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        return Err(format!(
            "Expected a plain {snapshot} directory at {}.",
            path.display()
        ));
    }
    Ok(())
}

pub(crate) fn check_members(
    root: &Path,
    prefix: &str,
    directories: &[&str],
    hashes: &BTreeMap<impl Borrow<str> + Ord, String>,
    snapshot: &str,
) -> Result<(), String> {
    let dir = root.join(prefix);
    check_directory(&dir, snapshot)?;
    for entry in fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let basename = entry.file_name();
        let name = basename
            .to_str()
            .ok_or_else(|| format!("Invalid {snapshot} filename."))?;
        if directories.contains(&name) {
            check_directory(&entry.path(), snapshot)?;
            continue;
        }
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        if !(prefix.is_empty() && name == "MANIFEST.sha256" || hashes.contains_key(path.as_str())) {
            return Err(format!("Unlisted {snapshot} file {path:?}."));
        }
    }
    Ok(())
}

pub(crate) fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let fail = |error: std::io::Error| format!("{}: {error}", path.display());
    let metadata = fs::symlink_metadata(path).map_err(fail)?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(format!(
            "Expected a regular snapshot file of at most {limit} bytes at {}.",
            path.display()
        ));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(fail)?;
    if !file.metadata().map_err(fail)?.is_file() {
        return Err(format!(
            "Expected a regular snapshot file at {}.",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    if bytes.len() > limit {
        return Err(format!(
            "Snapshot file exceeds {limit} bytes at {}.",
            path.display()
        ));
    }
    Ok(bytes)
}

/// `YYYYMMDDTHHMMSSZ` and `YYYY-MM-DD HH:MM:SS UTC` for a Unix time.
pub fn utc(seconds: u64) -> (String, String) {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (h, m, s) = (rest / 3600, rest % 3600 / 60, rest % 60);
    // Civil-from-days (H. Hinnant), proleptic Gregorian.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}{month:02}{day:02}T{h:02}{m:02}{s:02}Z"),
        format!("{year:04}-{month:02}-{day:02} {h:02}:{m:02}:{s:02} UTC"),
    )
}

/// Checks every line of `MANIFEST.sha256`; returns how many files matched.
pub fn verify_manifest(dir: &Path) -> Result<usize, String> {
    verified_manifest_entries(dir).map(|entries| entries.len())
}

/// Checks the manifest and returns the names covered by it.
pub fn verified_manifest_entries(dir: &Path) -> Result<Vec<String>, String> {
    let path = dir.join("MANIFEST.sha256");
    let manifest = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut checked = Vec::new();
    for line in manifest.lines().filter(|line| !line.is_empty()) {
        let (hash, name) = line
            .split_once("  ")
            .ok_or_else(|| format!("malformed manifest line: {line}"))?;
        if name.contains("..") || name.starts_with('/') {
            return Err(format!("manifest names a path outside the folder: {name}"));
        }
        let bytes = fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if digest(&bytes) != hash {
            return Err(format!("{name} does not match MANIFEST.sha256"));
        }
        checked.push(name.to_owned());
    }
    if checked.is_empty() {
        return Err("MANIFEST.sha256 lists no files".into());
    }
    Ok(checked)
}

pub(crate) fn read_optional(dir: &Path, name: &str) -> Result<Option<Vec<u8>>, String> {
    let path = dir.join(name);
    if path.exists() {
        fs::read(&path)
            .map(Some)
            .map_err(|e| format!("{name}: {e}"))
    } else {
        Ok(None)
    }
}

fn library_files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    for folder in variax::backup::STORED_FOLDERS
        .iter()
        .chain(podxt::backup::STORED_FOLDERS)
    {
        let path = dir.join(folder);
        if !path.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".syx") {
                let bytes = fs::read(entry.path()).map_err(|e| format!("{name}: {e}"))?;
                files.insert(format!("{folder}/{name}"), bytes);
            }
        }
    }
    Ok(files)
}

pub struct Comparison {
    pub identical: usize,
    pub problems: Vec<String>,
}

impl Comparison {
    /// Both folders hold the same non-empty set of stored entries, byte for byte.
    pub fn verified(&self) -> bool {
        self.problems.is_empty() && self.identical > 0
    }
}

/// Compares the stored entries of two library backups byte for byte.
/// Optional Variax bank-name replies and current/original tones are excluded.
pub fn compare(a: &Path, b: &Path) -> Result<Comparison, String> {
    let (left, right) = (library_files(a)?, library_files(b)?);
    let mut identical = 0;
    let mut problems = Vec::new();
    for (name, bytes) in &left {
        match right.get(name) {
            Some(other) if other == bytes => identical += 1,
            Some(_) => problems.push(format!("differs: {name}")),
            None => problems.push(format!("only in first: {name}")),
        }
    }
    for name in right.keys().filter(|name| !left.contains_key(*name)) {
        problems.push(format!("only in second: {name}"));
    }
    Ok(Comparison {
        identical,
        problems,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::variax::backup::variax_bank_name_file;
    use crate::family::variax::tests::{bank_reply, encode_reply};
    use crate::identity::{
        Identity,
        tests::{PODXT_LIVE, VARIAX_600},
    };

    struct TempRoot(PathBuf);

    impl TempRoot {
        fn new(tag: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("line6-devices-{tag}-{}", std::process::id()));
            let _ = make_writable_and_remove(&path);
            Self(path)
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = make_writable_and_remove(&self.0);
        }
    }

    fn make_writable_and_remove(path: &Path) -> std::io::Result<()> {
        if !path.exists() {
            return Ok(());
        }
        fn walk(path: &Path) -> std::io::Result<()> {
            for entry in fs::read_dir(path)? {
                let entry = entry?.path();
                if entry.is_dir() {
                    walk(&entry)?;
                } else {
                    let mut p = fs::metadata(&entry)?.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    p.set_readonly(false);
                    fs::set_permissions(&entry, p)?;
                }
            }
            Ok(())
        }
        walk(path)?;
        fs::remove_dir_all(path)
    }

    fn variax_library() -> variax::Library {
        let reply = |name: &[u8]| {
            let mut raw = [0u8; 96];
            raw[..name.len()].copy_from_slice(name);
            encode_reply(&raw)
        };
        let zero = encode_reply(&[0; 96]);
        let presets = variax::Preset::all()
            .map(|preset| {
                let first = reply(format!("P{}", preset.program_number()).as_bytes());
                let metadata = variax::PresetMetadata::from_replies(&first, &zero).unwrap();
                variax::StoredPreset {
                    preset,
                    replies: [first, zero.clone()],
                    metadata,
                }
            })
            .collect();
        let original_first = reply(b"P4");
        variax::Library {
            identified: variax::Identified {
                reply: VARIAX_600.to_vec(),
                identity: Identity::parse(&VARIAX_600).unwrap(),
                requests: 1,
            },
            original: variax::PresetMetadata::from_replies(&original_first, &zero).unwrap(),
            original_replies: [original_first, zero.clone()],
            presets,
            bank_names: Vec::new(),
            release_error: None,
            restore: variax::Restore::NoUniqueMatch { matches: 0 },
            stopped: None,
        }
    }

    fn podxt_dump(name: &[u8]) -> podxt::EditBuffer {
        let mut raw = vec![0xf0, 0x00, 0x01, 0x0c, 0x03, 0x74, 0x0a];
        let mut padded = name.to_vec();
        padded.resize(16, b' ');
        raw.extend(padded);
        raw.resize(podxt::EDIT_BUFFER_LEN - 1, 0);
        raw.push(0xf7);
        podxt::EditBuffer::parse(raw).unwrap()
    }

    fn podxt_library() -> podxt::Library {
        let entries = podxt::Location::all(&[podxt::BankKind::FxSetups])
            .take(4)
            .map(|location| podxt::StoredTone {
                location,
                tone: podxt_dump(format!("FX {}", location.index()).as_bytes()),
            })
            .collect();
        podxt::Library {
            identity_reply: PODXT_LIVE.to_vec(),
            before: podxt_dump(b"Current"),
            after: Ok(podxt_dump(b"Current")),
            entries,
            stopped: None,
        }
    }

    #[test]
    fn utc_formats_known_instants() {
        assert_eq!(utc(0).1, "1970-01-01 00:00:00 UTC");
        assert_eq!(utc(951_782_400).0, "20000229T000000Z");
        assert_eq!(utc(1_795_408_934).1, "2026-11-23 04:42:14 UTC");
    }

    #[test]
    fn variax_backup_round_trips_through_the_manifest() {
        let root = TempRoot::new("variax");
        let library = variax_library();
        let mut folder = BackupFolder::create(&root.0, "lib").unwrap();
        save_variax_library(&mut folder, &library).unwrap();
        let dir = folder.finish(true).unwrap();
        assert_eq!(dir, root.0.join("lib"));
        let mut names = verified_manifest_entries(&dir).unwrap();
        names.push("MANIFEST.sha256".into());
        for name in names {
            let path = dir.join(name);
            assert!(!fs::metadata(&path).unwrap().permissions().readonly());
            OpenOptions::new().write(true).open(path).unwrap();
        }
        let loaded = load_variax_library(&dir).unwrap();
        assert_eq!(loaded.presets.len(), 60);
        assert!(loaded.bank_names.is_empty());
        assert_eq!(loaded.original.unwrap().name, "P4");
        for ((preset, metadata), stored) in loaded.presets.iter().zip(&library.presets) {
            assert_eq!(*preset, stored.preset);
            assert_eq!(metadata.raw, stored.metadata.raw);
        }
        assert!(compare(&dir, &dir).unwrap().verified());
        assert!(BackupFolder::create(&root.0, "lib").is_err());
    }

    #[test]
    fn legacy_read_only_libraries_still_load() {
        let root = TempRoot::new("legacy-read-only");
        let mut variax_folder = BackupFolder::create(&root.0, "variax").unwrap();
        save_variax_library(&mut variax_folder, &variax_library()).unwrap();
        let variax = variax_folder.finish(true).unwrap();
        let mut podxt_folder = BackupFolder::create(&root.0, "podxt").unwrap();
        save_podxt_library(&mut podxt_folder, &podxt_library()).unwrap();
        let podxt = podxt_folder.finish(true).unwrap();

        for dir in [&variax, &podxt] {
            let mut names = verified_manifest_entries(dir).unwrap();
            names.push("MANIFEST.sha256".into());
            for name in names {
                let path = dir.join(name);
                let mut permissions = fs::metadata(&path).unwrap().permissions();
                permissions.set_readonly(true);
                fs::set_permissions(path, permissions).unwrap();
            }
        }

        assert_eq!(load_variax_library(&variax).unwrap().presets.len(), 60);
        assert_eq!(load_podxt_library(&podxt).unwrap().entries.len(), 4);
        for dir in [variax, podxt] {
            assert!(
                fs::metadata(dir.join("MANIFEST.sha256"))
                    .unwrap()
                    .permissions()
                    .readonly()
            );
        }
    }

    #[test]
    fn old_and_new_variax_backups_load_and_compare_all_120_preset_files() {
        let root = TempRoot::new("variax-formats");
        let mut library = variax_library();
        let mut old = BackupFolder::create(&root.0, "old").unwrap();
        save_variax_library(&mut old, &library).unwrap();
        let old = old.finish(true).unwrap();

        library.bank_names = (0..12)
            .map(|bank| {
                let raw = bank_reply(format!("Actual bank {bank} ").as_bytes());
                (bank, variax::BankName::from_reply(raw).unwrap())
            })
            .collect();
        let mut new = BackupFolder::create(&root.0, "new").unwrap();
        save_variax_library(&mut new, &library).unwrap();
        let new = new.finish(true).unwrap();

        let loaded_old = load_variax_library(&old).unwrap();
        let loaded_new = load_variax_library(&new).unwrap();
        assert_eq!(loaded_old.presets.len(), 60);
        assert_eq!(loaded_new.presets, loaded_old.presets);
        assert!(loaded_old.bank_names.is_empty());
        assert_eq!(loaded_new.bank_names, library.bank_names);
        assert_eq!(
            verify_manifest(&new).unwrap(),
            verify_manifest(&old).unwrap() + 12
        );

        let index = fs::read_to_string(new.join("index.txt")).unwrap();
        let manifest = fs::read_to_string(new.join("MANIFEST.sha256")).unwrap();
        for (bank, name) in &library.bank_names {
            assert!(
                index
                    .lines()
                    .any(|line| line == format!("Bank {bank:02} name: {:?}", name.name))
            );
            let file = variax_bank_name_file(*bank);
            assert_eq!(fs::read(new.join(&file)).unwrap(), name.reply);
            assert!(
                manifest
                    .lines()
                    .any(|line| line.ends_with(&format!("  {file}")))
            );
        }
        let comparison = compare(&old, &new).unwrap();
        assert!(comparison.verified());
        assert_eq!(comparison.identical, 120);
    }

    #[test]
    fn podxt_backup_round_trips_and_detects_tampering() {
        let root = TempRoot::new("podxt");
        let mut folder = BackupFolder::create(&root.0, "lib").unwrap();
        save_podxt_library(&mut folder, &podxt_library()).unwrap();
        let dir = folder.finish(true).unwrap();
        let loaded = load_podxt_library(&dir).unwrap();
        assert_eq!(loaded.entries.len(), 4);
        assert_eq!(loaded.entries[2].tone.name(), "FX 2");
        assert_eq!(loaded.before.unwrap().name(), "Current");

        let victim = dir.join(podxt_entry_name(loaded.entries[0].location));
        let mut bytes = fs::read(&victim).unwrap();
        bytes[10] ^= 1;
        fs::write(&victim, bytes).unwrap();
        assert!(
            verify_manifest(&dir)
                .unwrap_err()
                .contains("does not match")
        );
        assert!(load_podxt_library(&dir).is_err());
    }

    #[test]
    fn incomplete_runs_are_marked_and_compare_reports_differences() {
        let root = TempRoot::new("compare");
        let mut a = BackupFolder::create(&root.0, "a").unwrap();
        save_podxt_library(&mut a, &podxt_library()).unwrap();
        let a = a.finish(true).unwrap();
        let mut library = podxt_library();
        library.entries.pop();
        let mut b = BackupFolder::create(&root.0, "b").unwrap();
        save_podxt_library(&mut b, &library).unwrap();
        let b = b.finish(false).unwrap();
        assert_eq!(b, root.0.join("b-INCOMPLETE"));
        let comparison = compare(&a, &b).unwrap();
        assert!(!comparison.verified());
        assert_eq!(comparison.identical, 3);
        assert_eq!(comparison.problems.len(), 1);
    }
}
