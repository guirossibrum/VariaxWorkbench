//! Shared Variax Bass read command admission and file output.

use super::{CommandError, OsString, WorkbenchCommand};
use crate::{
    hardware_gates::{Gate, run_if_unlocked},
    session_log::{Control, Disposition, Endpoint, Operation, ShellAction, ShellInput, UiAction},
};
use line6_devices::family::variax::bass::{BassSlot, Read};
use std::path::Path;

// Switch path: Variax Bass active buffer read
/// Owner authorized GUI read-only availability (#721); Bass 705 CLI passed hardware check (#694).
const APPROVED_BASS_READ_CURRENT: bool = true;
// Switch path: Variax Bass single stored-slot read
/// Owner authorized GUI read-only availability (#721); Bass 705 CLI passed hardware check (#694).
const APPROVED_BASS_READ_SLOT: bool = true;
// Switch path: Variax Bass all stored-slot reads
/// Owner authorized GUI read-only availability (#721); Bass 705 CLI passed hardware check (#694).
const APPROVED_BASS_READ_ALL: bool = true;
// Switch path: Variax Bass store to bank
/// Kept closed until the command-45 store path completes issue #723 acceptance.
const APPROVED_BASS_STORE: bool = false;

pub enum Target<'a> {
    Unit(Option<&'a str>),
    Attachment(&'a crate::attachment_key::AttachmentKey),
}

pub fn available(read: Read) -> bool {
    match read {
        Read::Current => APPROVED_BASS_READ_CURRENT,
        Read::Slot(slot) => slot.program().is_some() && APPROVED_BASS_READ_SLOT,
        Read::AllSlots => APPROVED_BASS_READ_ALL,
    }
}

pub fn store_available() -> bool {
    APPROVED_BASS_STORE
}

pub fn any_available() -> bool {
    APPROVED_BASS_READ_CURRENT || APPROVED_BASS_READ_SLOT || APPROVED_BASS_READ_ALL
}

pub fn action(read: Read) -> ShellAction {
    match read {
        Read::Current => ShellAction::ReadBassCurrent,
        Read::Slot(_) => ShellAction::ReadBassSlot,
        Read::AllSlots => ShellAction::ReadBassAll,
    }
}

pub(super) fn run(command: WorkbenchCommand, args: &[OsString]) -> Result<(), CommandError> {
    use WorkbenchCommand as W;
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            command.spec().usage()
        ))
    };
    let (read, rest) = match (command, args) {
        (W::DeviceBassReadCurrent, args) => (Read::Current, args),
        (W::DeviceBassReadAll, args) => (Read::AllSlots, args),
        (W::DeviceBassReadSlot, [slot, args @ ..]) => {
            let slot = slot.to_str().ok_or_else(usage)?;
            let index = u8::from_str_radix(slot.strip_prefix("0x").unwrap_or(slot), 16)
                .ok()
                .and_then(BassSlot::stored)
                .ok_or_else(usage)?;
            (Read::Slot(index), args)
        }
        _ => return Err(usage()),
    };
    let [output, flags @ ..] = rest else {
        return Err(usage());
    };
    let (consent, unit) = match flags {
        [yes] if yes == "--yes" => (true, None),
        [yes, flag, unit] if yes == "--yes" && flag == "--unit" => {
            (true, Some(unit.to_str().ok_or_else(usage)?))
        }
        [flag, unit, yes] if flag == "--unit" && yes == "--yes" => {
            (true, Some(unit.to_str().ok_or_else(usage)?))
        }
        [] => (false, None),
        _ => return Err(usage()),
    };
    if consent {
        super::require_native_devices()?;
    }
    let _log = crate::session_log::start(crate::output_paths::log());
    let trace = Operation::begin(Endpoint::Variax);
    if !consent {
        record(&trace, read, ShellInput::Cli, Disposition::Blocked);
        return Err(CommandError::refused(super::CONSENT));
    }
    let count = read_to_file(
        read,
        Target::Unit(unit),
        Path::new(output),
        ShellInput::Cli,
        &trace,
        || false,
    )
    .map_err(CommandError::refused)?;
    crate::outputln!("Saved {count} Variax Bass blocks.")?;
    Ok(())
}

