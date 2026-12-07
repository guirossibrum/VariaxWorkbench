use crate::podxt_library::CompletedPodxtBackup;
use crate::variax_library::CompletedVariaxBackup;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

#[path = "library_preferences/variax_cache.rs"]
pub mod variax_cache;

/// Startup choices stored beside the app's editor preferences. Each update
/// creates a new record, so backup and archive selections cannot clobber each other.
pub struct LibraryPreferences {
    variax: LibraryStore,
    podxt: LibraryStore,
}

struct LibraryStore {
    directory: PathBuf,
}

/// A remembered Skip or an existing verified backup satisfies the startup offer.
pub fn startup_backup_decided(root: &Path, family: &str) -> bool {
    let folder = (!cfg!(test)).then(crate::output_paths::backup).flatten();
    startup_backup_decided_in(root, folder.as_deref(), family)
}

pub fn startup_backup_decided_in(root: &Path, folder: Option<&Path>, family: &str) -> bool {
    if !matches!(family, "variax" | "podxt" | "workbench-hd") {
        return false;
    }
    if remembered_skip(root, family) {
        return true;
    }
    let verify_family: fn(&Path) -> bool = match family {
        "variax" => |path| CompletedVariaxBackup::import(path).is_ok(),
        "podxt" => |path| crate::podxt_library::verify_complete_manifest(path).is_ok(),
        _ => return false,
    };
    let verify = |path: &Path| {
        !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".partial"))
            && verify_family(path)
    };
    folder
        .and_then(|folder| fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .any(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()) && verify(&entry.path()))
        || backup_sources(root, family)
            .records::<BackupPath>("source-")
            .any(|source| verify(&source.path))
        || (family == "podxt"
            && LibraryStore {
                directory: root.join("podxt-library-backups"),
            }
            .records::<ImportedBackupPath>("backup-")
            .any(|source| verify(&source.path)))
}

fn remembered_skip(root: &Path, family: &str) -> bool {
    let store = LibraryStore {
        directory: root.to_owned(),
    };
    let line = format!("{family}=skip");
    fs::read_to_string(root.join(format!("first-backup-{family}.txt")))
        .is_ok_and(|contents| contents.trim() == "skip")
        || [
            "variax",
            "podxt",
            "workbench-hd",
            "variax-podxt",
            "variax-workbench-hd",
            "podxt-workbench-hd",
            "variax-podxt-workbench-hd",
        ]
        .into_iter()
        .any(|offer| {
            fs::read_to_string(root.join(format!("first-backup-offer-{offer}.txt")))
                .is_ok_and(|contents| contents.lines().any(|choice| choice == line))
        })
        || store
            .records::<String>("first-backup-choice-")
            .any(|contents| contents.lines().any(|choice| choice == line))
}

#[derive(Deserialize, Serialize)]
struct BackupPath {
    #[serde(with = "os_path")]
    path: PathBuf,
}

// The editor's older "Use library backup" choice used a UTF-8 PathBuf.
#[derive(Deserialize)]
struct ImportedBackupPath {
    path: PathBuf,
}

fn backup_sources(root: &Path, family: &str) -> LibraryStore {
    LibraryStore {
        directory: root.join(format!("{family}-library-preferences")),
    }
}

pub fn remember_startup_backup(root: &Path, family: &str, accepted: bool) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let path = root.join(format!("first-backup-{family}.txt"));
    crate::document::save_new(&path, if accepted { b"yes\n" } else { b"skip\n" }).or_else(|error| {
        if path.is_file() && !accepted && !remembered_skip(root, family) {
            remember_startup_backup_offer(root, &[(family, false)])
        } else if path.is_file() {
            Ok(())
        } else {
            Err(error)
        }
    })
}

