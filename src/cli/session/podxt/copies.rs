use line6_devices::{
    backup::{LoadedPodxt, verified_manifest_entries},
    family::podxt::{BankKind, EditBuffer, Location},
};
use variax_workbench::{
    document::save_new,
    pod_preset::{PracticeTone, load_complete_podxt_backup, podxt_tone_from_dump, save_podxt_html},
    podxt_live_drafts::changed_payload,
    session_log::PodxtDropDirection,
};

use super::*;

pub(super) fn save_practice(path: &Path, name: &str) -> Result<(), String> {
    let sample = practice_sample(name).ok_or("Choose amp-effects or stompbox-collection.")?;
    save_new(path, &sample.bytes())
}

pub(super) fn practice_sample(name: &str) -> Option<PracticeTone> {
    match name {
        "amp-effects" => Some(PracticeTone::AmpAndEffects),
        "stompbox-collection" => Some(PracticeTone::StompboxCollection),
        _ => None,
    }
}

fn stored_tone(backup: &Path, location: Location) -> Result<PodTone, String> {
    let backup = load_complete_podxt_backup(backup)?;
    tone_from_backup(&backup, location)
}

fn dump_from_backup(backup: &LoadedPodxt, location: Location) -> Result<&EditBuffer, String> {
    backup
        .entries
        .iter()
        .find(|entry| entry.location == location)
        .map(|entry| &entry.tone)
        .ok_or_else(|| "Requested slot is absent from the verified backup.".into())
}

fn tone_from_backup(backup: &LoadedPodxt, location: Location) -> Result<PodTone, String> {
    podxt_tone_from_dump(dump_from_backup(backup, location)?, location.kind())
        .map_err(|error| error.detail())
}

impl Draft {
    pub(super) fn copy_command(
        &mut self,
        words: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        match words {
            [command, backup, args @ ..] if command == "playing-copy" => {
                self.replace_with(args, PodxtAction::EditPlayingCopy, operation, || {
                    let path = output_path(backup)?;
                    let backup = load_complete_podxt_backup(path)?;
                    let captured = backup
                        .before
                        .ok_or("Backup has no captured playing tone.")?;
                    if !verified_manifest_entries(path)?
                        .iter()
                        .any(|name| name == "current-before.syx")
                    {
                        return Err(
                            "The playing-tone capture is absent from the verified manifest.".into(),
                        );
                    }
                    let tone = podxt_tone_from_dump(&captured, BankKind::Tones)
                        .map_err(|error| error.detail())?;
                    let mut candidate = Self::from_bytes(path, tone.as_bytes().to_vec())
                        .map_err(|error| error.detail())?;
                    candidate.playing_snapshot = Some(tone);
                    Ok(candidate)
                })
            }
            [command] if command == "playing" => {
                let result = self
                    .playing_snapshot
                    .as_ref()
                    .ok_or_else(|| "Load a captured playing tone with podxt playing-copy.".into())
                    .and_then(|tone| describe_tone(tone).map_err(|error| error.detail()));
                record(operation, PodxtAction::BackToPlayingTone, outcome(&result));
                result
            }
            [command, backup, slot, args @ ..]
                if matches!(command.as_str(), "channel-view" | "channel-open") =>
            {
                let action = if command == "channel-view" {
                    PodxtAction::ViewChannelCopy
                } else {
                    PodxtAction::OpenChannelCopy
                };
                self.replace_with(args, action, operation, || {
                    let path = output_path(backup)?;
                    let location = Entry::parse(slot)?.backup_location()?;
                    let tone = stored_tone(path, location)?;
                    Self::from_bytes(path, tone.into_bytes()).map_err(|error| error.detail())
                })
            }
            [command, _, flag] if command == "export-device-list" && flag == "--cancel" => {
                record(
                    operation,
                    PodxtAction::ExportDeviceList,
                    Disposition::Cancelled,
                );
                Ok("Export cancelled.\n".into())
            }
            [command, backup, destination] if command == "export-device-list" => {
                let result = (|| {
                    let path = output_path(destination)?;
                    let backup = load_complete_podxt_backup(Path::new(backup))?;
                    let list: Vec<_> = backup
                        .entries
                        .iter()
                        .map(|entry| (entry.location.slot_name(), entry.tone.name()))
                        .collect();
                    save_podxt_html(
                        path,
                        list.iter()
                            .map(|(slot, name)| (slot.as_str(), name.as_str())),
                    )
                    .map_err(|error| error.detail())
                })();
                record(operation, PodxtAction::ExportDeviceList, outcome(&result));
                result.map(|()| "Exported the captured device list.\n".into())
            }
            [command, _, _, flag] if command == "locker-save-copy" && flag == "--cancel" => {
                operation.podxt_drop(
                    PodxtDropDirection::DeviceToFiles,
                    INPUT,
                    Disposition::Cancelled,
                );
                Ok("Copy cancelled.\n".into())
            }
            [command, backup, slot, destination] if command == "locker-save-copy" => {
                let result = (|| {
                    let path = output_path(destination)?;
                    let location = Entry::parse(slot)?.backup_location()?;
                    stored_tone(Path::new(backup), location)?
                        .save_copy(path)
                        .map_err(|error| error.detail())
                })();
                operation.podxt_drop(PodxtDropDirection::DeviceToFiles, INPUT, outcome(&result));
                result.map(|()| "Saved an independent tone copy.\n".into())
            }
            [command, index, destination] if command == "locker-copy-file" => {
                self.copy_locker_file(index, destination, operation)
            }
            [command, args @ ..] if command == "locker-preview-drop" => {
                preview_drop(args, operation)
            }
            [command, source] if command == "locker-cancel-drop" => {
                let direction = match source.as_str() {
                    "device" => PodxtDropDirection::DeviceOutside,
                    "file" => PodxtDropDirection::FileOutside,
                    _ => return Err("Choose file or device as the drag source.".into()),
                };
                operation.podxt_drop(direction, INPUT, Disposition::Cancelled);
                Ok("Drop cancelled.\n".into())
            }
            _ => Err("Invalid PODxt session command. Enter help for the command list.".into()),
        }
    }

