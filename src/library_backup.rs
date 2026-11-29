//! Device-check library backups for the Variax and the PODxt Live.
//!
//! The Variax backup sends a program change for each stored preset, reads it,
//! then tries to switch back to the preset that was active. The PODxt Live
//! backup reads stored tones and setups by memory location and does not change
//! the current tone. Neither backup stores anything onto a device. A test
//! build returns before either link is opened.

#![cfg(feature = "usb")]

use std::path::Path;

use crate::hardware_gates::{self, Gate};
use crate::variax_library::BackupResult;

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
use crate::variax_library::BackupIdentity;
#[cfg(all(not(test), target_os = "linux"))]
use crate::variax_library::{BackupSource, CompletedVariaxBackup};

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
use line6_devices::{
    backup::BackupFolder,
    identity::Identity,
    session::{Link, Log},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Variax,
    Podxt,
}

/// Whether Device Check can show either backup choice.
pub fn offered() -> bool {
    offered_for(Which::Variax) || offered_for(Which::Podxt)
}

/// Backups are offered only on transports that support that family.
pub fn offered_for(which: Which) -> bool {
    !hardware_gates::is_locked(Gate::DeviceCheckBackup)
        && match which {
            Which::Variax => cfg!(target_os = "linux"),
            Which::Podxt => crate::podxt_live::workbench_link_available(),
        }
}

pub fn run(which: Which, root: &Path, progress: impl FnMut(&str)) -> Result<BackupResult, String> {
    hardware_gates::run_if_unlocked(Gate::DeviceCheckBackup, || {
        hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
            run_if_supported(which, root, progress)
        })
    })
}

/// Full byte-level Variax backup for an attachment verified by automatic identity.
/// Cancellation is checked between requests and still allows switch-back and cleanup.
pub fn run_full_variax(
    root: &Path,
    attachment: (&str, u8),
    cancelled: &std::sync::atomic::AtomicBool,
    progress: impl FnMut(&str),
) -> Result<BackupResult, String> {
    hardware_gates::run_if_unlocked(Gate::DeviceCheckBackup, || {
        hardware_gates::run_if_unlocked(Gate::CurrentSettingsRead, || {
            #[cfg(all(not(test), target_os = "linux"))]
            {
                backup_full_variax(root, attachment, cancelled, progress)
            }
            #[cfg(any(test, not(target_os = "linux")))]
            {
                let _ = (root, attachment, cancelled, progress);
                Err("this build does not open a device for a backup; nothing was sent".into())
            }
        })
    })
}

