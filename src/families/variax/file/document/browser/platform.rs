//! Desktop file operations for the librarian.
use std::path::Path;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use std::process::Command;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn rename(from: &Path, to: &Path) -> Result<(), String> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|error| error.to_string())
}

#[cfg(windows)]
pub(super) fn rename(from: &Path, to: &Path) -> Result<(), String> {
    let mut command = powershell(
        "if ([IO.Directory]::Exists($env:VARIAX_FILE)) {              [IO.Directory]::Move($env:VARIAX_FILE,$env:VARIAX_DESTINATION)          } else {              [IO.File]::Move($env:VARIAX_FILE,$env:VARIAX_DESTINATION)          }",
        from,
    );
    run(command.env("VARIAX_DESTINATION", to))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(super) fn rename(_: &Path, _: &Path) -> Result<(), String> {
    Err("Library file rename is unavailable on this system.".into())
}

#[cfg(target_os = "linux")]
pub(super) fn trash(path: &Path, _directory: bool) -> Result<(), String> {
    run(Command::new("gio").arg("trash").arg("--").arg(path))
}

#[cfg(target_os = "macos")]
pub(super) fn trash(path: &Path, _directory: bool) -> Result<(), String> {
    const SCRIPT: &str = "on run argv\n        set targetFile to POSIX file (item 1 of argv) as alias\n        tell application \"Finder\" to delete targetFile\n        end run";
    run(Command::new("/usr/bin/osascript")
        .args(["-e", SCRIPT])
        .arg(path))
}

#[cfg(windows)]
pub(super) fn trash(path: &Path, directory: bool) -> Result<(), String> {
    let method = if directory {
        "DeleteDirectory"
    } else {
        "DeleteFile"
    };
    let script = format!(
        "Add-Type -AssemblyName Microsoft.VisualBasic;          [Microsoft.VisualBasic.FileIO.FileSystem]::{method}(             $env:VARIAX_FILE, 'OnlyErrorDialogs', 'SendToRecycleBin', 'ThrowException')"
    );
    run(&mut powershell(&script, path))
}

#[cfg(windows)]
fn powershell(script: &str, path: &Path) -> Command {
    let mut command = Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("$ErrorActionPreference='Stop'; {script}"))
        .env("VARIAX_FILE", path);
    command
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(super) fn trash(_: &Path, _: bool) -> Result<(), String> {
    Err("The system Trash is unavailable.".into())
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn run(command: &mut Command) -> Result<(), String> {
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        let details = String::from_utf8_lossy(&output.stderr);
        let details = details.trim();
        if details.is_empty() {
            Err(format!(
                "Desktop file operation failed with {}.",
                output.status
            ))
        } else {
            Err(details.to_owned())
        }
    }
}
