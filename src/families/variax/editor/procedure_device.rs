//! Attachment-scoped adapter for the shared Workbench procedures.
use super::PresetFile;
#[cfg(not(test))]
use super::{
    held::RECONNECTING,
    live_attachment::Attachment,
    live_edit::{EditBaseline, EditBufferDevice, ProgramSend},
};
use line6_devices::family::variax::{Preset, procedures::Image};
#[cfg(any(target_os = "linux", test))]
use line6_devices::session::Session;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
use variax_workbench::variax_device_sync::{Report, Target, sync_on};
#[cfg(any(target_os = "linux", test))]
use {
    line6_devices::family::variax::procedures,
    variax_workbench::variax_device_sync::model_from_metadata,
};

#[cfg(test)]
fn get_on<L: line6_devices::session::Link>(
    session: &mut Session<L>,
    cancel: &AtomicBool,
) -> Result<PresetFile, String> {
    let metadata = procedures::read_editor_buffer(session, || cancel.load(Ordering::Relaxed))?;
    model_from_metadata(metadata)
}

#[cfg(not(test))]
use {
    line6_devices::family::variax,
    std::{
        path::{Path, PathBuf},
        sync::Arc,
    },
    variax_workbench::variax_live_buffer::{
        BufferWrite, prepare_recalled_send, prepare_send, prepare_tone, send_tone_connected,
    },
};

#[cfg(not(test))]
fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Variax edit-buffer operation cancelled.".into());
    }
    Ok(())
}

#[cfg(not(test))]
pub(super) struct EditorDevice {
    preferences: Option<PathBuf>,
}

#[cfg(not(test))]
impl EditorDevice {
    pub(super) fn new(preferences: Option<&Path>) -> Self {
        Self {
            preferences: preferences.map(Path::to_owned),
        }
    }
}

#[cfg(not(test))]
impl EditBufferDevice for EditorDevice {
    fn supports_get(&self) -> bool {
        cfg!(target_os = "linux")
    }

    fn send(
        &self,
        attachment: &Attachment,
        model: &PresetFile,
        baseline: Option<&EditBaseline>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Image, String> {
        check_cancel(cancel)?;
        let held = attachment.held.as_ref().ok_or(RECONNECTING)?;
        let (program, previous) = match baseline {
            Some(EditBaseline::Recalled(recalled)) => {
                let (program, previous) =
                    prepare_recalled_send(self.preferences.as_deref(), model, recalled)?;
                (program, Some(previous))
            }
            Some(EditBaseline::Sent(previous)) => (
                prepare_send(self.preferences.as_deref(), model, Some(previous))?,
                Some(previous.clone()),
            ),
            None => (
                prepare_send(self.preferences.as_deref(), model, None)?,
                None,
            ),
        };
        held.exchange(
            BufferWrite,
            cancel,
            attachment.command_trace.clone(),
            move |session, stopping| program.send_connected(session, previous.as_ref(), stopping),
        )
    }

    fn tone(
        &self,
        attachment: &Attachment,
        position: f32,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(), String> {
        check_cancel(cancel)?;
        let position = prepare_tone(self.preferences.as_deref(), position)?;
        attachment.held.as_ref().ok_or(RECONNECTING)?.exchange(
            BufferWrite,
            cancel,
            attachment.command_trace.clone(),
            move |session, stopping| send_tone_connected(session, position, stopping),
        )
    }

    fn program(
        &self,
        attachment: &Attachment,
        preset: Preset,
        cancel: &Arc<AtomicBool>,
    ) -> Result<ProgramSend, String> {
        use variax_workbench::hardware_gates::{
            VariaxPresetSelectPolicy, run_variax_preset_select,
        };
        run_variax_preset_select(|| {
            let send = attachment.held.as_ref().ok_or(RECONNECTING)?.exchange(
                VariaxPresetSelectPolicy,
                cancel,
                attachment.command_trace.clone(),
                move |session, _| Ok(variax::select_preset(session, preset)),
            )?;
            Ok(ProgramSend {
                send,
                release: Ok(()),
            })
        })
    }

    #[cfg(target_os = "linux")]
    fn get(&self, attachment: &Attachment, cancel: &Arc<AtomicBool>) -> Result<PresetFile, String> {
        attachment.held.as_ref().ok_or(RECONNECTING)?.exchange(
            variax_workbench::device_stream::VariaxFollowPolicy,
            cancel,
            attachment.command_trace.clone(),
            |session, stopping| {
                model_from_metadata(procedures::read_editor_patch(session, None, stopping)?)
            },
        )
    }

    #[cfg(target_os = "macos")]
    fn get(&self, _: &Attachment, _: &Arc<AtomicBool>) -> Result<PresetFile, String> {
        Err("Variax working-buffer reads are unavailable on macOS.".into())
    }
}

#[cfg(all(target_os = "linux", not(test)))]
mod linux {
    use super::*;
    use crate::editor::variax_panel::device_sync::{Action, Report};
    use line6_devices::{
        device_lock::DeviceLock, session::Quiet, transport::usb::UsbInterfaceLink,
    };
    use std::{path::Path, sync::mpsc::Sender};
    use variax_workbench::{
        hardware_gates::{Gate, run_if_unlocked},
        variax_device_sync::{
            Batch, TaskPlayback, bank_name_store_refusal, prepare_stores, sync_with_playback,
        },
        variax_library::CompletedVariaxBackup,
        variax_live_buffer::require_backup,
    };

    fn lock(cancel: &AtomicBool, policy: Action) -> Result<DeviceLock, String> {
        for gate in [
            Gate::OsDiscovery,
            Gate::IdentityRequest,
            Gate::CurrentSettingsRead,
        ] {
            run_if_unlocked(gate, || Ok(()))?;
        }
        policy.check_gates()?;
        check_cancel(cancel)?;
        DeviceLock::acquire().map_err(|error| error.to_string())
    }

    fn session<T>(
        attachment: &Attachment,
        cancel: &AtomicBool,
        policy: Action,
        execute: impl FnOnce(&mut Session<'_, UsbInterfaceLink<&DeviceLock>>) -> Result<T, String>,
    ) -> Result<T, String> {
        let rig = lock(cancel, policy)?;
        session_on(&rig, attachment, cancel, policy, execute)
    }

    fn session_on<T>(
        rig: &DeviceLock,
        attachment: &Attachment,
        cancel: &AtomicBool,
        policy: Action,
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
            session(attachment, cancel, action, |session| {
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
}

#[cfg(all(target_os = "linux", not(test)))]
pub(super) use linux::sync;

#[cfg(test)]
pub(super) mod tests;
