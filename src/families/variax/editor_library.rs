use crate::{
    bundle::BundleFile,
    document::save_new,
    hardware_gates::{Gate, is_locked, run_if_unlocked},
    preset::PresetFile,
    variax_live_buffer::{PreparedSend, prepare_send},
    variax_preferences,
};
use line6_devices::{
    family::variax::{
        Preset,
        editor_library::{self, Playback, Task},
        procedures,
    },
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};
use std::path::{Path, PathBuf};

// Switch path: Variax Workbench Refresh playback
// L6PatchManager.RefreshBundle selects a name match only on the bank-boundary
// stop path. On completion L6EditorApp.RecallPatchAfterRefresh uploads the buffer.
const REFRESH_PLAYBACK_LOCKED: bool = false;
// Switch path: Variax Save Backup Bundle
// #460: BackupDeviceTask.DoTask saves the bundle before post-task playback.
const BACKUP_BUNDLE_LOCKED: bool = false;

#[derive(Clone, Copy)]
pub enum Action {
    Refresh,
    SaveBackupBundle,
}

impl Action {
    pub fn refusal(self) -> Option<&'static str> {
        match self {
            Self::Refresh if REFRESH_PLAYBACK_LOCKED => {
                Some("Refresh playback is disabled in this build.")
            }
            Self::SaveBackupBundle if BACKUP_BUNDLE_LOCKED => {
                Some("Save Backup Bundle is disabled in this build.")
            }
            _ => None,
        }
    }

    pub fn check_gates(self) -> Result<(), String> {
        if let Some(reason) = self.refusal() {
            return Err(reason.into());
        }
        for gate in [
            Gate::OsDiscovery,
            Gate::IdentityRequest,
            Gate::CurrentSettingsRead,
            Gate::FullBackupRead,
            Gate::StoreRestore,
            Gate::EditBufferWrite,
        ] {
            run_if_unlocked(gate, || Ok(()))?;
        }
        Ok(())
    }
}

impl GatePolicy for Action {
    fn allows(&self, operation: Operation) -> bool {
        if self.refusal().is_some() {
            return false;
        }
        let gate = match operation {
            Operation::VariaxIdentity => Gate::IdentityRequest,
            Operation::VariaxRead => Gate::CurrentSettingsRead,
            Operation::VariaxLibraryBridge | Operation::VariaxPresetSwitch => Gate::FullBackupRead,
            Operation::VariaxBankNameRead => Gate::StoreRestore,
            Operation::VariaxEditBufferWrite => Gate::EditBufferWrite,
            _ => return false,
        };
        !is_locked(gate)
    }
}

pub struct Transfer {
    working: Option<PreparedSend>,
    synchronized: Option<Preset>,
    destination: Option<PathBuf>,
    author: String,
    working_name: String,
}

impl Transfer {
    pub fn prepare(
        preferences: Option<&Path>,
        model: &PresetFile,
        synchronized: Option<Preset>,
        destination: Option<PathBuf>,
    ) -> Result<Self, String> {
        let action = if destination.is_some() {
            Action::SaveBackupBundle
        } else {
            Action::Refresh
        };
        action.check_gates()?;
        if let Some(path) = &destination {
            match std::fs::symlink_metadata(path) {
                Ok(_) => return Err(format!("Output already exists: {}", path.display())),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("Cannot check {}: {error}", path.display())),
            }
        }
        let working = if destination.is_none() || synchronized.is_none() {
            Some(prepare_send(preferences, model, None)?)
        } else {
            None
        };
        let author = preferences
            .map(|path| variax_preferences::load(&variax_preferences::settings_path(path)))
            .transpose()?
            .unwrap_or_default()
            .default_author;
        Ok(Self {
            working,
            synchronized,
            destination,
            author,
            working_name: model.name().to_owned(),
        })
    }

    pub fn action(&self) -> Action {
        if self.destination.is_some() {
            Action::SaveBackupBundle
        } else {
            Action::Refresh
        }
    }

    pub fn position(&self) -> Option<Preset> {
        self.synchronized
    }

    pub fn run<L: Link>(
        &self,
        session: &mut Session<L>,
        stopping: impl Fn() -> bool,
        progress: impl FnMut(Preset),
    ) -> (Result<Option<BundleFile>, String>, bool) {
        if stopping() {
            return (Ok(None), false);
        }
        if let Err(error) = procedures::identify(session) {
            return (Err(error), false);
        }
        let working = match self.working.as_ref().map(PreparedSend::program).transpose() {
            Ok(program) => program,
            Err(error) => return (Err(error), false),
        };
        let task = match self.action() {
            Action::Refresh => Task::Refresh {
                name: &self.working_name,
                working: working.as_ref().expect("prepared working buffer"),
            },
            Action::SaveBackupBundle => Task::SaveBackupBundle,
        };
        let playback = self.synchronized.map_or_else(
            || Playback::Working(working.as_ref().expect("prepared working buffer")),
            Playback::Stored,
        );
        editor_library::download(session, task, playback, stopping, progress, |library| {
            let partial = library.presets.len() != Preset::all().count();
            let bundle = BundleFile::from_editor_variax(&library, &self.author)?;
            if let Some(path) = &self.destination {
                save_new(path, bundle.as_bytes())?;
                if partial {
                    return Err(format!(
                        "Backup cancelled. Saved a partial Variax bundle ({} of 12 banks).",
                        bundle.banks().len()
                    ));
                }
            }
            Ok(bundle)
        })
    }
}

/// Rebuild the captured starting model only when startup playback is admitted.
pub fn prepare_connection_buffer(
    preferences: Option<&Path>,
    metadata: line6_devices::family::variax::PresetMetadata,
) -> Result<procedures::Image, String> {
    prepare_connection_buffer_for(preferences, metadata, 0x0007_0004)
}

pub fn prepare_connection_buffer_for(
    preferences: Option<&Path>,
    metadata: line6_devices::family::variax::PresetMetadata,
    product_id: u32,
) -> Result<procedures::Image, String> {
    Action::Refresh.check_gates()?;
    let metadata = crate::PresetMetadata::from_bytes(metadata.raw)?;
    let model = PresetFile::from_metadata(&metadata, product_id, 0x0310_0000)?;
    let working = prepare_send(preferences, &model, None)?;
    Ok(*working.program()?.bytes())
}

#[cfg(test)]
#[test]
fn editor_library_playback_admits_buffer_writes_without_slot_storage() {
    for action in [Action::SaveBackupBundle, Action::Refresh] {
        assert_eq!(action.check_gates(), Ok(()));
        assert!(action.allows(Operation::VariaxEditBufferWrite));
        assert!(!action.allows(Operation::VariaxStoreRestore));
    }
}
