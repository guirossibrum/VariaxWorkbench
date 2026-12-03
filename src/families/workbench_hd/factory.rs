//! Local, read-only Workbench HD factory bundle preview.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{
    session_log::{Control, Disposition, Operation, ShellAction, ShellInput, UiAction},
    shared::file::open_candidate,
};

use super::preview::{FILE_BYTES_CEILING, FileKind};

pub fn path(data_root: &Path) -> PathBuf {
    data_root.join("workbench-hd").join("FactoryPresets.bun")
}

/// Read the optional factory bundle and validate it with the shared WB2B
/// preview reader. The returned names retain bank and slot order.
pub fn load(
    path: &Path,
    operation: &Operation,
    input: ShellInput,
) -> Result<Option<Vec<String>>, String> {
    let result = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        _ => open_candidate(path, FILE_BYTES_CEILING).and_then(|bytes| {
            FileKind::Bundle
                .read_names(&bytes)
                .map(Some)
                .map_err(|error| format!("{}: {error}", path.display()))
        }),
    };
    operation.ui(
        Control::ShellCommand,
        UiAction::ShellCommand {
            id: ShellAction::LoadWb2Factory,
            input,
        },
        match &result {
            Ok(Some(_)) => Disposition::Applied,
            Ok(None) => Disposition::NoOp,
            Err(_) => Disposition::Failed,
        },
    );
    if result.is_err() {
        operation.finished(false);
    }
    result
}
