use super::{Action, Report, Target};
use crate::{
    hardware_gates::{Gate, is_locked, run_if_unlocked},
    preset::PresetFile,
    variax_library::CompletedVariaxBackup,
    variax_live_buffer::{render, rendering},
};
use line6_devices::{
    family::variax::{
        Preset,
        procedures::{self, Image},
        write::Program,
    },
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};
use std::{io::Read, path::Path};

impl Action {
    pub fn check_gates(self) -> Result<(), String> {
        for gate in [
            Gate::OsDiscovery,
            Gate::IdentityRequest,
            Gate::CurrentSettingsRead,
            Gate::FullBackupRead,
        ] {
            run_if_unlocked(gate, || Ok(()))?;
        }
        if self.writes() {
            run_if_unlocked(Gate::StoreRestore, || Ok(()))?;
        }
        Ok(())
    }
}

impl GatePolicy for Action {
    fn allows(&self, operation: Operation) -> bool {
        let gate = match operation {
            Operation::VariaxIdentity => Gate::IdentityRequest,
            Operation::VariaxRead => Gate::CurrentSettingsRead,
            Operation::VariaxPresetSwitch => Gate::FullBackupRead,
            Operation::VariaxStoreRestore if self.writes() => Gate::StoreRestore,
            _ => return false,
        };
        !is_locked(gate)
    }
}

pub fn decode_model(image: &Image) -> Result<PresetFile, String> {
    let metadata = crate::PresetMetadata::from_bytes(
        image[procedures::METADATA]
            .try_into()
            .expect("bounded metadata"),
    )?;
    PresetFile::from_metadata(&metadata, 0x0007_0004, 0x0310_0000)
}

pub struct StoreImages {
    pub candidate: Image,
    pub backup: Image,
}

pub fn sync_on<L: Link>(
    session: &mut Session<L>,
    targets: &[Target],
    stores: Option<&[StoreImages]>,
    stopping: impl Fn() -> bool,
    mut notice: impl FnMut(String),
) -> Report {
    use procedures::VerifiedStoreError;
    let mut report = Report::default();
    for (index, target) in targets.iter().enumerate() {
        if stopping() {
            report.error = Some("Cancelled remaining guitar library work.".into());
            break;
        }
        let slot = target.position.slot() + 1;
        let label = format!("{} {slot}", target.position.bank_name());
        notice(format!("Reading saved {label}…"));
        let result = procedures::read_unmodified(session, target.position, &stopping, |_| Ok(()))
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
                    &stopping,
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

pub fn prepare_stores(
    preferences: &Path,
    backup: &CompletedVariaxBackup,
    targets: &[Target],
    check_cancel: impl Fn() -> Result<(), String>,
) -> Result<Vec<StoreImages>, String> {
    let images = read_restore_images(
        backup,
        targets.iter().map(|target| target.position),
        &check_cancel,
    )?;
    prepare_candidates(preferences, targets.iter().zip(images), check_cancel)
}

pub fn prepare_candidates<'a>(
    preferences: &Path,
    targets: impl Iterator<Item = (&'a Target, Image)>,
    check_cancel: impl Fn() -> Result<(), String>,
) -> Result<Vec<StoreImages>, String> {
    let source = rendering(preferences)?;
    targets
        .map(|(target, backup)| {
            check_cancel()?;
            let candidate = render(&target.model, &source.models, false)?;
            source.verify(&candidate)?;
            Program::new(target.model.name(), &candidate)?;
            Ok(StoreImages { candidate, backup })
        })
        .collect()
}

pub fn read_restore_images(
    backup: &CompletedVariaxBackup,
    positions: impl Iterator<Item = Preset>,
    check_cancel: impl Fn() -> Result<(), String>,
) -> Result<Vec<Image>, String> {
    if backup.identity.product_id != 0x0007_0004 || backup.identity.firmware != "3.10" {
        return Err(
            "Variax stores require a verified 3.10 backup for the supported guitar.".into(),
        );
    }
    let entries = line6_devices::backup::verified_manifest_entries(backup.folder())?;
    positions
        .map(|p| {
            check_cancel()?;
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
            crate::open_regular_file(&path)
                .and_then(|file| {
                    file.take((procedures::PROGRAM_BYTES + 1) as u64)
                        .read_to_end(&mut bytes)
                })
                .map_err(|error| format!("{}: {error}", path.display()))?;
            Image::try_from(bytes)
                .map_err(|_| format!("{} has an invalid program length.", path.display()))
        })
        .collect()
}
