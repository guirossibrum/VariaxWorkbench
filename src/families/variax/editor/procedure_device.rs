//! Attachment-scoped adapter for the shared Workbench procedures.
use super::{
    PresetFile,
    diagnostics::RecallFallback,
    live_edit::{Recall, RecallOutcome},
};
use line6_devices::{
    family::variax::procedures::{self, Image},
    session::{Link, Session},
};
use std::sync::atomic::{AtomicBool, Ordering};
use variax_workbench::variax_device_sync::decode_model;
#[cfg(test)]
use variax_workbench::variax_device_sync::{Report, StoreImages, Target, sync_on};

fn recall_on<L: Link>(
    session: &mut Session<L>,
    request: &Recall,
    cancel: &AtomicBool,
) -> Result<RecallOutcome, String> {
    procedures::recall_saved(
        session,
        request.target,
        &request.starting_image,
        &request.target_image,
        || request.current.validate(),
        || cancel.load(Ordering::Relaxed),
    )
    .map(|outcome| match outcome {
        procedures::SavedRecall::Verified(image) => RecallOutcome::Verified(image),
        procedures::SavedRecall::EvidenceLost(reason) => RecallOutcome::Local(reason),
        procedures::SavedRecall::ChangedBuffer => RecallOutcome::Local(RecallFallback::StaleProof),
    })
    .map_err(|error| format!("{error} The active guitar model could not be verified."))
}

fn get_on<L: Link>(
    session: &mut Session<L>,
    cancel: &AtomicBool,
) -> Result<(PresetFile, Image), String> {
    let words = procedures::read_buffer(session, || cancel.load(Ordering::Relaxed), |_| Ok(()))?;
    let image = procedures::pack(&words);
    Ok((decode_model(&image)?, image))
}

#[cfg(all(target_os = "linux", not(test)))]
mod linux {
    use super::*;
    use crate::editor::variax_panel::{
        PresetFile,
        device_sync::{Action, Report, Target},
        live_attachment::Attachment,
        live_edit::EditBufferDevice,
    };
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
        hardware_gates::{Gate, is_locked, run_if_unlocked, variax_recall_allows},
        variax_device_sync::{prepare_stores, sync_on},
        variax_library::CompletedVariaxBackup,
        variax_live_buffer::{BufferWrite, Previous, prepare_send, require_backup},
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
        Recall,
        Library(Action),
    }

    impl GatePolicy for Mode {
        fn allows(&self, operation: Operation) -> bool {
            if matches!(self, Self::Recall) {
                return variax_recall_allows(operation);
            }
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
            Mode::BufferWrite | Mode::Recall => run_if_unlocked(Gate::EditBufferWrite, || Ok(()))?,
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
        targets: &[Target],
        cancel: &AtomicBool,
        status: &Sender<String>,
    ) -> Report {
        let mut report = Report::default();
        let result = (|| {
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
                Some(prepare_stores(preferences, &backup, targets, || {
                    check_cancel(cancel)
                })?)
            } else {
                None
            };
            session(attachment, cancel, Mode::Library(action), |session| {
                report = sync_on(
                    session,
                    targets,
                    images.as_deref(),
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
            previous: Option<&Previous>,
            cancel: &AtomicBool,
        ) -> Result<Image, String> {
            check_cancel(cancel)?;
            let program = prepare_send(self.preferences.as_deref(), model, previous)?;
            session(attachment, cancel, Mode::BufferWrite, |session| {
                program.send_on(session, previous, || cancel.load(Ordering::Relaxed))
            })
        }

        fn recall(
            &self,
            attachment: &Attachment,
            request: &Recall,
            cancel: &AtomicBool,
        ) -> Result<RecallOutcome, String> {
            let rig = lock(cancel, Mode::Recall)?;
            check_cancel(cancel)?;
            // The current native Follow source closes before the foreground
            // lease is granted. A matching image cannot bridge that gap.
            if let Err(reason) = request.current.validate() {
                return Ok(RecallOutcome::Local(reason));
            }
            let preferences = self
                .preferences
                .as_deref()
                .ok_or("Variax live recall requires a local app data directory.")?;
            require_backup(preferences)?;
            let outcome = session_on(&rig, attachment, cancel, Mode::Recall, |session| {
                recall_on(session, request, cancel)
            })?;
            check_cancel(cancel)?;
            Ok(outcome)
        }

        fn get(
            &self,
            attachment: &Attachment,
            cancel: &AtomicBool,
        ) -> Result<(PresetFile, Image), String> {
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