pub fn read_to_file(
    read: Read,
    target: Target<'_>,
    output: &Path,
    input: ShellInput,
    trace: &Operation,
    stopping: impl Fn() -> bool,
) -> Result<usize, String> {
    if !available(read) {
        record(trace, read, input, Disposition::Blocked);
        return Err("This Variax Bass read is unavailable in this build.".into());
    }
    if output.try_exists().map_err(|error| error.to_string())? {
        record(trace, read, input, Disposition::Blocked);
        return Err("Choose a new file for the Variax Bass capture.".into());
    }
    record(trace, read, input, Disposition::Accepted);
    let result = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::IdentityRequest, || {
            run_if_unlocked(Gate::CurrentSettingsRead, || match read {
                Read::Current => capture(read, target, output, trace, input, &stopping),
                _ => run_if_unlocked(Gate::FullBackupRead, || {
                    capture(read, target, output, trace, input, &stopping)
                }),
            })
        })
    });
    record(
        trace,
        read,
        input,
        if result.is_ok() {
            Disposition::Applied
        } else if stopping() {
            Disposition::Cancelled
        } else {
            Disposition::Failed
        },
    );
    trace.finished(result.is_ok());
    result
}

fn record(trace: &Operation, read: Read, input: ShellInput, disposition: Disposition) {
    trace.ui(
        Control::ShellCommand,
        UiAction::ShellCommand {
            id: action(read),
            input,
        },
        disposition,
    );
}

fn capture(
    read: Read,
    target: Target<'_>,
    output: &Path,
    trace: &Operation,
    input: ShellInput,
    stopping: &impl Fn() -> bool,
) -> Result<usize, String> {
    super::require_native_devices().map_err(|error| error.detail)?;
    #[cfg(all(
        not(any(test, feature = "test-support")),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    {
        let _cancellation = if matches!(input, ShellInput::Cli) {
            Some(super::native::Cancellation::install().map_err(|error| error.detail)?)
        } else {
            None
        };
        super::workflow::bass::capture(read, target, output, trace, stopping)
    }
    #[cfg(not(all(
        not(any(test, feature = "test-support")),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    )))]
    {
        let _ = (read, target, output, trace, input, stopping);
        Err("Variax Bass reads require a supported USB build.".into())
    }
}

#[cfg(any(
    test,
    all(
        not(feature = "test-support"),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    )
))]
pub(super) fn save_capture(
    path: &Path,
    blocks: &[line6_devices::family::variax::bass::BassBlock],
) -> Result<(), String> {
    #[derive(serde::Serialize)]
    struct Block<'a> {
        member: u16,
        slot: u8,
        words: &'a [u32],
    }

    #[derive(serde::Serialize)]
    struct Capture<'a> {
        version: u8,
        blocks: Vec<Block<'a>>,
    }

    let capture = Capture {
        version: 1,
        blocks: blocks
            .iter()
            .map(|block| Block {
                member: block.member(),
                slot: block.slot().value(),
                words: block.words(),
            })
            .collect(),
    };
    let bytes = serde_json::to_vec(&capture).map_err(|error| error.to_string())?;
    crate::document::save_new(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use line6_devices::family::variax::bass::{
        BassBlock, MEMBER_BASS_705, block_words, store_request,
    };

    #[test]
    fn capture_preserves_words_and_refuses_to_replace() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("bass.json");
        let slot = BassSlot::CURRENT;
        let block = BassBlock::from_words(2, slot, vec![0; block_words(2).unwrap()]).unwrap();
        save_capture(&path, std::slice::from_ref(&block)).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let capture: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(capture["version"], 1);
        assert_eq!(capture["blocks"][0]["member"], 2);
        assert_eq!(capture["blocks"][0]["slot"], 127);
        assert_eq!(
            capture["blocks"][0]["words"],
            serde_json::json!(block.words())
        );
        assert!(save_capture(&path, &[]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn bass_store_request_bytes_and_closed_switch() {
        let slot = BassSlot::stored(0x40).unwrap();
        let mut words = vec![0; block_words(MEMBER_BASS_705).unwrap()];
        words[1266..1272].fill(0x41_4141);
        let checksum = words[..words.len() - 1]
            .iter()
            .fold(0u32, |sum, word| sum.wrapping_add(*word))
            & 0xff_ffff;
        *words.last_mut().unwrap() = checksum;
        let model = BassBlock::from_words(MEMBER_BASS_705, slot, words.clone()).unwrap();

        let mut expected = vec![0xf0, 0x00, 0x01, 0x0c, 0x07, 0x06, 0x45, 0x40];
        for word in words {
            expected.extend((0..6).map(|nibble| ((word >> (nibble * 4)) & 0x0f) as u8));
        }
        expected.push(0xf7);

        assert_eq!(store_request(slot, &model).unwrap(), expected);
        assert!(!store_available());
    }
}
