//! Attachment-scoped adapter for the shared Workbench procedures.
use super::{
    PresetFile,
    device_sync::{Report, Target},
    diagnostics::RecallFallback,
    live_edit::{Recall, RecallOutcome},
};
use line6_devices::{
    family::variax::{
        procedures::{self, Image},
        write::Program,
    },
    session::{Link, Session},
};
use std::sync::atomic::{AtomicBool, Ordering};

fn recall_on<L: Link>(
    session: &mut Session<L>,
    request: &Recall,
    cancel: &AtomicBool,
) -> Result<RecallOutcome, String> {
    if let Err(reason) = request.current.validate() {
        return Ok(RecallOutcome::Local(reason));
    }
    let cancelled = || cancel.load(Ordering::Relaxed);
    let starting = procedures::read_buffer(session, cancelled, |_| Ok(()))?;
    // Check continuity again after the read-only preflight and its cleanup.
    if let Err(reason) = request.current.validate() {
        return Ok(RecallOutcome::Local(reason));
    }
    if procedures::compare_image(&starting, &request.starting_image, "Starting guitar buffer")
        .is_err()
    {
        return Ok(RecallOutcome::Local(RecallFallback::StaleProof));
    }
    let stopping = || cancelled() || request.current.validate().is_err();
    let recalled = procedures::read_unmodified(session, request.target, stopping, |_| Ok(()))
        .and_then(|words| {
            procedures::compare_image(&words, &request.target_image, "Saved model recall")?;
            Ok(RecallOutcome::Verified(Box::new(procedures::pack(&words))))
        });
    recalled.map_err(|error| format!("{error} The active guitar model could not be verified."))
}

fn decode_model(image: &Image) -> Result<PresetFile, String> {
    let metadata = variax_workbench::PresetMetadata::from_bytes(
        image[procedures::METADATA]
            .try_into()
            .expect("bounded metadata"),
    )?;
    PresetFile::from_metadata(&metadata, 0x0007_0004, 0x0310_0000)
}

struct StoreImages {
    candidate: Image,
    backup: Image,
}

