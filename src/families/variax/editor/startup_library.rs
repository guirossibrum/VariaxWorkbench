use super::diagnostics::{self, Command, Disposition};
use super::{
    EditorDefaults, EditorDocument, EditorServices, FileFilter, GuitarPending, OpenDestination,
    Path, PathBuf, PickRequest, VariaxEditor, egui, tabs,
};
#[cfg(test)]
use super::{FAMILY, ProductFamily};
use crate::editor::detection::DeviceKey;
use line6_devices::backup::utc;
#[cfg(test)]
use line6_devices::family::variax::BANKS;
#[cfg(test)]
use std::fs;
#[cfg(all(feature = "usb", test))]
use std::io::Write;
#[cfg(test)]
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use variax_workbench::{
    bundle::{BackupBundle, BundleFile},
    factory_reference::FactoryReference,
    firmware::MAX_CONTAINER_BYTES,
    variax_library::{
        BackupSource, CompletedVariaxBackup, LibraryPreferences, open_verified_backup,
    },
};

// Compile the consumer checkpoint only for headless tests until the shared
// cache can supply reviewed publication receipts.
#[cfg(test)]
mod startup_cache;

pub(super) enum LibraryOrigin {
    #[cfg(test)]
    Download(SystemTime),
    // The detection key identifies a live attachment within this process.
    // Saving the bundle preserves its historical source and time only.
    #[cfg(feature = "usb")]
    AttachedDownload(SystemTime, DeviceKey),
    Backup(BackupSource, SystemTime),
    #[cfg(test)]
    Cached(
        BackupSource,
        SystemTime,
        line6_devices::family::variax::backup::SnapshotCoverage,
    ),
    Factory,
}

impl LibraryOrigin {
    pub(super) fn is_guitar_library(&self) -> bool {
        !matches!(self, Self::Factory)
    }

    #[cfg(feature = "usb")]
    fn belongs_to(&self, attachment: Option<&DeviceKey>) -> bool {
        matches!(self, Self::AttachedDownload(_, key) if Some(key) == attachment)
    }

    fn label(&self, attachment: Option<&DeviceKey>) -> String {
        let (source, completed_at) = match self {
            #[cfg(test)]
            Self::Download(time) => ("Saved guitar download", time),
            #[cfg(feature = "usb")]
            Self::AttachedDownload(time, _) if self.belongs_to(attachment) => {
                let date = library_date(*time);
                return format!("Downloaded on this connection · {date}");
            }
            #[cfg(feature = "usb")]
            Self::AttachedDownload(time, _) => ("Earlier guitar download", time),
            Self::Backup(source, time) => (backup_source_label(*source), time),
            #[cfg(test)]
            Self::Cached(source, time, coverage) => {
                use line6_devices::family::variax::backup::SnapshotCoverage;
                let source = backup_source_label(*source);
                let coverage = match coverage {
                    SnapshotCoverage::Metadata => "Settings only",
                    SnapshotCoverage::FullPrograms => "Full program capture",
                };
                let date = library_date(*time);
                return format!(
                    "Cached {source} · {date} · {coverage}{}",
                    historical_provenance(attachment)
                );
            }
            Self::Factory => {
                return "Factory presets from your Variax 3.10 firmware archive".into();
            }
        };
        let date = library_date(*completed_at);
        format!("{source} · {date}{}", historical_provenance(attachment))
    }
}

fn backup_source_label(source: BackupSource) -> &'static str {
    match source {
        BackupSource::DeviceCheck => "Device check backup",
        BackupSource::FullBackup => "Full Variax backup",
        BackupSource::ImportedBackup => "Imported backup",
    }
}

fn historical_provenance(attachment: Option<&DeviceKey>) -> &'static str {
    if attachment.is_some() {
        " · Source guitar unverified for this connection"
    } else {
        ""
    }
}

fn library_date(completed_at: SystemTime) -> String {
    completed_at
        .duration_since(UNIX_EPOCH)
        .map_or_else(|_| "before 1970 UTC".into(), |time| utc(time.as_secs()).1)
}

