use std::{ffi::OsString, io, path::Path};
use variax_workbench::cli_output::CommandError;
use variax_workbench::outputln;
use variax_workbench::{
    cli_actions::WorkbenchCommand,
    session_log::{self, SelectedLogStatus, SinkState},
};

pub(super) fn run(command: WorkbenchCommand, args: &[OsString]) -> Result<(), CommandError> {
    use WorkbenchCommand as W;

    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            command.spec().usage()
        ))
    };
    match (command, args) {
        (W::Version, []) => outputln!("{}", variax_workbench::app_title())?,
        (W::LogDefaultLevel, []) => outputln!("{}", session_log::DEFAULT_LEVEL.label())?,
        (W::DiagnosticsStatus, []) => {
            let folder = session_log::data_root(None)
                .as_deref()
                .map(session_log::log_folder);
            outputln!("{}", session_log::status_message(None))?;
            outputln!(
                "Build default level: {}",
                session_log::DEFAULT_LEVEL.label()
            )?;
            outputln!(
                "Log folder: {}",
                folder
                    .as_deref()
                    .map_or("Unavailable".into(), Path::to_string_lossy),
            )?;
        }
        (W::DiagnosticsStatus, [flag, file]) if flag == "--log" && path_arg(file) => {
            inspect(Path::new(file))?;
        }
        (W::LogFolder | W::LogList, _) => {
            let (root, open) = match args {
                [] => (None, false),
                [flag, dir] if flag == "--data-dir" && path_arg(dir) => {
                    (Some(Path::new(dir)), false)
                }
                [flag] if flag == "--open" && command == W::LogFolder => (None, true),
                [data_flag, dir, open_flag]
                    if command == W::LogFolder
                        && data_flag == "--data-dir"
                        && path_arg(dir)
                        && open_flag == "--open" =>
                {
                    (Some(Path::new(dir)), true)
                }
                _ => return Err(usage()),
            };
            let root = session_log::data_root(root).ok_or("Log folder unavailable.")?;
            let folder = session_log::log_folder(&root);
            if open {
                session_log::open_folder(&folder)
                    .map_err(|error| format!("Could not open log folder: {error}"))?;
            }
            if command == W::LogFolder {
                outputln!("{}", folder.display())?;
            } else {
                match session_log::session_files(&folder) {
                    Ok(files) => {
                        for file in files {
                            outputln!("{}", file.display())?;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(format!("Could not list session logs: {error}").into());
                    }
                }
            }
        }
        (W::ExportSessionLog, [cancel]) if cancel == "--cancel" => return cancel_export(),
        (W::ExportSessionLog, [flag, file, cancel])
            if flag == "--log" && path_arg(file) && cancel == "--cancel" =>
        {
            return cancel_export();
        }
        (W::ExportSessionLog, [flag, file, output_flag, output])
            if flag == "--log"
                && path_arg(file)
                && output_flag == "--output"
                && path_arg(output) =>
        {
            let output = Path::new(output);
            session_log::export_selected(Path::new(file), output).map_err(|error| {
                if error.kind() == io::ErrorKind::WouldBlock {
                    "The session log is in use. Export it from the desktop or close the session first."
                        .into()
                } else {
                    session_log::export_error(error)
                }
            })?;
            outputln!("Session log exported to {}", output.display())?;
        }
        _ => return Err(usage()),
    }
    Ok(())
}

fn path_arg(value: &OsString) -> bool {
    !value.is_empty() && !value.as_encoded_bytes().starts_with(b"--")
}

fn inspect(path: &Path) -> Result<(), CommandError> {
    let status = session_log::inspect_selected(path)
        .map_err(|error| format!("Could not inspect session log {}: {error}", path.display()))?;
    outputln!("Selected file: {}", path.display())?;
    match status {
        SelectedLogStatus::InUse => outputln!("The session log is in use.")?,
        SelectedLogStatus::Snapshot {
            finished,
            size_limit,
        } => {
            if finished {
                outputln!("{}", session_log::status_message(Some(SinkState::Closed)))?;
            } else {
                outputln!("The session log has no recorded shutdown.")?;
            }
            if size_limit {
                outputln!(
                    "{}",
                    session_log::status_message(Some(SinkState::SizeLimit))
                )?;
            }
        }
    }
    Ok(())
}

fn cancel_export() -> Result<(), CommandError> {
    Err(CommandError::cancelled("Session log export canceled."))
}