/// Save all decisions from one dialog in one atomic record.
pub fn remember_startup_backup_offer(root: &Path, choices: &[(&str, bool)]) -> Result<(), String> {
    let mut offered = Vec::new();
    let mut decisions = String::new();
    for family in ["variax", "podxt", "workbench-hd"] {
        let Some((_, selected)) = choices.iter().copied().find(|(shown, _)| *shown == family)
        else {
            continue;
        };
        use std::fmt::Write as _;
        offered.push(family);
        let decision = if selected { "yes" } else { "skip" };
        writeln!(decisions, "{family}={decision}").expect("write to String");
    }
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let path = root.join(format!("first-backup-offer-{}.txt", offered.join("-")));
    crate::document::save_new(&path, decisions.as_bytes()).or_else(|error| {
        if !path.is_file() {
            return Err(error);
        }
        if choices
            .iter()
            .any(|(family, accepted)| !accepted && !remembered_skip(root, family))
        {
            LibraryStore {
                directory: root.to_owned(),
            }
            .record("first-backup-choice", &decisions)?;
        }
        Ok(())
    })
}

#[cfg(test)]
#[test]
fn hd_skip_survives_three_family_offer_without_suppressing_accepted_families() {
    let dir = tempfile::tempdir().unwrap();
    remember_startup_backup_offer(
        dir.path(),
        &[("variax", true), ("podxt", true), ("workbench-hd", false)],
    )
    .unwrap();
    assert!(startup_backup_decided_in(dir.path(), None, "workbench-hd"));
    assert!(!startup_backup_decided_in(dir.path(), None, "variax"));
    assert!(!startup_backup_decided_in(dir.path(), None, "podxt"));
    assert!(!startup_backup_decided_in(dir.path(), None, "unknown"));
    let text = fs::read_to_string(
        dir.path()
            .join("first-backup-offer-variax-podxt-workbench-hd.txt"),
    )
    .unwrap();
    assert_eq!(text, "variax=yes\npodxt=yes\nworkbench-hd=skip\n");
}

#[cfg(test)]
#[test]
fn hd_acceptance_alone_does_not_claim_a_verified_backup_and_later_skip_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    remember_startup_backup_offer(dir.path(), &[("workbench-hd", true)]).unwrap();
    assert!(!startup_backup_decided_in(dir.path(), None, "workbench-hd"));
    remember_startup_backup_offer(dir.path(), &[("workbench-hd", false)]).unwrap();
    assert!(startup_backup_decided_in(dir.path(), None, "workbench-hd"));
}

#[cfg(test)]
#[test]
fn hd_skip_is_found_in_each_supported_offer_combination() {
    for choices in [
        vec![("workbench-hd", false)],
        vec![("variax", true), ("workbench-hd", false)],
        vec![("podxt", true), ("workbench-hd", false)],
        vec![("variax", true), ("podxt", true), ("workbench-hd", false)],
    ] {
        let dir = tempfile::tempdir().unwrap();
        remember_startup_backup_offer(dir.path(), &choices).unwrap();
        assert!(startup_backup_decided_in(dir.path(), None, "workbench-hd"));
    }
}

impl LibraryPreferences {
    pub fn new(editor_preferences: &Path) -> Self {
        Self {
            variax: LibraryStore {
                directory: editor_preferences.with_file_name("variax-library-preferences"),
            },
            podxt: LibraryStore {
                directory: editor_preferences.with_file_name("podxt-library-preferences"),
            },
        }
    }

    /// Most recent recorded complete backup whose folder still verifies.
    pub fn latest_variax_library(&self) -> Option<CompletedVariaxBackup> {
        let mut backups: Vec<CompletedVariaxBackup> = self.variax.records("backup").collect();
        backups.sort_by_key(|backup| std::cmp::Reverse(backup.completed_at));
        backups
            .into_iter()
            .find(CompletedVariaxBackup::verify_again)
    }

    /// Most recent complete PODxt Live snapshot with a valid manifest.
    pub fn latest_podxt_library(&self) -> Option<CompletedPodxtBackup> {
        let mut backups: Vec<CompletedPodxtBackup> = self.podxt.records("backup").collect();
        backups.sort_by_key(|backup| std::cmp::Reverse(backup.completed_at));
        backups
            .into_iter()
            .find(|backup| backup.verified_entries().is_ok())
    }

