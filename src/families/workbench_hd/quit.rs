//! Offline persistence for the two Workbench HD session files.

use std::{
    fmt, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    session_log::{Control, Disposition, Operation, ShellAction, ShellInput, UiAction},
    shared::{document, file::open_candidate},
};

use super::{bank_bundle::Wb2Bundle, preview::FILE_BYTES_CEILING, tuning::UserTuningCollection};

pub const BASELINE: &str = "LastGuitarPresets.bun";
pub const TUNINGS: &str = "AltTunings.dat";

#[derive(Clone, Copy)]
pub enum Decision {
    Save,
    Decline,
}

impl Decision {
    pub fn action(self) -> ShellAction {
        match self {
            Self::Save => ShellAction::SaveWb2QuitFiles,
            Self::Decline => ShellAction::DeclineWb2QuitFiles,
        }
    }
}

pub struct SessionFiles {
    directory: PathBuf,
    baseline: Result<Option<Vec<u8>>, String>,
    tunings: Result<Option<Vec<u8>>, String>,
    user_tunings: Arc<Mutex<UserTuningCollection>>,
    hd_active: AtomicBool,
}

impl SessionFiles {
    /// Capture only the validated cached library and existing user collection.
    /// The factory preview and file-backed tab drafts have separate lifetimes.
    pub fn load(source_root: &Path, data_root: &Path) -> Self {
        let source = source_root.join("workbench-hd");
        let tunings = read(&source.join(TUNINGS), |bytes| {
            UserTuningCollection::parse(bytes).map(drop)
        });
        let collection = tunings
            .as_ref()
            .ok()
            .and_then(|bytes| bytes.as_ref())
            .and_then(|bytes| UserTuningCollection::parse(bytes).ok())
            .unwrap_or_default();
        Self {
            directory: data_root.join("workbench-hd"),
            baseline: read(&source.join(BASELINE), |bytes| {
                Wb2Bundle::parse(bytes).map(drop)
            }),
            tunings,
            user_tunings: Arc::new(Mutex::new(collection)),
            hd_active: AtomicBool::new(false),
        }
    }

    pub fn user_tunings(&self) -> Arc<Mutex<UserTuningCollection>> {
        Arc::clone(&self.user_tunings)
    }

    pub fn activate_hd(&self) {
        self.hd_active.store(true, Ordering::Relaxed);
    }

    pub fn has_input(&self) -> bool {
        !matches!(self.baseline, Ok(None))
            || !matches!(self.tunings, Ok(None))
            || self.hd_active.load(Ordering::Relaxed)
            || self.user_tunings.lock().is_ok_and(|user| user.modified)
    }

    pub fn has_available(&self) -> bool {
        matches!(self.baseline, Ok(Some(_)))
            || matches!(self.tunings, Ok(Some(_)))
            || self.hd_active.load(Ordering::Relaxed)
            || self.user_tunings.lock().is_ok_and(|user| user.modified)
    }

    /// Consume the session snapshot so a quit decision cannot replay a write.
    pub fn resolve(
        self,
        decision: Decision,
        operation: &Operation,
        input: ShellInput,
    ) -> [FileOutcome; 2] {
        let active = self.hd_active.load(Ordering::Relaxed)
            || self.user_tunings.lock().is_ok_and(|user| user.modified);
        let results = match decision {
            Decision::Decline => [
                declined(BASELINE, self.baseline),
                declined(
                    TUNINGS,
                    match self.tunings {
                        Ok(None) if active => Ok(Some(Vec::new())),
                        source => source,
                    },
                ),
            ],
            Decision::Save => self.publish(|path, bytes| {
                if path.file_name().is_some_and(|name| name == TUNINGS) {
                    save_tunings(path, bytes)
                } else {
                    document::save_new(path, bytes)
                }
            }),
        };
        let disposition = match decision {
            Decision::Decline => Disposition::Cancelled,
            Decision::Save if results.iter().any(FileOutcome::failed) => Disposition::Failed,
            Decision::Save
                if results
                    .iter()
                    .any(|file| matches!(file.result, Outcome::Saved)) =>
            {
                Disposition::Applied
            }
            Decision::Save => Disposition::NoOp,
        };
        operation.ui(
            Control::ShellCommand,
            UiAction::ShellCommand {
                id: decision.action(),
                input,
            },
            disposition,
        );
        operation.finished(disposition != Disposition::Failed);
        results
    }

