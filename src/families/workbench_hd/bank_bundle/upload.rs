//! Workbench HD Upload All and Upload Selected ordering with a supplied transport.

use std::path::{Path, PathBuf};

use line6_devices::family::workbench_hd::PresetSlot;

use super::{
    BackupLabel, LocalCalendar, Wb2Bundle, Wb2PresetRecord, dated_backup_basename, host_calendar,
};

pub struct UploadPreset<'a> {
    pub slot: PresetSlot,
    pub record: &'a Wb2PresetRecord<'a>,
}

pub enum Upload<'a> {
    /// The current user library. The backup and commit use this same snapshot.
    All(&'a Wb2Bundle<'a>),
    Selected(&'a [UploadPreset<'a>]),
}

/// An already admitted upload transport. Admission and the wire store are
/// responsibilities of the caller's adapter.
pub trait UploadTransport {
    fn commit_presets(&mut self, presets: &[UploadPreset<'_>]) -> Result<(), String>;
    fn checked_release(self) -> Result<(), String>;
}

#[must_use]
pub struct UploadOutcome {
    /// Present for Upload All, even when the backup attempt failed.
    pub backup: Option<Result<PathBuf, String>>,
    pub commit: Result<(), String>,
    /// An upload is fully successful only if both commit and release succeed.
    pub release: Result<(), String>,
}

/// Apply the original upload order with one host-local clock snapshot for Upload All.
pub fn upload_presets(
    upload: Upload<'_>,
    backup_dir: &Path,
    transport: impl UploadTransport,
) -> UploadOutcome {
    upload_presets_with_calendar(upload, backup_dir, host_calendar::now, transport)
}

/// Apply the same upload workflow with a supplied calendar source. Upload All
/// calls it once just before attempting the backup. An ordinary backup error
/// is reported separately and the commit still runs.
pub fn upload_presets_with_calendar(
    upload: Upload<'_>,
    backup_dir: &Path,
    local_calendar: impl FnOnce() -> Result<LocalCalendar, String>,
    mut transport: impl UploadTransport,
) -> UploadOutcome {
    let (backup, commit) = match upload {
        Upload::All(bundle) => {
            let backup = local_calendar().and_then(|calendar| {
                let basename = dated_backup_basename(calendar, BackupLabel::User)?;
                let path = backup_dir.join(basename);
                bundle.save_new(&path)?;
                Ok(path)
            });
            let presets: Vec<_> = bundle
                .banks()
                .iter()
                .enumerate()
                .flat_map(|(bank, contents)| {
                    contents
                        .presets()
                        .iter()
                        .enumerate()
                        .map(move |(slot, record)| UploadPreset {
                            slot: PresetSlot::new(bank, slot).expect("valid bundle position"),
                            record,
                        })
                })
                .collect();
            (Some(backup), transport.commit_presets(&presets))
        }
        Upload::Selected(presets) => (None, transport.commit_presets(presets)),
    };
    UploadOutcome {
        backup,
        commit,
        release: transport.checked_release(),
    }
}