    /// Most recently chosen owner archive, if it still exists. The caller
    /// verifies the fingerprint again when extracting factory presets.
    pub fn factory_archive(&self) -> Option<PathBuf> {
        let archive = self
            .variax
            .records::<ArchiveChoice>("archive")
            .max_by_key(|choice| choice.chosen_at)?;
        let path = PathBuf::from(archive.path);
        path.is_file().then_some(path)
    }

    /// Copy the verified files into app data and publish a startup receipt
    /// only after the independent copy passes the same checks.
    pub fn remember_backup(&self, backup: &CompletedVariaxBackup) -> Result<(), String> {
        let entries = backup.verified_entries()?;
        self.variax.remember_source(backup.folder())?;
        self.variax
            .save_snapshot(backup.folder(), &entries, |folder| {
                let mut receipt = backup.clone();
                receipt.folder = folder;
                receipt.verified_entries()?;
                Ok(receipt)
            })
    }

    /// Keep an independent copy of the Device check PODxt Live backup in app data.
    pub fn remember_podxt_backup(&self, backup: &CompletedPodxtBackup) -> Result<(), String> {
        let entries = backup.verified_entries()?;
        self.podxt.remember_source(backup.folder())?;
        self.podxt
            .save_snapshot(backup.folder(), &entries, |folder| {
                let mut receipt = backup.clone();
                receipt.folder = folder;
                receipt.verified_entries()?;
                Ok(receipt)
            })
    }

    /// Validate the owner's .vxf through the existing file-only factory
    /// extractor before remembering its path. The original stays in place.
    pub fn remember_factory_archive(&self, path: &Path) -> Result<(), String> {
        self.remember_archive_with(path, validate_factory_archive)
    }

    fn remember_archive_with(
        &self,
        path: &Path,
        validate: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("vxf"))
        {
            return Err("Choose a Variax firmware archive (.vxf).".into());
        }
        let path = std::path::absolute(path).map_err(|error| error.to_string())?;
        if !path.is_file() {
            return Err("The selected Variax firmware archive is not a regular file.".into());
        }
        validate(&path)?;
        self.variax.record(
            "archive",
            &ArchiveChoice {
                chosen_at: SystemTime::now(),
                path: path.into_os_string(),
            },
        )
    }
}

impl LibraryStore {
    fn remember_source(&self, path: &Path) -> Result<(), String> {
        let path = std::path::absolute(path).map_err(|error| error.to_string())?;
        self.record("source", &BackupPath { path })
    }

    fn save_snapshot<T: Serialize>(
        &self,
        source: &Path,
        entries: &[String],
        verify_receipt: impl FnOnce(PathBuf) -> Result<T, String>,
    ) -> Result<(), String> {
        let snapshots = std::path::absolute(self.directory.join("snapshots"))
            .map_err(|error| error.to_string())?;
        fs::create_dir_all(&snapshots).map_err(|error| error.to_string())?;
        let (snapshot, folder) = stage_snapshot(&snapshots, source, entries, None)?;
        self.record("backup", &verify_receipt(folder)?)?;
        let _ = snapshot.keep();
        Ok(())
    }

    fn records<T: serde::de::DeserializeOwned>(
        &self,
        prefix: &'static str,
    ) -> impl Iterator<Item = T> {
        fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(move |entry| {
                let name = entry.file_name();
                let name = name.to_str()?;
                if !name.starts_with(prefix) || !name.ends_with(".json") {
                    return None;
                }
                serde_json::from_reader(std::io::BufReader::new(fs::File::open(entry.path()).ok()?))
                    .ok()
            })
    }

    fn record(&self, prefix: &str, value: &impl Serialize) -> Result<(), String> {
        fs::create_dir_all(&self.directory).map_err(|error| error.to_string())?;
        let temporary = tempfile::Builder::new()
            .prefix(".pending-")
            .tempfile_in(&self.directory)
            .map_err(|error| error.to_string())?;
        let name = temporary
            .path()
            .file_name()
            .expect("temporary filename")
            .to_string_lossy();
        let target = self.directory.join(format!("{prefix}-{name}.json"));
        persist_record(temporary, &target, value)
    }
}