#[cfg(all(feature = "usb", test))]
fn snapshots(preferences: &Path) -> PathBuf {
    preferences
        .with_file_name("variax-library-snapshots")
        .join("backups")
}

#[cfg(all(feature = "usb", test))]
pub(super) fn save_download(
    preferences: &Path,
    document: &EditorDocument,
    time: SystemTime,
) -> Result<(), String> {
    let elapsed = time.duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?;
    let directory = snapshots(preferences);
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".reading-")
        .tempfile_in(&directory)
        .map_err(|e| e.to_string())?;
    temporary
        .write_all(document.as_bytes())
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    let suffix = temporary
        .path()
        .file_name()
        .expect("temporary filename")
        .to_string_lossy();
    let destination = directory.join(format!(
        "download-{}-{}-{suffix}.vwb",
        elapsed.as_secs(),
        elapsed.subsec_nanos()
    ));
    temporary
        .persist_noclobber(destination)
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

fn latest_library(preferences: &Path) -> Result<Option<(BundleFile, LibraryOrigin)>, String> {
    let Some(backup) = LibraryPreferences::new(preferences).latest_variax_library() else {
        return Ok(None);
    };
    let bundle = BackupBundle::load(backup.folder())
        .map_err(|error| format!("Could not load the saved Variax backup: {error}"))?;
    Ok(Some((
        bundle.into_bundle(),
        LibraryOrigin::Backup(backup.source, backup.completed_at),
    )))
}

pub(super) fn factory_bundle(path: &Path) -> Result<BundleFile, String> {
    let bytes = factory_archive_bytes(path)?;
    factory_bundle_from_bytes(&bytes)
}

pub(super) fn factory_archive_bytes(path: &Path) -> Result<Vec<u8>, String> {
    tabs::open_candidate(path, MAX_CONTAINER_BYTES as u64)
}

pub(super) fn factory_bundle_from_bytes(bytes: &[u8]) -> Result<BundleFile, String> {
    let reference = FactoryReference::parse(bytes)
        .map_err(|error| format!("Could not open Variax factory presets: {error}"))?;
    BundleFile::from_variax_factory(&reference)
}

pub(super) struct LibraryImport {
    bundle: BundleFile,
    receipt: CompletedVariaxBackup,
}

impl LibraryImport {
    fn load(folder: &Path) -> Result<Self, String> {
        let (receipt, backup) = open_verified_backup(folder)?;
        Ok(Self {
            bundle: backup.into_bundle(),
            receipt,
        })
    }
}

impl VariaxEditor {
    #[cfg(feature = "usb")]
    pub(super) fn has_current_guitar_library(&self) -> bool {
        self.library_origin
            .as_ref()
            .is_some_and(|origin| origin.belongs_to(self.connected_library_attachment()))
    }

    #[cfg(feature = "usb")]
    pub(super) fn has_historical_guitar_library(&self) -> bool {
        self.library_origin
            .as_ref()
            .is_some_and(LibraryOrigin::is_guitar_library)
            && !self.has_current_guitar_library()
    }

    pub(super) fn library_label(&self) -> Option<String> {
        #[cfg(feature = "usb")]
        let attachment = self.connected_library_attachment();
        #[cfg(not(feature = "usb"))]
        let attachment = None;
        self.library_origin
            .as_ref()
            .map(|origin| origin.label(attachment))
    }

    pub(super) fn load_initial_library(&mut self, defaults: &EditorDefaults) {
        #[cfg(test)]
        if defaults.preferences.is_none() {
            self.open_example();
            return;
        }
        let Some(preferences) = defaults.preferences.as_deref() else {
            return;
        };
        self.load_startup_choices(preferences, factory_bundle);
    }