fn sync_on<L: Link>(
    session: &mut Session<L>,
    targets: &[Target],
    stores: Option<&[StoreImages]>,
    cancel: &AtomicBool,
    mut notice: impl FnMut(String),
) -> Report {
    use procedures::VerifiedStoreError;
    let mut report = Report::default();
    let stopping = || cancel.load(Ordering::Relaxed);
    for (index, target) in targets.iter().enumerate() {
        if stopping() {
            report.error = Some("Cancelled remaining guitar library work.".into());
            break;
        }
        let slot = target.position.slot() + 1;
        let label = format!("{} {slot}", target.position.bank_name());
        notice(format!("Reading saved {label}…"));
        let result = procedures::read_unmodified(session, target.position, stopping, |_| Ok(()))
            .and_then(|words| {
                let Some(images) = stores.map(|images| &images[index]) else {
                    let image = procedures::pack(&words);
                    let model = decode_model(&image)?;
                    report.images.push((target.position, Box::new(image)));
                    return Ok(model);
                };
                procedures::compare_image(
                    &words,
                    &images.backup,
                    "Saved position differs from the verified restore backup",
                )?;
                let program = Program::new(target.model.name(), &images.candidate)?;
                notice(format!("Storing and verifying {label}…"));
                match procedures::store_and_reload(
                    session,
                    target.position,
                    &program,
                    stopping,
                    |message| notice(message.to_owned()),
                    |_| Ok(()),
                ) {
                    Ok(()) => Ok(target.model.clone()),
                    Err(error) => {
                        report.store_unknown =
                            !matches!(error, VerifiedStoreError::BeforeCommit(_));
                        let warning = if report.store_unknown {
                            format!(" {}", procedures::spare_warning(target.position))
                        } else {
                            String::new()
                        };
                        Err(format!("{error}{warning}"))
                    }
                }
            });
        match result {
            Ok(model) => report.verified.push((
                usize::from(target.position.bank()),
                usize::from(slot - 1),
                model,
            )),
            Err(error) => {
                report.error = Some(format!("{label}: {error}"));
                break;
            }
        }
    }
    report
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
        PresetFile, device_sync::Action, live_attachment::Attachment, live_edit::EditBufferDevice,
    };
    use line6_devices::{
        device_lock::DeviceLock,
        gate::{GatePolicy, Operation},
        session::Quiet,
        transport::usb::UsbInterfaceLink,
    };
    use std::{
        io::Read,
        path::{Path, PathBuf},
        sync::mpsc::Sender,
    };
    use variax_workbench::{
        hardware_gates::{Gate, is_locked, run_if_unlocked},
        variax_library::CompletedVariaxBackup,
        variax_live_buffer::{
            BufferWrite, Previous, prepare_send, render, rendering, require_backup,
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
        LibraryRead,
        Recall,
        LibraryWrite,
    }

    impl GatePolicy for Mode {
        fn allows(&self, operation: Operation) -> bool {
            let gate = match operation {
                _ if matches!(self, Self::BufferWrite) => return BufferWrite.allows(operation),
                Operation::VariaxIdentity => Gate::IdentityRequest,
                Operation::VariaxRead => Gate::CurrentSettingsRead,
                Operation::VariaxPresetSwitch if matches!(self, Self::Recall) => {
                    Gate::EditBufferWrite
                }
                Operation::VariaxPresetSwitch
                    if matches!(self, Self::LibraryRead | Self::LibraryWrite) =>
                {
                    Gate::FullBackupRead
                }
                Operation::VariaxStoreRestore if matches!(self, Self::LibraryWrite) => {
                    Gate::StoreRestore
                }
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
            Mode::LibraryRead => run_if_unlocked(Gate::FullBackupRead, || Ok(()))?,
            Mode::LibraryWrite => {
                run_if_unlocked(Gate::FullBackupRead, || Ok(()))?;
                run_if_unlocked(Gate::StoreRestore, || Ok(()))?;
            }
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

    fn prepare_stores(
        preferences: Option<&Path>,
        imported_backup: Option<&Path>,
        targets: &[Target],
        cancel: &AtomicBool,
    ) -> Result<Vec<StoreImages>, String> {
        let preferences = preferences.ok_or("Variax stores require a local app data directory.")?;
        let backup = match imported_backup {
            Some(path) => CompletedVariaxBackup::import(path)?,
            None => require_backup(preferences)?,
        };
        if backup.identity.product_id != 0x0007_0004 || backup.identity.firmware != "3.10" {
            return Err(
                "Variax stores require a verified 3.10 backup for the supported guitar.".into(),
            );
        }
        let entries = line6_devices::backup::verified_manifest_entries(backup.folder())?;
        let source = rendering(preferences)?;
        targets
            .iter()
            .map(|target| {
                check_cancel(cancel)?;
                let p = target.position;
                let index = (p.bank() + 1) * 5 - 1 - p.slot();
                let name = format!(
                    "programs/{index:02}-{}-{}.bin",
                    p.bank_name().replace(' ', "_"),
                    p.slot() + 1
                );
                if !entries.contains(&name) {
                    return Err(format!(
                        "The verified backup must include the byte-level restore image {name}."
                    ));
                }
                let path = backup.folder().join(name);
                let mut bytes = Vec::new();
                variax_workbench::open_regular_file(&path)
                    .and_then(|file| {
                        file.take((procedures::PROGRAM_BYTES + 1) as u64)
                            .read_to_end(&mut bytes)
                    })
                    .map_err(|error| format!("{}: {error}", path.display()))?;
                let backup = Image::try_from(bytes)
                    .map_err(|_| format!("{} has an invalid program length.", path.display()))?;
                let candidate = render(&target.model, &source.models, false)?;
                source.verify(&candidate)?;
                Program::new(target.model.name(), &candidate)?;
                Ok(StoreImages { candidate, backup })
            })
            .collect()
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
            if !action.permitted() {
                return Err(
                    "This Variax store path is closed pending its first owner test.".into(),
                );
            }
            let (mode, images) = if action.writes() {
                (
                    Mode::LibraryWrite,
                    Some(prepare_stores(
                        preferences,
                        imported_backup,
                        targets,
                        cancel,
                    )?),
                )
            } else {
                (Mode::LibraryRead, None)
            };
            session(attachment, cancel, mode, |session| {
                report = sync_on(session, targets, images.as_deref(), cancel, |message| {
                    let _ = status.send(message);
                });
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