fn persist_record(
    mut temporary: tempfile::NamedTempFile,
    target: &Path,
    value: &impl Serialize,
) -> Result<(), String> {
    serde_json::to_writer(&mut temporary, value).map_err(|error| error.to_string())?;
    temporary
        .write_all(b"\n")
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    temporary
        .persist_noclobber(target)
        .map_err(|error| error.error.to_string())?;
    Ok(())
}

fn stage_snapshot(
    snapshots: &Path,
    source: &Path,
    entries: &[String],
    max_file_bytes: Option<u64>,
) -> Result<(tempfile::TempDir, PathBuf), String> {
    let snapshot = tempfile::Builder::new()
        .prefix("backup-")
        .tempdir_in(snapshots)
        .map_err(|error| error.to_string())?;
    let staged = snapshot.path().join("staging");
    for name in entries
        .iter()
        .map(String::as_str)
        .chain(["MANIFEST.sha256"])
    {
        copy_snapshot_file(source, &staged, Path::new(name), max_file_bytes)?;
    }
    // The destination belongs to a newly reserved directory. Readers
    // need a separate atomically published receipt to select this copy.
    let folder = snapshot.path().join("library");
    fs::rename(&staged, &folder).map_err(|error| error.to_string())?;
    Ok((snapshot, folder))
}

fn copy_snapshot_file(
    source: &Path,
    staged: &Path,
    relative: &Path,
    max_file_bytes: Option<u64>,
) -> Result<(), String> {
    if relative.as_os_str().is_empty()
        || relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(format!(
            "Invalid backup manifest path {}.",
            relative.display()
        ));
    }
    let input = source.join(relative);
    let output = staged.join(relative);
    let copy = || -> std::io::Result<()> {
        let regular = if max_file_bytes.is_some() {
            // Cache names were already checked against the family allowlist.
            // Recheck the source components before copying them.
            fs::symlink_metadata(source)?.is_dir()
                && fs::symlink_metadata(input.parent().expect("snapshot input has a parent"))?
                    .is_dir()
                && fs::symlink_metadata(&input)?.is_file()
        } else {
            input.is_file()
        };
        if !regular {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "expected a regular file",
            ));
        }
        let mut input = crate::open_regular_file(&input)?;
        fs::create_dir_all(output.parent().expect("snapshot file has a parent"))?;
        let mut output = fs::File::create_new(&output)?;
        if let Some(limit) = max_file_bytes {
            if std::io::copy(&mut input.take(limit + 1), &mut output)? > limit {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "snapshot file exceeds the copy limit",
                ));
            }
        } else {
            std::io::copy(&mut input, &mut output)?;
        }
        output.sync_all()
    };
    copy().map_err(|error| {
        format!(
            "Could not copy {} into the library snapshot: {error}",
            relative.display()
        )
    })
}

