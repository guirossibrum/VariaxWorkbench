//! Attachment-scoped adapter for the shared Workbench procedures.
use super::PresetFile;
#[cfg(not(test))]
use super::{
    live_attachment::Attachment,
    live_edit::{EditBaseline, EditBufferDevice, ProgramSend},
};
use line6_devices::{
    family::variax::{Preset, procedures::Image},
    session::Session,
};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
use variax_workbench::variax_device_sync::{Report, Target, sync_on};
#[cfg(any(target_os = "linux", test))]
use {
    line6_devices::family::variax::procedures,
    variax_workbench::variax_device_sync::model_from_metadata,
};

#[cfg(all(any(target_os = "linux", target_os = "macos"), not(test)))]
fn program_native(
    attachment: &Attachment,
    preset: Preset,
    cancel: &AtomicBool,
) -> Result<ProgramSend, String> {
    use line6_devices::{device_lock::DeviceLock, family::variax, session::Quiet};
    use variax_workbench::hardware_gates::{VariaxPresetSelectPolicy, run_variax_preset_select};

    run_variax_preset_select(|| {
        let cancelled = || cancel.load(Ordering::Relaxed);
        if cancelled() {
            return Err("Guitar preset switch cancelled.".into());
        }
        let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
        let link = match attachment.open_checked(&rig, &cancelled) {
            Ok(link) => link,
            Err(error) if error.cleanup_uncertain => {
                return Ok(ProgramSend {
                    send: Err(error.message),
                    release: Err("USB release could not be confirmed.".into()),
                });
            }
            Err(error) => return Err(error.message),
        };
        let mut log = Quiet;
        let mut session = Session::new(link, &VariaxPresetSelectPolicy, &mut log);
        session.log_packets = false;
        let send = if cancelled() || !attachment.current_for_companion() {
            Err("The verified Variax attachment changed before selection.".into())
        } else {
            variax::select_preset(&mut session, preset)
        };
        let release = session.link.finish();
        Ok(ProgramSend { send, release })
    })
}

#[cfg(any(target_os = "linux", test))]
fn get_on<L: line6_devices::session::Link>(
    session: &mut Session<L>,
    cancel: &AtomicBool,
) -> Result<PresetFile, String> {
    let metadata = procedures::read_editor_buffer(session, || cancel.load(Ordering::Relaxed))?;
    model_from_metadata(metadata)
}

#[cfg(all(target_os = "linux", not(test)))]
mod linux {
    use super::*;
    use crate::editor::variax_panel::device_sync::{Action, Report};
    use line6_devices::{
        device_lock::DeviceLock,
        gate::{GatePolicy, Operation},
        session::Quiet,
        transport::usb::UsbInterfaceLink,
    };
    use std::{
        path::{Path, PathBuf},
        sync::mpsc::Sender,
    };
    use variax_workbench::{
        hardware_gates::{Gate, is_locked, run_if_unlocked},
        variax_device_sync::{
            Batch, TaskPlayback, bank_name_store_refusal, prepare_stores, sync_with_playback,
        },
        variax_library::CompletedVariaxBackup,
        variax_live_buffer::{
            BufferWrite, prepare_recalled_send, prepare_send, prepare_tone, require_backup,
            send_tone,
        },
    };

    pub(in crate::editor::variax_panel) struct EditorDevice {
        preferences: Option<PathBuf>,
    }

    impl EditorDevice {
        pub(in crate::editor::variax_panel) fn new(preferences: Option<&Path>) -> Self {
            Self {
                preferences: preferences.map(Path::to_owned),
            }
        }
    }

    #[derive(Clone, Copy)]
    enum Mode {
        BufferRead,
        BufferWrite,
        Library(Action),
    }

    impl GatePolicy for Mode {
        fn allows(&self, operation: Operation) -> bool {
            if let Self::Library(action) = self {
                return action.allows(operation);
            }
            let gate = match operation {
                _ if matches!(self, Self::BufferWrite) => return BufferWrite.allows(operation),
                Operation::VariaxIdentity => Gate::IdentityRequest,
                Operation::VariaxRead => Gate::CurrentSettingsRead,
                _ => return false,
            };
            !is_locked(gate)
        }
    }

    fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
        if cancel.load(Ordering::Relaxed) {
            return Err("Variax edit-buffer operation cancelled.".into());
        }
        Ok(())
    }

    fn lock(cancel: &AtomicBool, policy: Mode) -> Result<DeviceLock, String> {
        for gate in [
            Gate::OsDiscovery,
            Gate::IdentityRequest,
            Gate::CurrentSettingsRead,
        ] {
            run_if_unlocked(gate, || Ok(()))?;
        }
        match policy {
            Mode::BufferWrite => run_if_unlocked(Gate::EditBufferWrite, || Ok(()))?,
            Mode::Library(action) => action.check_gates()?,
            Mode::BufferRead => {}
        }
        check_cancel(cancel)?;
        DeviceLock::acquire().map_err(|error| error.to_string())
    }

    fn session<T>(
        attachment: &Attachment,
        cancel: &AtomicBool,
        policy: Mode,
        execute: impl FnOnce(&mut Session<'_, UsbInterfaceLink<&DeviceLock>>) -> Result<T, String>,
    ) -> Result<T, String> {
        let rig = lock(cancel, policy)?;
        session_on(&rig, attachment, cancel, policy, execute)
    }

    fn session_on<T>(
        rig: &DeviceLock,
        attachment: &Attachment,
        cancel: &AtomicBool,
        policy: Mode,
        execute: impl FnOnce(&mut Session<'_, UsbInterfaceLink<&DeviceLock>>) -> Result<T, String>,
    ) -> Result<T, String> {
        // Variax tab admission already verified PODxt Live 3.01 for this USB
        // attachment. The scoped opener also checks the physical USB address.
        check_cancel(cancel)?;
        let link = variax_workbench::usb::open_variax_bridge_borrowed(
            rig,
            (&attachment.path, attachment.address),
        )?;
        let mut log = Quiet;
        let mut session = Session::new(link, &policy, &mut log);
        session.log_packets = false;
        let result = check_cancel(cancel)
            .and_then(|()| procedures::identify(&mut session))
            .and_then(|_| check_cancel(cancel))
            .and_then(|()| execute(&mut session));
        match (result, session.link.finish()) {
            (Ok(value), Ok(())) => Ok(value),
            (Ok(_), Err(error)) | (Err(error), Ok(())) => Err(error),
            (Err(error), Err(cleanup)) => Err(format!("{error}. {cleanup}")),
        }
    }

    pub(in crate::editor::variax_panel) fn sync(
        action: Action,
        attachment: &Attachment,
        (preferences, imported_backup): (Option<&Path>, Option<&Path>),
        batch: Batch<'_>,
        playback: Option<&TaskPlayback>,
        cancel: &AtomicBool,
        status: &Sender<String>,
    ) -> Report {
        let mut report = Report::default();
        let result = (|| {
            if action.writes()
                && !batch.banks.is_empty()
                && let Some(reason) = bank_name_store_refusal()
            {
                return Err(reason.into());
            }
            if let Some(reason) = action.refusal() {
                return Err(reason.into());
            }
            let images = if action.writes() {
                let preferences =
                    preferences.ok_or("Variax stores require a local app data directory.")?;
                let backup = match imported_backup {
                    Some(path) => CompletedVariaxBackup::import(path)?,
                    None => require_backup(preferences)?,
                };
                Some(prepare_stores(preferences, &backup, batch.models, || {
                    check_cancel(cancel)
                })?)
            } else {
                None
            };
            session(attachment, cancel, Mode::Library(action), |session| {
                report = sync_with_playback(
                    session,
                    Batch {
                        stores: images.as_deref(),
                        ..batch
                    },
                    playback,
                    || cancel.load(Ordering::Relaxed),
                    |message| {
                        let _ = status.send(message);
                    },
                );
                Ok(())
            })
        })();
        if let Err(error) = result {
            report.error = Some(match report.error.take() {
                Some(prior) => format!("{prior} {error}"),
                None => error,
            });
        }
        report
    }

    impl EditBufferDevice for EditorDevice {
        fn send(
            &self,
            attachment: &Attachment,
            model: &PresetFile,
            baseline: Option<&EditBaseline>,
            cancel: &AtomicBool,
        ) -> Result<Image, String> {
            check_cancel(cancel)?;
            let resolved;
            let (program, previous) = match baseline {
                Some(EditBaseline::Recalled(recalled)) => {
                    let (program, previous) =
                        prepare_recalled_send(self.preferences.as_deref(), model, recalled)?;
                    resolved = previous;
                    (program, Some(&resolved))
                }
                _ => {
                    let previous = baseline.and_then(|baseline| match baseline {
                        EditBaseline::Sent(previous) => Some(previous),
                        EditBaseline::Recalled(_) => None,
                    });
                    (
                        prepare_send(self.preferences.as_deref(), model, previous)?,
                        previous,
                    )
                }
            };
            session(attachment, cancel, Mode::BufferWrite, |session| {
                program.send_on(session, previous, || cancel.load(Ordering::Relaxed))
            })
        }

        fn tone(
            &self,
            attachment: &Attachment,
            position: f32,
            cancel: &AtomicBool,
        ) -> Result<(), String> {
            check_cancel(cancel)?;
            let position = prepare_tone(self.preferences.as_deref(), position)?;
            session(attachment, cancel, Mode::BufferWrite, |session| {
                send_tone(session, position, || cancel.load(Ordering::Relaxed))
            })
        }

        fn program(
            &self,
            attachment: &Attachment,
            preset: Preset,
            cancel: &AtomicBool,
        ) -> Result<ProgramSend, String> {
            program_native(attachment, preset, cancel)
        }

        fn get(&self, attachment: &Attachment, cancel: &AtomicBool) -> Result<PresetFile, String> {
            session(attachment, cancel, Mode::BufferRead, |session| {
                get_on(session, cancel)
            })
        }
    }
}

#[cfg(all(target_os = "linux", not(test)))]
pub(super) use linux::{EditorDevice, sync};

#[cfg(test)]
pub(super) mod tests;

#[cfg(all(target_os = "macos", not(test)))]
pub(super) struct EditorDevice;

#[cfg(all(target_os = "macos", not(test)))]
impl EditorDevice {
    pub(super) fn new(_: Option<&std::path::Path>) -> Self {
        Self
    }
}

#[cfg(all(target_os = "macos", not(test)))]
impl EditBufferDevice for EditorDevice {
    fn supports_buffer(&self) -> bool {
        false
    }

    fn tone(&self, _: &Attachment, _: f32, _: &AtomicBool) -> Result<(), String> {
        Err("Variax working-buffer edits are unavailable on macOS.".into())
    }

    fn program(
        &self,
        attachment: &Attachment,
        preset: Preset,
        cancel: &AtomicBool,
    ) -> Result<ProgramSend, String> {
        program_native(attachment, preset, cancel)
    }

    fn send(
        &self,
        _: &Attachment,
        _: &PresetFile,
        _: Option<&EditBaseline>,
        _: &AtomicBool,
    ) -> Result<Image, String> {
        Err("Variax working-buffer edits are unavailable on macOS.".into())
    }

    fn get(&self, _: &Attachment, _: &AtomicBool) -> Result<PresetFile, String> {
        Err("Variax working-buffer reads are unavailable on macOS.".into())
    }
}