    fn publish(self, mut save: impl FnMut(&Path, &[u8]) -> Result<(), String>) -> [FileOutcome; 2] {
        let modified = self.user_tunings.lock().is_ok_and(|user| user.modified);
        let tunings = match self.tunings {
            Ok(None) if modified || self.hd_active.load(Ordering::Relaxed) => Ok(Some(Vec::new())),
            source => source,
        };
        [
            publish(BASELINE, self.baseline, |bytes| {
                save(&self.directory.join(BASELINE), bytes)
            }),
            publish(TUNINGS, tunings, |_bytes| {
                let encoded = self
                    .user_tunings
                    .lock()
                    .map_err(|_| "tuning collection is unavailable")?
                    .to_bytes()?;
                save(&self.directory.join(TUNINGS), &encoded)
            }),
        ]
    }
}

fn save_tunings(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("missing tuning data directory")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => document::save_new(path, bytes),
        Err(error) => Err(error.to_string()),
        Ok(metadata) if metadata.is_file() => {
            let original = open_candidate(path, FILE_BYTES_CEILING)?;
            let backup = parent.join("AltTunings.dat.original");
            match fs::symlink_metadata(&backup) {
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    document::save_new(&backup, &original)?;
                }
                Ok(metadata) if metadata.is_file() => {}
                Ok(_) => return Err("tuning original backup is not a regular file".into()),
                Err(error) => return Err(error.to_string()),
            }
            document::replace_checked(path, &original, bytes, metadata.permissions())
        }
        Ok(_) => Err("tuning destination is not a regular file".into()),
    }
}

fn read(
    path: &Path,
    validate: impl FnOnce(&[u8]) -> Result<(), String>,
) -> Result<Option<Vec<u8>>, String> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        _ => {
            let bytes = open_candidate(path, FILE_BYTES_CEILING)?;
            validate(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
            Ok(Some(bytes))
        }
    }
}

fn declined(name: &'static str, source: Result<Option<Vec<u8>>, String>) -> FileOutcome {
    let result = match source {
        Ok(Some(_)) => Outcome::Declined,
        Ok(None) => Outcome::Missing,
        Err(error) => Outcome::Invalid(error),
    };
    FileOutcome { name, result }
}

fn publish(
    name: &'static str,
    source: Result<Option<Vec<u8>>, String>,
    save: impl FnOnce(&[u8]) -> Result<(), String>,
) -> FileOutcome {
    let result = match source {
        Ok(None) => Outcome::Missing,
        Err(error) => Outcome::Invalid(error),
        Ok(Some(bytes)) => match save(&bytes) {
            Ok(()) => Outcome::Saved,
            Err(error) => Outcome::Failed(error),
        },
    };
    FileOutcome { name, result }
}

#[derive(Debug)]
pub struct FileOutcome {
    name: &'static str,
    result: Outcome,
}

#[derive(Debug)]
enum Outcome {
    Missing,
    Invalid(String),
    Declined,
    Saved,
    Failed(String),
}

impl FileOutcome {
    pub fn failed(&self) -> bool {
        matches!(self.result, Outcome::Invalid(_) | Outcome::Failed(_))
    }
}

impl fmt::Display for FileOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} — ", self.name)?;
        match &self.result {
            Outcome::Missing => f.write_str("Skipped (no session source)"),
            Outcome::Invalid(error) => write!(f, "Skipped (invalid session source: {error})"),
            Outcome::Declined => f.write_str("Skipped (declined)"),
            Outcome::Saved => f.write_str("Saved"),
            Outcome::Failed(error) => write!(f, "Save failed: {error}"),
        }
    }
}

#[cfg(test)]
mod tests;