#[cfg(all(not(test), target_os = "linux"))]
fn backup_full_variax(
    root: &Path,
    attachment: (&str, u8),
    cancelled: &std::sync::atomic::AtomicBool,
    progress: impl FnMut(&str),
) -> Result<BackupResult, String> {
    use line6_devices::device_lock::DeviceLock;
    use std::sync::atomic::Ordering;

    let stopping = || cancelled.load(Ordering::Relaxed);
    if stopping() {
        return Err("Full backup cancelled before opening the guitar.".into());
    }
    let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
    let mut folder = begin_full_variax_capture(root)?;
    let mut link = match crate::usb::open_variax_bridge_borrowed(&rig, attachment) {
        Ok(link) => link,
        Err(error) => {
            folder.line(format!("STOPPED: {error}"));
            return Err(close_folder(folder, false, Err(error)).unwrap_err());
        }
    };
    let read = read_full_variax_on(&mut link, &mut folder, stopping, progress);
    let cleanup = link.finish();
    folder.line(match &cleanup {
        Ok(()) => "interface 1 released and given back to the kernel driver".to_owned(),
        Err(error) => format!("CLEANUP FAILED: {error}"),
    });
    drop(link);
    drop(rig);
    let mut complete = false;
    let mut identity = None;
    let mut result = read.and_then(|library| {
        let text = full_variax_summary(&library);
        library
            .save(&mut folder)
            .map_err(|error| format!("{text} Saving the backup failed: {error}"))?;
        complete = library.complete();
        identity = Some(backup_identity(&library.settings, attachment.0.to_owned()));
        Ok(text)
    });
    if let Err(error) = cleanup {
        complete = false;
        let text = match result {
            Ok(text) | Err(text) => text,
        };
        result = Err(format!(
            "{text} The guitar driver was not given back: {error}"
        ));
    }
    match &result {
        Ok(text) if complete => folder.line(text.clone()),
        Ok(text) | Err(text) => folder.line(format!("PARTIAL FULL BACKUP: {text}")),
    }
    close_variax_folder(folder, complete, result, identity, BackupSource::FullBackup)
        .map_err(|text| format!("Partial full backup. {text}"))
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn begin_full_variax_capture(root: &Path) -> Result<BackupFolder, String> {
    let (stamp, when) = stamp();
    let mut folder = BackupFolder::create(root, &format!("variax-full-library-{stamp}"))?;
    folder.line(format!("Variax full program backup at {when}. The guitar changes presets. Nothing is stored on the guitar."));
    Ok(folder)
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn read_full_variax_on(
    link: &mut dyn Link,
    folder: &mut BackupFolder,
    stopping: impl Fn() -> bool,
    mut progress: impl FnMut(&str),
) -> Result<line6_devices::family::variax::backup::FullLibrary, String> {
    use line6_devices::{family::variax::backup::read_full_library_in_session, session::Session};

    progress("Reading 60 programs in 2,100 chunks. The guitar will change presets.");
    let mut session = Session::new(link, &BackupPolicy, folder);
    session.log_packets = false;
    let mut count = 0;
    read_full_library_in_session(&mut session, stopping, |stored| {
        count += 1;
        progress(&format!(
            "Full program {count} of 60 verified. {} {}.",
            stored.preset.bank_name(),
            stored.preset.slot() + 1
        ));
    })
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn full_variax_summary(
    library: &line6_devices::family::variax::backup::FullLibrary,
) -> String {
    format!(
        "Full programs verified: {} of 60. {}",
        library.programs_read(),
        variax_summary(&library.settings)
    )
}

fn run_if_supported(
    which: Which,
    root: &Path,
    progress: impl FnMut(&str),
) -> Result<BackupResult, String> {
    #[cfg(any(test, not(any(target_os = "linux", target_os = "macos"))))]
    {
        let _ = (which, root, progress);
        Err("this build does not open a device for a backup; nothing was sent".into())
    }
    #[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
    {
        if !offered_for(which) {
            return Err("this build does not open a device for a backup; nothing was sent".into());
        }
        let rig =
            line6_devices::device_lock::DeviceLock::acquire().map_err(|error| error.to_string())?;
        match which {
            #[cfg(target_os = "linux")]
            Which::Variax => backup_variax(root, progress),
            #[cfg(target_os = "macos")]
            Which::Variax => Err("Variax backup is unavailable in this build.".into()),
            Which::Podxt => backup_podxt(&rig, root, progress),
        }
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn stamp() -> (String, String) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    line6_devices::backup::utc(seconds)
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
struct BackupPolicy;

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl line6_devices::gate::GatePolicy for BackupPolicy {
    fn allows(&self, operation: line6_devices::gate::Operation) -> bool {
        if hardware_gates::is_locked(Gate::DeviceCheckBackup) {
            return false;
        }
        match operation {
            line6_devices::gate::Operation::VariaxIdentity => {
                !hardware_gates::is_locked(Gate::IdentityRequest)
            }
            line6_devices::gate::Operation::VariaxRead
            | line6_devices::gate::Operation::VariaxBankNameRead
            | line6_devices::gate::Operation::VariaxLibraryBridge
            | line6_devices::gate::Operation::VariaxPresetSwitch
            | line6_devices::gate::Operation::PodxtIdentity
            | line6_devices::gate::Operation::PodxtRead
            | line6_devices::gate::Operation::PodxtLibraryRead
            | line6_devices::gate::Operation::PodxtPackQuery => true,
            // Edits, channel and Variax control, globals and the tuner are not
            // part of a library backup; they stay closed in the app.
            line6_devices::gate::Operation::PodxtEditBufferWrite
            | line6_devices::gate::Operation::PodxtAdditionalEditBufferWrite
            | line6_devices::gate::Operation::PodxtKeepEditBufferChanges
            | line6_devices::gate::Operation::PodxtChannelSwitch
            | line6_devices::gate::Operation::PodxtVariaxControlRelease
            | line6_devices::gate::Operation::PodxtLinkedVariaxModelEdit
            | line6_devices::gate::Operation::PodxtGlobalRead
            | line6_devices::gate::Operation::PodxtTunerMode
            | line6_devices::gate::Operation::VariaxEditBufferWrite
            | line6_devices::gate::Operation::VariaxSlotRead
            | line6_devices::gate::Operation::PodxtStoreRestore
            | line6_devices::gate::Operation::VariaxStoreRestore => false,
        }
    }
}

/// Silence after the identity question, or a lost first packet that a second
/// question on that same open still did not complete. Preset reads are not
/// included: those already changed the guitar.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn identity_miss(error: &str) -> bool {
    error.contains("nothing arrived from the guitar")
        || error.contains("No complete identity reply after the second request")
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn begin_capture(which: Which, root: &Path) -> Result<BackupFolder, String> {
    let (stamp, when) = stamp();
    let (family, description) = match which {
        Which::Variax => (
            "variax",
            format!(
                "Variax library backup at {when}. The guitar changes preset while this runs, then this tries to switch back. Nothing is stored."
            ),
        ),
        Which::Podxt => (
            "podxt",
            format!(
                "PODxt Live library backup at {when}. Stored tones and setups are read by location. The current tone is not changed on purpose. Nothing is stored."
            ),
        ),
    };
    let mut folder = BackupFolder::create(root, &format!("{family}-library-{stamp}"))?;
    folder.line(description);
    Ok(folder)
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn retry_variax_connection(folder: &mut BackupFolder, why: &str) {
    folder.line(format!(
        "The guitar did not answer ({why}). Giving the driver back and trying the connection once more."
    ));
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) struct CaptureChecks<'a> {
    pub stopping: &'a dyn Fn() -> bool,
    pub identity: &'a dyn Fn(&Identity) -> Result<(), String>,
    pub cleanup_failed: &'a std::cell::Cell<bool>,
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl CaptureChecks<'_> {
    fn check_stop(&self) -> Result<(), String> {
        if (self.stopping)() {
            Err("Library backup cancelled.".into())
        } else {
            Ok(())
        }
    }

    fn check_identity(&self, identity: &Identity) -> Result<(), String> {
        self.check_stop()?;
        (self.identity)(identity)
    }
}

#[cfg(all(not(test), target_os = "linux"))]
fn close_folder(
    folder: line6_devices::backup::BackupFolder,
    complete: bool,
    summary: Result<String, String>,
) -> Result<String, String> {
    close_folder_path(folder, complete, summary).map(|(_, notice)| notice)
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn close_folder_path(
    folder: line6_devices::backup::BackupFolder,
    complete: bool,
    summary: Result<String, String>,
) -> Result<(std::path::PathBuf, String), String> {
    let text = match summary {
        Ok(text) | Err(text) => text,
    };
    let path = folder
        .finish(complete)
        .map_err(|error| format!("{text} The folder could not be closed: {error}"))?;
    let text = format!("{text} Saved in {}.", path.display());
    if complete {
        Ok((path, text))
    } else {
        Err(text)
    }
}

#[cfg(all(not(test), target_os = "linux"))]
fn close_variax_folder(
    folder: line6_devices::backup::BackupFolder,
    complete: bool,
    summary: Result<String, String>,
    identity: Option<BackupIdentity>,
    source: BackupSource,
) -> Result<BackupResult, String> {
    let (path, notice) = close_folder_path(folder, complete, summary)?;
    let identity =
        identity.ok_or_else(|| format!("{notice} The backup USB path could not be identified."))?;
    let backup =
        CompletedVariaxBackup::verify(path, source, std::time::SystemTime::now(), identity)
            .map_err(|error| format!("{notice} Backup manifest verification failed: {error}"))?;
    Ok(BackupResult::Variax { backup, notice })
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn backup_identity(
    library: &line6_devices::family::variax::Library,
    usb_path: String,
) -> BackupIdentity {
    let identity = &library.identified.identity;
    BackupIdentity {
        device: if identity.member == 4 {
            "Variax 300/600"
        } else {
            "Variax"
        }
        .into(),
        firmware: identity.version_text(),
        usb_path,
        product_id: (u32::from(identity.family) << 16) | u32::from(identity.member),
    }
}

#[cfg(all(not(test), target_os = "linux"))]
fn backup_variax(root: &Path, mut progress: impl FnMut(&str)) -> Result<BackupResult, String> {
    use line6_devices::backup;
    use line6_devices::family::variax::transport::VARIAX_VIA_PODXT_LIVE;
    use line6_devices::transport::usb::UsbInterfaceLink;

    let mut folder = begin_capture(Which::Variax, root)?;
    progress("Starting the Variax backup. The guitar will change preset.");
    let mut link = match UsbInterfaceLink::open(VARIAX_VIA_PODXT_LIVE) {
        Ok(link) => link,
        Err(error) => {
            folder.line(format!("STOPPED: {error}"));
            return Err(close_folder(folder, false, Err(error)).unwrap_err());
        }
    };
    let mut usb_path = link.usb_port_path().ok();
    let checks = CaptureChecks {
        stopping: &|| false,
        identity: &|_| Ok(()),
        cleanup_failed: &std::cell::Cell::new(false),
    };
    let (mut library, mut cleanup) =
        read_native_variax(&mut link, &mut folder, &checks, &mut progress);
    // Release this USB handle before any second open. finish() already gave
    // interface 1 back; drop closes the handle itself.
    drop(link);
    // A later fresh open is what completed this read when the first question
    // got silence. One more connection only, after the driver has been given back.
    if cleanup.is_ok()
        && let Err(why) = &library
        && identity_miss(why)
    {
        retry_variax_connection(&mut folder, why);
        progress("The guitar did not answer. Trying the backup once more.");
        std::thread::sleep(std::time::Duration::from_secs(1));
        match UsbInterfaceLink::open(VARIAX_VIA_PODXT_LIVE) {
            Ok(mut again) => {
                usb_path = again.usb_port_path().ok();
                let (library_again, cleanup_again) =
                    read_native_variax(&mut again, &mut folder, &checks, &mut progress);
                library = library_again;
                cleanup = cleanup_again;
            }
            Err(error) => {
                folder.line(format!("STOPPED: {error}"));
                library = Err(error);
            }
        }
    }
    let sweep_complete = library
        .as_ref()
        .is_ok_and(|library| library.stopped.is_none() && library.release_error.is_none());
    let identity = library
        .as_ref()
        .ok()
        .zip(usb_path)
        .map(|(library, path)| backup_identity(library, path));
    let summary = match library {
        Ok(library) => {
            let text = variax_summary(&library);
            match backup::save_variax_library(&mut folder, &library) {
                Ok(()) => Ok(text),
                Err(error) => Err(format!("{text} Saving the backup failed: {error}")),
            }
        }
        Err(error) => Err(format!("Variax backup stopped: {error}")),
    };
    let sweep_complete = sweep_complete && summary.is_ok();
    match &summary {
        Ok(text) => folder.line(text.clone()),
        Err(error) => folder.line(format!("STOPPED: {error}")),
    }
    let cleanup_ok = cleanup.is_ok();
    let summary = match cleanup {
        Ok(()) => summary,
        Err(error) => Err(match summary {
            Ok(text) | Err(text) => format!("{text} The guitar driver was not given back: {error}"),
        }),
    };
    close_variax_folder(
        folder,
        sweep_complete && cleanup_ok,
        summary,
        identity,
        BackupSource::DeviceCheck,
    )
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn variax_summary(library: &line6_devices::family::variax::Library) -> String {
    use line6_devices::family::variax;
    let mut text = format!(
        "Variax backup. Original preset {}. Presets read: {} of 60. Bank names read: {} of 12.",
        library.original.name,
        library.presets.len(),
        library.bank_names.len()
    );
    if let Some(why) = &library.stopped {
        text.push_str(&format!(" Stopped early at {why}."));
    }
    text.push(' ');
    text.push_str(&match &library.restore {
        variax::Restore::Switched { to, verified: true } => format!(
            "Switched back to {} {}. A read afterwards matched the original.",
            to.bank_name(),
            to.slot() + 1
        ),
        variax::Restore::Switched { to, verified: false } => format!(
            "Switched back to {} {}, but the check read did not match. Move the pickup selector or model knob to reselect your preset.",
            to.bank_name(),
            to.slot() + 1
        ),
        variax::Restore::NoUniqueMatch { matches } => format!(
            "Not switched back: {matches} stored presets match the original. Move the pickup selector or model knob to reselect your preset."
        ),
        variax::Restore::Failed(error) => format!(
            "Switch back failed: {error}. Move the pickup selector or model knob to reselect your preset."
        ),
    });
    if let Some(error) = &library.release_error {
        text.push_str(&format!(" Cleanup failed: {error}."));
    }
    text.push_str(" Nothing was stored.");
    text
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn remember_preset(
    count: &mut u16,
    lines: &mut Vec<String>,
    progress: &mut impl FnMut(&str),
    stored: &line6_devices::family::variax::StoredPreset,
) {
    use line6_devices::backup;
    *count += 1;
    let line = format!(
        "Variax {count} of 60. {}",
        backup::variax_index_line(stored.preset, &stored.metadata)
    );
    lines.push(line.clone());
    progress(&line);
}

#[cfg(all(not(test), target_os = "linux"))]
fn read_native_variax(
    link: &mut line6_devices::transport::usb::UsbInterfaceLink,
    folder: &mut BackupFolder,
    checks: &CaptureChecks<'_>,
    progress: impl FnMut(&str),
) -> (
    Result<line6_devices::family::variax::Library, String>,
    Result<(), String>,
) {
    let (detached, claimed) = link.state();
    folder.line(format!(
        "interface 1: kernel driver detached={detached}, claimed={claimed}, altsetting 1"
    ));
    let library = read_variax_on(link, folder, checks, progress);
    let cleanup = link.finish();
    folder.line(match &cleanup {
        Ok(()) => "interface 1 released and given back to the kernel driver".to_owned(),
        Err(error) => format!("CLEANUP FAILED: {error}"),
    });
    (library, cleanup)
}

/// Ask again on the same link only after complete silence.
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn read_variax_on(
    link: &mut dyn Link,
    folder: &mut BackupFolder,
    checks: &CaptureChecks<'_>,
    mut progress: impl FnMut(&str),
) -> Result<line6_devices::family::variax::Library, String> {
    use line6_devices::{family::variax, session::Session};

    let mut session = Session::new(link, &BackupPolicy, folder);
    session.log_packets = false;
    let mut count = 0u16;
    let mut lines = Vec::new();
    let mut read = |session: &mut Session<_>, progress: &mut _| {
        variax::read_library_checked(
            session,
            checks.stopping,
            |identity| checks.check_identity(identity),
            || checks.cleanup_failed.set(true),
            |stored| remember_preset(&mut count, &mut lines, progress, stored),
        )
    };
    let first = read(&mut session, &mut progress);
    let library = if !(checks.stopping)()
        && first
            .as_ref()
            .is_err_and(|error| error.contains("nothing arrived from the guitar"))
    {
        session.note(
            "The guitar sent nothing on the first question. Asking once more on this connection.",
        );
        progress("The guitar did not answer. Asking again.");
        read(&mut session, &mut progress)
    } else {
        first
    };
    for line in lines {
        folder.record(line);
    }
    library
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn backup_podxt(
    rig: &line6_devices::device_lock::DeviceLock,
    root: &Path,
    mut progress: impl FnMut(&str),
) -> Result<BackupResult, String> {
    use crate::podxt_library::CompletedPodxtBackup;
    use line6_devices::backup;

    let mut folder = begin_capture(Which::Podxt, root)?;
    let checks = CaptureChecks {
        stopping: &|| false,
        identity: &|_| Ok(()),
        cleanup_failed: &std::cell::Cell::new(false),
    };
    progress("Starting the PODxt Live backup. The current tone stays put.");
    let read = crate::podxt_live::with_workbench_link(rig, None, |link, endpoint| {
        let (library, packs_note) = read_podxt_library(link, &mut folder, &checks, &mut progress)?;
        let complete = library.stopped.is_none();
        backup::save_podxt_library(&mut folder, &library)?;
        Ok((
            complete,
            podxt_summary(&library, &packs_note),
            endpoint.to_owned(),
        ))
    });
    let (complete, summary, endpoint) = match read {
        Ok(result) => result,
        Err(error) => {
            folder.line(format!("STOPPED: {error}"));
            return Err(close_folder_path(folder, false, Err(error)).unwrap_err());
        }
    };
    let (path, notice) = close_folder_path(folder, complete, Ok(summary))?;
    let backup = CompletedPodxtBackup::verify(path, std::time::SystemTime::now(), endpoint)
        .map_err(|error| format!("{notice} Backup manifest verification failed: {error}"))?;
    Ok(BackupResult::Podxt { backup, notice })
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn read_podxt_library(
    link: &mut dyn Link,
    folder: &mut BackupFolder,
    checks: &CaptureChecks<'_>,
    mut progress: impl FnMut(&str),
) -> Result<(line6_devices::family::podxt::Library, String), String> {
    use line6_devices::backup;
    use line6_devices::family::podxt;
    use line6_devices::session::Session;

    let policy = BackupPolicy;
    let mut lines = Vec::new();
    let packs_note = {
        let mut session = Session::new(&mut *link, &policy, folder);
        let mut refused = false;
        let packs = podxt::read_packs_checked(
            &mut session,
            || checks.check_stop(),
            |identity| {
                let result = checks.check_identity(identity);
                refused = result.is_err();
                result
            },
        );
        match packs {
            Err(error) if refused => return Err(error),
            Ok((_, packs)) => {
                let names = packs.names();
                let note = if names.is_empty() {
                    format!("Installed model packs: none (mask {:#04x}).", packs.0)
                } else {
                    format!(
                        "Installed model packs: {} (mask {:#04x}).",
                        names.join(", "),
                        packs.0
                    )
                };
                progress(&note);
                note
            }
            Err(error) => {
                let note = format!("Installed model packs were not read: {error}");
                progress(&note);
                note
            }
        }
    };
    folder.line(packs_note.clone());
    let library = {
        let mut session = Session::new(&mut *link, &policy, folder);
        session.log_packets = false;
        let total: u16 = podxt::BankKind::ALL.iter().map(|kind| kind.size()).sum();
        let mut count = 0u16;
        podxt::read_library_checked(
            &mut session,
            &podxt::BankKind::ALL,
            checks.stopping,
            |identity| checks.check_identity(identity),
            |stored| {
                count += 1;
                let line = format!(
                    "PODxt Live {count} of {total}. {}",
                    backup::podxt_index_line(stored)
                );
                lines.push(line.clone());
                progress(&line);
            },
        )
    };
    for line in &lines {
        folder.record(line.clone());
    }
    library
        .map(|library| (library, packs_note))
        .map_err(|error| format!("PODxt Live backup stopped: {error}"))
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(crate) fn podxt_summary(
    library: &line6_devices::family::podxt::Library,
    packs_note: &str,
) -> String {
    use line6_devices::family::podxt;
    let total: u16 = podxt::BankKind::ALL.iter().map(|kind| kind.size()).sum();
    let mut text = format!(
        "PODxt Live backup. {packs_note} Current tone before: {}. Stored entries read: {} of {total}.",
        library.before.name(),
        library.entries.len()
    );
    if let Some(why) = &library.stopped {
        text.push_str(&format!(" Stopped early at {why}."));
    }
    text.push(' ');
    text.push_str(&match &library.after {
        Ok(after) => {
            let changes = library.before.differences(after);
            if after.name() == library.before.name() && changes.is_empty() {
                "Current tone after: unchanged.".to_owned()
            } else {
                format!(
                    "Current tone after: {}. {} values differ. Knob readings can drift on their own.",
                    after.name(),
                    changes.len()
                )
            }
        }
        Err(error) => format!("Current tone after: not read ({error})."),
    });
    text.push_str(" Nothing was stored.");
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_build_does_not_open_either_device() {
        let root = std::path::PathBuf::from("/tmp/variax-workbench-backup-must-not-be-created");
        for which in [Which::Variax, Which::Podxt] {
            let error = run(which, &root, |_| {}).unwrap_err();
            assert!(error.contains("nothing was sent"), "{error}");
            assert!(!root.exists());
        }
    }

    #[test]
    fn the_old_backup_lock_stays_on() {
        assert!(!hardware_gates::is_locked(Gate::FullBackupRead));
        assert!(!hardware_gates::is_locked(Gate::DeviceCheckBackup));
        assert!(!hardware_gates::is_locked(Gate::EditBufferWrite));
        assert!(!hardware_gates::is_locked(Gate::StoreRestore));
    }

    #[test]
    fn only_a_missed_identity_asks_again() {
        assert!(identity_miss(
            "No reply to the identity request: nothing arrived from the guitar."
        ));
        assert!(identity_miss(
            "No complete identity reply after the second request."
        ));
        assert!(!identity_miss(
            "The reply is not a Variax identity. Nothing else was sent."
        ));
        assert!(!identity_miss("No 200-byte metadata reply to Metadata1."));
        assert!(!identity_miss("USB write: timeout"));
    }
}