    fn load_startup_choices(
        &mut self,
        preferences: &Path,
        load_factory: impl FnOnce(&Path) -> Result<BundleFile, String>,
    ) {
        match latest_library(preferences) {
            Ok(Some((bundle, origin))) => {
                if let Err(error) = self.adopt_startup_library(bundle, origin) {
                    self.error = Some(error);
                }
                return;
            }
            Ok(None) => {}
            Err(error) => self.error = Some(error),
        }
        if let Some(archive) = LibraryPreferences::new(preferences).factory_archive() {
            let result = load_factory(&archive)
                .and_then(|bundle| self.adopt_startup_library(bundle, LibraryOrigin::Factory));
            if let Err(error) = result {
                self.error = Some(error);
            }
        }
    }

    pub(super) fn adopt_startup_library(
        &mut self,
        bundle: BundleFile,
        origin: LibraryOrigin,
    ) -> Result<(), String> {
        let source = PathBuf::from(match origin {
            LibraryOrigin::Factory => "Variax factory library",
            _ => "Downloaded Variax library",
        });
        let document = EditorDocument::from_bundle(bundle, source)?;
        self.adopt_document(document, None);
        self.library_origin = Some(origin);
        self.status.clear();
        Ok(())
    }

    pub(super) fn choose_library_backup(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        if self.preferences_path.is_some()
            && diagnostics::request_picker(
                services,
                ctx,
                PickRequest::Folder,
                Command::OpenLibraryBackup,
                |editor, path, _| {
                    editor.opening_file = false;
                    let Some(path) = path else {
                        return Disposition::Cancelled;
                    };
                    match LibraryImport::load(&path) {
                        Ok(import) => {
                            editor.library_import = Some(import);
                            if editor.dirty() {
                                editor.pend(GuitarPending::Open(OpenDestination::Backup));
                                Disposition::Accepted
                            } else {
                                editor.adopt_imported_library()
                            }
                        }
                        Err(error) => {
                            editor.error =
                                Some(format!("Could not open the Variax library backup: {error}"));
                            Disposition::Failed
                        }
                    }
                },
            )
        {
            self.opening_file = true;
        }
    }

    pub(super) fn adopt_imported_library(&mut self) -> Disposition {
        let Some(import) = self.library_import.take() else {
            return Disposition::Blocked;
        };
        let Some(preferences) = self.preferences_path.as_deref() else {
            return Disposition::Blocked;
        };
        let origin = LibraryOrigin::Backup(import.receipt.source, import.receipt.completed_at);
        let result = LibraryPreferences::new(preferences)
            .remember_backup(&import.receipt)
            .and_then(|()| self.adopt_startup_library(import.bundle, origin));
        let outcome = match result {
            Ok(()) => {
                #[cfg(feature = "usb")]
                {
                    self.device_sync.imported_backup = Some(import.receipt.folder().to_owned());
                }
                Disposition::Applied
            }
            Err(error) => {
                self.error = Some(format!(
                    "Could not remember the Variax library backup: {error}"
                ));
                Disposition::Failed
            }
        };
        diagnostics::command_result(Command::OpenLibraryBackup, outcome);
        outcome
    }

    pub(super) fn choose_factory_archive(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        let Some(preferences) = self.preferences_path.clone() else {
            return;
        };
        let request = PickRequest::OpenEditorFile(vec![FileFilter {
            name: "Variax firmware archive",
            extensions: &["vxf"],
        }]);
        diagnostics::request_picker(
            services,
            ctx,
            request,
            Command::OpenFactoryArchive,
            move |editor, path, _| {
                let Some(path) = path else {
                    return Disposition::Cancelled;
                };
                match LibraryPreferences::new(&preferences).remember_factory_archive(&path) {
                    Ok(()) if editor.document.is_none() => {
                        editor.load_startup_choices(&preferences, factory_bundle);
                    }
                    Ok(()) => {
                        editor.error = None;
                        editor.status = "Remembered the Variax factory archive.".into();
                    }
                    Err(error) => {
                        editor.error = Some(format!(
                            "Could not use the Variax firmware archive: {error}"
                        ))
                    }
                }
                diagnostics::applied_or_failed(editor.error.is_none())
            },
        );
    }
}

#[cfg(test)]
use super::new_files::synthetic_backup;