    fn copy_locker_file(
        &self,
        index: &str,
        destination: &str,
        operation: &Operation,
    ) -> Result<String, String> {
        let direction = PodxtDropDirection::FileToFiles;
        if destination == "--cancel" {
            operation.podxt_drop(direction, INPUT, Disposition::Cancelled);
            return Ok("Copy cancelled.\n".into());
        }
        let result = (|| {
            let path = output_path(destination)?;
            let index = position(index)?;
            let input = self
                .locker
                .as_ref()
                .and_then(|locker| locker.files.get(index))
                .ok_or("Open the Tone Locker and select a listed file.")?;
            crate::cli::files::copy(input, path)
        })();
        operation.podxt_drop(direction, INPUT, outcome(&result));
        result.map(|()| "Copied the Tone Locker file.\n".into())
    }
}

fn preview_drop(args: &[String], operation: &Operation) -> Result<String, String> {
    let [kind, backup, source, target, output] = args else {
        return Err("Use podxt locker-preview-drop file|device BACKUP SOURCE TARGET FILE.".into());
    };
    let direction = match kind.as_str() {
        "file" => PodxtDropDirection::FileToDevice,
        "device" => PodxtDropDirection::DeviceToDevice,
        _ => return Err("Choose file or device as the drag source.".into()),
    };
    if output == "--cancel" {
        operation.podxt_drop(direction, INPUT, Disposition::Cancelled);
        return Ok("Drop cancelled.\n".into());
    }
    let result = (|| {
        let output = output_path(output)?;
        let target = Entry::parse(target)?.backup_location()?;
        let backup = load_complete_podxt_backup(Path::new(backup))?;
        let tone = if kind == "device" {
            tone_from_backup(&backup, Entry::parse(source)?.backup_location()?)?
        } else {
            read_podxt_file(Path::new(source))
                .and_then(PodTone::parse)
                .map_err(|error| error.detail())?
        };
        let candidate = changed_payload(&tone, target, dump_from_backup(&backup, target)?)?;
        if let Some(draft) = candidate {
            save_new(output, draft.candidate.as_bytes())?;
            Ok(true)
        } else {
            Ok(false)
        }
    })();
    let (disposition, message) = match result {
        Ok(true) => (
            Disposition::Applied,
            "Saved the staged payload for offline inspection.\n",
        ),
        Ok(false) => (
            Disposition::NoOp,
            "The source matches the captured target.\n",
        ),
        Err(_) => (Disposition::Failed, ""),
    };
    operation.podxt_drop(direction, INPUT, disposition);
    result.map(|_| message.into())
}