fn validate_factory_archive(path: &Path) -> Result<(), String> {
    let file = crate::open_regular_file(path).map_err(|error| error.to_string())?;
    let bytes = crate::shared::file::read_bounded_file(
        file,
        crate::firmware::MAX_CONTAINER_BYTES as u64,
        "The Variax firmware archive exceeds the container size limit.",
    )
    .map_err(|error| format!("Could not read the Variax firmware archive: {error:?}"))?;
    crate::factory_reference::FactoryReference::parse(&bytes)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct ArchiveChoice {
    chosen_at: SystemTime,
    path: OsString,
}

pub(crate) mod os_path {
    use super::*;

    pub fn serialize<S: serde::Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        path.as_os_str().serialize(serializer)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<PathBuf, D::Error> {
        OsString::deserialize(deserializer).map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variax_library::{BackupIdentity, BackupSource};
    use line6_devices::backup::{BackupFolder, variax_preset_stem};
    use line6_devices::family::variax::{BANKS, Preset, identify};
    use line6_devices::gate::{GatePolicy, Operation};
    use line6_devices::session::{Link, Path as LinkPath, Quiet, Session};
    use std::time::{Duration, UNIX_EPOCH};

    struct IdentityOnly;

    impl GatePolicy for IdentityOnly {
        fn allows(&self, operation: Operation) -> bool {
            operation == Operation::VariaxIdentity
        }
    }

    struct FakeGuitar {
        sent: bool,
    }

    impl Link for FakeGuitar {
        fn path(&self) -> LinkPath {
            LinkPath::VariaxViaPodxt
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            assert_eq!(bytes, line6_devices::identity::REQUEST);
            assert!(!self.sent);
            self.sent = true;
            Ok(())
        }

        fn read(&mut self, _: Duration) -> Result<Option<Vec<u8>>, String> {
            assert!(self.sent);
            Ok(Some(crate::identity_stage::guitar_reply()))
        }

        fn elapsed(&self) -> Duration {
            Duration::ZERO
        }

        fn pause(&mut self, _: Duration) {}
    }

    fn capture(
        root: &Path,
        name: &str,
        complete: bool,
        omit_a_preset: bool,
        programs: bool,
    ) -> PathBuf {
        let mut folder = BackupFolder::create(root, name).unwrap();
        let mut link = FakeGuitar { sent: false };
        let mut log = Quiet;
        let mut session = Session::new(&mut link, &IdentityOnly, &mut log);
        let identified = identify(&mut session).unwrap();
        folder.file("identity.syx", &identified.reply).unwrap();
        for file in ["original-1.syx", "original-2.syx"] {
            folder.file(file, b"synthetic").unwrap();
        }
        for bank in 0..BANKS.len() {
            folder
                .file(&format!("bank-names/{bank:02}.syx"), b"synthetic")
                .unwrap();
        }
        for (index, preset) in Preset::all().enumerate() {
            if omit_a_preset && index == 0 {
                continue;
            }
            let stem = variax_preset_stem(preset);
            for block in [1, 2] {
                folder
                    .file(&format!("{stem}-{block}.syx"), b"synthetic")
                    .unwrap();
            }
            if programs {
                folder
                    .file(&format!("programs/{index:02}.bin"), b"synthetic")
                    .unwrap();
            }
        }
        folder.finish(complete).unwrap()
    }

    fn receipt(
        path: PathBuf,
        seconds: u64,
        source: BackupSource,
    ) -> Result<CompletedVariaxBackup, String> {
        CompletedVariaxBackup::verify(
            path,
            source,
            UNIX_EPOCH + Duration::from_secs(seconds),
            BackupIdentity {
                device: "Variax 300/600".into(),
                firmware: "3.10".into(),
                usb_path: "8-2.1".into(),
                product_id: 0x0007_0004,
            },
        )
    }

    #[test]
    fn accepted_offer_is_repeated_if_the_backup_folder_is_empty_deleted_or_damaged() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("app-data");
        let backups = dir.path().join("Documents/Rig Check/backup");
        let decided = || startup_backup_decided_in(&state, Some(&backups), "variax");
        remember_startup_backup_offer(&state, &[("variax", true)]).unwrap();

        let saved = capture(&backups, "variax-library", true, false, false);
        assert!(decided());
        assert!(!startup_backup_decided_in(&state, Some(&backups), "podxt"));

        fs::write(saved.join("MANIFEST.sha256"), "corrupt").unwrap();
        assert!(!decided());
        fs::remove_dir_all(&saved).unwrap();
        assert!(backups.is_dir());
        assert!(!decided());
        fs::remove_dir(&backups).unwrap();
        assert!(!decided());

        capture(&backups, "incomplete", false, false, false);
        let staged = capture(&backups, "staged", true, false, false);
        fs::rename(&staged, staged.with_extension("partial")).unwrap();
        capture(&backups, "missing-file", true, true, false);
        assert!(!decided());

        remember_startup_backup_offer(&state, &[("variax", false)]).unwrap();
        assert!(decided(), "a Skip after an earlier Back up is durable");
        assert!(!startup_backup_decided_in(&state, Some(&backups), "podxt"));
    }

    #[test]
    fn external_backup_counts_only_while_the_recorded_original_verifies() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("app-data");
        let backups = dir.path().join("Documents/Rig Check/backup");
        let preferences = LibraryPreferences::new(&state.join("editor-preferences.txt"));
        let saved = capture(dir.path(), "custom-backup", true, false, false);
        let decided = || startup_backup_decided_in(&state, Some(&backups), "variax");
        assert!(!decided());
        preferences
            .remember_backup(&receipt(saved.clone(), 1, BackupSource::DeviceCheck).unwrap())
            .unwrap();
        assert!(decided());

        fs::remove_dir_all(saved).unwrap();
        assert!(preferences.latest_variax_library().is_some());
        assert!(!decided(), "the app-data cache is not the user's backup");
    }

    #[test]
    fn legacy_cli_skip_remains_decided_without_any_backup() {
        let dir = tempfile::tempdir().unwrap();
        remember_startup_backup(dir.path(), "podxt", false).unwrap();
        assert!(startup_backup_decided_in(dir.path(), None, "podxt"));
        assert!(!startup_backup_decided_in(dir.path(), None, "variax"));
    }

    #[test]
    fn latest_backup_is_ordered_by_completion_and_round_trips_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("editor-preferences.txt");
        let preferences = LibraryPreferences::new(&settings);
        let first = receipt(
            capture(dir.path(), "first", true, false, false),
            1,
            BackupSource::DeviceCheck,
        )
        .unwrap();
        let newest = receipt(
            capture(dir.path(), "newest", true, false, true),
            2,
            BackupSource::FullBackup,
        )
        .unwrap();
        assert!(preferences.latest_variax_library().is_none());
        preferences.remember_backup(&newest).unwrap();
        preferences.remember_backup(&first).unwrap();
        assert_eq!(
            preferences
                .variax
                .records::<CompletedVariaxBackup>("backup")
                .count(),
            2
        );
        let saved = LibraryPreferences::new(&settings)
            .latest_variax_library()
            .unwrap();
        assert_eq!(saved.completed_at, newest.completed_at);
        assert_eq!(saved.source, newest.source);
        assert_eq!(saved.identity, newest.identity);
        assert_ne!(saved.folder(), newest.folder());
    }

    #[test]
    fn partial_and_unverified_backups_never_displace_a_verified_library() {
        let dir = tempfile::tempdir().unwrap();
        let preferences = LibraryPreferences::new(&dir.path().join("editor-preferences.txt"));
        let first = receipt(
            capture(dir.path(), "first", true, false, false),
            1,
            BackupSource::DeviceCheck,
        )
        .unwrap();
        preferences.remember_backup(&first).unwrap();
        for (name, complete, omit_a_preset) in [("partial", false, false), ("omitted", true, true)]
        {
            let path = capture(dir.path(), name, complete, omit_a_preset, false);
            assert!(receipt(path, 2, BackupSource::DeviceCheck).is_err());
        }
        assert!(
            receipt(
                capture(dir.path(), "missing-programs", true, false, false),
                2,
                BackupSource::FullBackup,
            )
            .is_err()
        );
        let newest = receipt(
            capture(dir.path(), "newest", true, false, false),
            3,
            BackupSource::DeviceCheck,
        )
        .unwrap();
        preferences.remember_backup(&newest).unwrap();
        let snapshot = preferences.latest_variax_library().unwrap();
        fs::remove_file(snapshot.folder().join("identity.syx")).unwrap();
        fs::remove_file(newest.folder().join("identity.syx")).unwrap();
        assert!(preferences.remember_backup(&newest).is_err());
        let fallback = preferences.latest_variax_library().unwrap();
        assert_eq!(fallback.completed_at, first.completed_at);
        assert_ne!(fallback.folder(), first.folder());
    }

    #[test]
    fn archive_choice_is_persisted_separately_and_unknown_firmware_keeps_the_previous_choice() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("editor-preferences.txt");
        let preferences = LibraryPreferences::new(&settings);
        let archive = dir.path().join("owner.vxf");
        let unknown = dir.path().join("unknown.vxf");
        assert!(preferences.factory_archive().is_none());
        fs::write(&archive, b"synthetic fixture accepted by test validator").unwrap();
        use crate::firmware::{
            VARIAX_300_600_PRODUCT_ID, VARIAX_300_600_VERSION,
            synthetic::{Spec, build},
        };
        let image = vec![0; 32];
        let unknown_bytes = build(&Spec::basic(
            VARIAX_300_600_PRODUCT_ID,
            VARIAX_300_600_VERSION,
            &image,
        ));
        fs::write(&unknown, unknown_bytes).unwrap();
        preferences
            .remember_archive_with(&archive, |input| {
                assert_eq!(input, archive);
                Ok(())
            })
            .unwrap();
        assert!(
            preferences
                .remember_factory_archive(&unknown)
                .unwrap_err()
                .contains("SHA-256")
        );
        let backup = receipt(
            capture(dir.path(), "backup", true, false, false),
            1,
            BackupSource::DeviceCheck,
        )
        .unwrap();
        preferences.remember_backup(&backup).unwrap();
        let reopened = LibraryPreferences::new(&settings);
        assert_eq!(reopened.factory_archive(), Some(archive));
        assert_eq!(
            reopened.latest_variax_library().unwrap().completed_at,
            backup.completed_at
        );
        assert_eq!(
            preferences
                .variax
                .records::<CompletedVariaxBackup>("backup")
                .count(),
            1
        );
        assert_eq!(
            preferences
                .variax
                .records::<ArchiveChoice>("archive")
                .count(),
            1
        );
    }

    #[test]
    fn snapshot_keeps_full_backup_bytes_after_the_original_is_moved() {
        let data = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let settings = data.path().join("editor-preferences.txt");
        let preferences = LibraryPreferences::new(&settings);
        let backup = receipt(
            capture(source.path(), "full", true, false, true),
            1,
            BackupSource::FullBackup,
        )
        .unwrap();
        let original_manifest = fs::read(backup.folder().join("MANIFEST.sha256")).unwrap();
        preferences.remember_backup(&backup).unwrap();
        preferences.remember_backup(&backup).unwrap();
        let snapshots: Vec<CompletedVariaxBackup> = preferences.variax.records("backup").collect();
        assert_eq!(snapshots.len(), 2);
        assert_ne!(snapshots[0].folder(), snapshots[1].folder());
        assert!(backup.verify_again());
        assert_eq!(
            fs::read(backup.folder().join("MANIFEST.sha256")).unwrap(),
            original_manifest
        );

        fs::rename(backup.folder(), source.path().join("moved")).unwrap();
        let saved = LibraryPreferences::new(&settings)
            .latest_variax_library()
            .unwrap();
        assert!(saved.folder().starts_with(data.path()));
        assert_eq!(
            saved.manifest_verified_files(),
            backup.manifest_verified_files()
        );
        assert_eq!(
            fs::read(saved.folder().join("MANIFEST.sha256")).unwrap(),
            original_manifest
        );
        assert_eq!(
            fs::read(saved.folder().join("identity.syx")).unwrap(),
            crate::identity_stage::guitar_reply()
        );
        for program in 0..60 {
            assert_eq!(
                fs::read(saved.folder().join(format!("programs/{program:02}.bin"))).unwrap(),
                b"synthetic"
            );
        }
    }

    #[test]
    fn snapshot_failure_does_not_publish_a_startup_receipt() {
        let dir = tempfile::tempdir().unwrap();
        let preferences = LibraryPreferences::new(&dir.path().join("editor-preferences.txt"));
        let backup = receipt(
            capture(dir.path(), "backup", true, false, false),
            1,
            BackupSource::DeviceCheck,
        )
        .unwrap();
        fs::create_dir_all(&preferences.variax.directory).unwrap();
        fs::write(
            preferences.variax.directory.join("snapshots"),
            b"blocks the snapshot directory",
        )
        .unwrap();

        assert!(preferences.remember_backup(&backup).is_err());
        assert_eq!(
            preferences
                .variax
                .records::<CompletedVariaxBackup>("backup")
                .count(),
            0
        );
        assert!(preferences.latest_variax_library().is_none());
        assert!(backup.verify_again());
    }
}