#[cfg(test)]
pub(super) fn record_unchecked_archive(preferences: &Path, archive: &Path) {
    let choices = preferences.with_file_name("variax-library-preferences");
    fs::create_dir_all(&choices).unwrap();
    let record = serde_json::json!({
        "chosen_at": UNIX_EPOCH + Duration::from_secs(42),
        "path": archive.as_os_str(),
    });
    fs::write(
        choices.join("archive-test.json"),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{FakeDialogs, tests::app};

    pub(super) fn defaults(directory: &Path) -> EditorDefaults {
        EditorDefaults {
            artwork: directory.join("artwork"),
            preferences: Some(directory.join("editor-preferences.txt")),
            startup_panel: None,
        }
    }

    #[test]
    fn empty_startup_has_no_example_library() {
        let directory = tempfile::tempdir().unwrap();
        let defaults = defaults(directory.path());
        let editor = FAMILY
            .open(&defaults, crate::editor::TabSource::New)
            .unwrap();
        let editor = (&*editor as &dyn std::any::Any)
            .downcast_ref::<VariaxEditor>()
            .unwrap();
        assert!(!editor.has_document());
        assert!(editor.library_origin.is_none());
        assert!(editor.source_path.is_none());
    }

    #[test]
    fn firmware_only_startup_uses_the_remembered_choice_and_leaves_it_read_only() {
        let directory = tempfile::tempdir().unwrap();
        let defaults = defaults(directory.path());
        let preferences = defaults.preferences.as_deref().unwrap();
        let archive = directory.path().join("firmware.vxf");
        fs::write(&archive, b"mock fingerprinted archive").unwrap();
        record_unchecked_archive(preferences, &archive);
        let mut editor = VariaxEditor::new(&defaults);
        editor.load_startup_choices(preferences, |chosen| {
            assert_eq!(chosen, archive);
            BundleFile::new_default_bundle()
        });
        assert!(matches!(
            editor.library_origin,
            Some(LibraryOrigin::Factory)
        ));
        assert_eq!(editor.document.as_ref().unwrap().banks().unwrap().len(), 12);
        assert!(!editor.dirty());
        assert!(editor.source_path.is_none());
        assert_eq!(fs::read(&archive).unwrap(), b"mock fingerprinted archive");
    }

    #[test]
    fn unknown_firmware_is_refused_at_pick_and_at_startup() {
        let (ctx, mut app) = app();
        let directory = tempfile::tempdir().unwrap();
        let defaults = defaults(directory.path());
        let preferences = defaults.preferences.as_deref().unwrap();
        let archive = directory.path().join("unknown.vxf");
        fs::write(&archive, b"unknown inputs").unwrap();
        *app.variax_mut() = VariaxEditor::new(&defaults);
        app.dialogs = Box::new(FakeDialogs {
            open: [Some(archive.clone())].into(),
            ..Default::default()
        });
        app.test_action(|editor: &mut VariaxEditor, services| {
            editor.choose_factory_archive(&ctx, services)
        });
        app.poll_picker(&ctx);
        assert!(!app.variax().has_document());
        assert!(
            app.variax()
                .error
                .as_deref()
                .unwrap()
                .contains("Could not use")
        );
        assert!(
            LibraryPreferences::new(preferences)
                .factory_archive()
                .is_none()
        );

        record_unchecked_archive(preferences, &archive);
        app.variax_mut().load_initial_library(&defaults);
        assert!(!app.variax().has_document());
        assert!(
            app.variax()
                .error
                .as_deref()
                .unwrap()
                .contains("Could not open Variax factory presets")
        );
        assert_eq!(fs::read(&archive).unwrap(), b"unknown inputs");
    }

    #[cfg(feature = "usb")]
    #[test]
    fn imported_backup_is_verified_read_only_and_reopens_as_a_download() {
        let (ctx, mut app) = app();
        let directory = tempfile::tempdir().unwrap();
        let defaults = defaults(directory.path());
        let preferences = defaults.preferences.as_deref().unwrap();
        let names = std::array::from_fn::<_, 12, _>(|bank| (bank, BANKS[bank]));
        let bad = synthetic_backup::make_backup_with_names(
            directory.path(),
            "wrong-identity",
            60,
            1,
            &names,
        );
        let folder = synthetic_backup::make_backup_with_names(
            directory.path(),
            "legacy-capture",
            60,
            4,
            &names,
        );
        let before = synthetic_backup::snapshot(&folder);
        *app.variax_mut() = VariaxEditor::new(&defaults);
        app.dialogs = Box::new(FakeDialogs {
            folder: [Some(bad), Some(folder.clone())].into(),
            ..Default::default()
        });
        let choose = |app: &mut crate::editor::Workbench| {
            app.test_action(|editor: &mut VariaxEditor, services| {
                editor.choose_library_backup(&ctx, services)
            });
            app.poll_picker(&ctx);
        };
        choose(&mut app);
        assert!(
            app.variax()
                .error
                .as_deref()
                .unwrap()
                .contains("backup identity")
        );
        assert!(!app.variax().has_document());
        assert!(
            LibraryPreferences::new(preferences)
                .latest_variax_library()
                .is_none()
        );

        let capture = diagnostics::TestCapture::open();
        let test_log = capture.activate();
        app.variax_mut().open_example();
        app.variax_mut()
            .change(|preset| preset.rename("Private draft"));
        choose(&mut app);
        assert!(app.has_prompt());
        crate::editor::tests::click_prompt(&ctx, &mut app, "discard");
        drop(test_log);
        let (text, records) = capture.finish();
        assert!(!text.contains("Private draft") && !text.contains("legacy-capture"));
        let import = records
            .iter()
            .find(|r| {
                r["action"]["id"] == "command_result"
                    && r["action"]["command"] == "open_library_backup"
            })
            .unwrap();
        assert_eq!(import["disposition"], "applied");
        for (id, disposition) in [
            ("picker_admission", "accepted"),
            ("picker_result", "accepted"),
            ("decision", "accepted"),
        ] {
            assert!(records.iter().any(|r| r["operation"] == import["operation"]
                && r["action"]["id"] == id
                && r["disposition"] == disposition));
        }
        assert!(!app.variax().dirty());
        assert!(app.variax().source_path.is_none());
        assert!(matches!(
            app.variax().library_origin,
            Some(LibraryOrigin::Backup(BackupSource::ImportedBackup, _))
        ));
        let receipt = LibraryPreferences::new(preferences)
            .latest_variax_library()
            .unwrap();
        assert_ne!(receipt.folder(), folder.canonicalize().unwrap());
        assert!(receipt.folder().starts_with(directory.path()));
        for (path, bytes) in &before {
            let relative = path.strip_prefix(&folder).unwrap();
            assert_eq!(
                fs::read(receipt.folder().join(relative)).unwrap(),
                *bytes,
                "{relative:?}"
            );
        }
        assert_eq!(receipt.identity.firmware, "3.10");
        assert_eq!(receipt.identity.product_id, 0x0007_0004);
        assert_eq!(receipt.source, BackupSource::ImportedBackup);
        super::super::refresh::tests::attach(app.variax_mut());
        let label = app.variax().library_label().unwrap();
        assert!(label.starts_with("Imported backup · "));
        assert!(label.ends_with("Source guitar unverified for this connection"));
        assert!(app.variax().has_historical_guitar_library());
        assert!(
            !app.variax()
                .sync_ready(super::super::device_sync::Action::ReadUnmodified)
        );
        let mut reopened = VariaxEditor::new(&defaults);
        reopened.load_initial_library(&defaults);
        assert_eq!(
            reopened.document.as_ref().unwrap().as_bytes(),
            app.variax().document.as_ref().unwrap().as_bytes()
        );
        assert_eq!(synthetic_backup::snapshot(&folder), before);

        let identity = folder.join("identity.syx");
        fs::remove_file(&identity).unwrap();
        fs::write(&identity, b"changed after making the manifest").unwrap();
        assert!(
            CompletedVariaxBackup::import(&folder)
                .unwrap_err()
                .contains("MANIFEST.sha256")
        );
        assert_eq!(
            LibraryPreferences::new(preferences).latest_variax_library(),
            Some(receipt)
        );
    }

    #[cfg(feature = "usb")]
    #[test]
    fn prior_download_snapshots_are_retained_and_explicit_backups_remain_available() {
        use line6_devices::backup::verified_manifest_entries;
        use variax_workbench::variax_library::{BackupIdentity, CompletedVariaxBackup};

        let directory = tempfile::tempdir().unwrap();
        let defaults = defaults(directory.path());
        let preferences = defaults.preferences.as_deref().unwrap();
        let older = UNIX_EPOCH + Duration::from_secs(10);
        let backup_time = UNIX_EPOCH + Duration::from_secs(20);
        let newer = UNIX_EPOCH + Duration::from_secs(30);
        let mut snapshot = EditorDocument::from_bundle(
            BundleFile::new_default_bundle().unwrap(),
            Default::default(),
        )
        .unwrap();
        snapshot
            .apply(|preset| preset.rename("Older download"))
            .unwrap();
        save_download(preferences, &snapshot, older).unwrap();
        let names = std::array::from_fn::<_, 12, _>(|bank| (bank, BANKS[bank]));
        let folder = synthetic_backup::make_backup_with_names(
            directory.path(),
            "device-check",
            60,
            4,
            &names,
        );
        let before = synthetic_backup::snapshot(&folder);
        let receipt = serde_json::from_value::<CompletedVariaxBackup>(serde_json::json!({
            "folder": folder.as_os_str(),
            "source": BackupSource::DeviceCheck,
            "completed_at": backup_time,
            "identity": BackupIdentity {
                device: "Synthetic Variax".into(), firmware: "3.10".into(),
                usb_path: "8-2.1".into(), product_id: 0x0007_0004,
            },
            "manifest_verified_files": verified_manifest_entries(&folder).unwrap().len(),
        }))
        .unwrap();
        LibraryPreferences::new(preferences)
            .remember_backup(&receipt)
            .unwrap();
        let mut editor = VariaxEditor::new(&defaults);
        editor.load_initial_library(&defaults);
        assert!(
            matches!(editor.library_origin, Some(LibraryOrigin::Backup(BackupSource::DeviceCheck, time)) if time == backup_time)
        );
        assert_eq!(editor.document.as_ref().unwrap().preset().name(), "Twin");
        use crate::editor::FamilyTab;
        let matching_port = super::super::refresh::tests::verified_tab();
        editor.observe_device(Some(&matching_port));
        assert_eq!(
            editor.library_label().unwrap(),
            "Device check backup · 1970-01-01 00:00:20 UTC · Source guitar unverified for this connection"
        );
        editor.observe_device(None);

        snapshot
            .apply(|preset| preset.rename("Newer download"))
            .unwrap();
        save_download(preferences, &snapshot, newer).unwrap();
        fs::write(
            snapshots(preferences).join("download-40-0-broken.vwb"),
            b"incomplete",
        )
        .unwrap();
        let archive = directory.path().join("should-not-parse.vxf");
        fs::write(&archive, b"placeholder").unwrap();
        record_unchecked_archive(preferences, &archive);
        editor.load_startup_choices(preferences, |_| {
            panic!("the verified backup remains available")
        });
        assert!(
            matches!(editor.library_origin, Some(LibraryOrigin::Backup(BackupSource::DeviceCheck, time)) if time == backup_time)
        );
        assert_eq!(editor.document.as_ref().unwrap().preset().name(), "Twin");
        assert_eq!(
            editor.library_label().unwrap(),
            "Device check backup · 1970-01-01 00:00:20 UTC"
        );
        assert_eq!(fs::read_dir(snapshots(preferences)).unwrap().count(), 3);
        assert_eq!(synthetic_backup::snapshot(&folder), before);
    }
}
