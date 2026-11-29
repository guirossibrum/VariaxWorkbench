//! Diagnostics messages and desktop folder action shared by the CLI and GUI.

use super::SinkState;
use std::{io, path::Path};

pub fn status_message(state: Option<SinkState>) -> &'static str {
    match state {
        None => "Session logging is inactive.",
        Some(SinkState::Starting) => "Starting the session log…",
        Some(SinkState::Recording) => "Recording to the session log.",
        Some(SinkState::SizeLimit) => "The session log has reached its size limit.",
        Some(SinkState::Unavailable) => "Workbench cannot write the session log.",
        Some(SinkState::Closed) => "The session log is closed.",
    }
}

pub fn export_error(error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::AlreadyExists => "That file already exists. Choose a new file name.".into(),
        io::ErrorKind::WouldBlock => "The session log is busy. Try exporting again.".into(),
        _ => format!("Could not export session log: {error}"),
    }
}

pub fn open_folder(folder: &Path) -> io::Result<()> {
    use std::process::{Command, Stdio};

    let folder = std::path::absolute(folder)?;
    if !folder.metadata()?.is_dir() {
        return Err(io::Error::other("The selected path is not a directory."));
    }
    #[cfg(target_os = "windows")]
    let program = "explorer.exe";
    #[cfg(target_os = "macos")]
    let program = "/usr/bin/open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";

    let status = Command::new(program)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    // Explorer can hand off a request to the desktop and exit with a nonzero status.
    if cfg!(target_os = "windows") || status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} returned {status}")))
    }
}
