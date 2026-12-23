use std::{ffi::OsString, io, path::Path};
use variax_workbench::cli_output::CommandError;
use variax_workbench::outputln;
use variax_workbench::{
    cli_actions::WorkbenchCommand,
    output_paths,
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
        (W::WindowsDriverStatus, []) => {
            use variax_workbench::windows_driver_status;
            let bindings = windows_driver_status::read().map_err(CommandError::refused)?;
            let _log = session_log::start(output_paths::log());
            let operation = session_log::Operation::begin(session_log::Endpoint::Workbench);
            windows_driver_status::record(&operation, &bindings);
            if bindings.is_empty() {
                outputln!("No supported Line 6 USB device is present.")?;
            }
            for binding in &bindings {
                outputln!("{}", windows_driver_status::describe(binding))?;
            }
        }
        (W::WindowsDriverSetup, [] | [_]) => {
            use variax_workbench::{windows_driver_setup as setup, windows_driver_status};
            let open = match args {
                [] => false,
                [flag] if flag == "--open-zadig" => true,
                _ => return Err(usage()),
            };
            setup::setup_available().map_err(CommandError::refused)?;
            let bindings = windows_driver_status::read().map_err(CommandError::refused)?;
            let _log = session_log::start(output_paths::log());
            let operation = session_log::Operation::begin(session_log::Endpoint::Workbench);
            windows_driver_status::record(&operation, &bindings);
            setup::record_check(&operation, &bindings);
            let check = setup::Check::new(&bindings);
            outputln!("{}", check.summary())?;
            let steps = check.steps();
            if !steps.is_empty() {
                outputln!("{}", setup::EFFECT)?;
                for (number, step) in steps.iter().enumerate() {
                    outputln!("{}. {step}", number + 1)?;
                }
            }
            setup::record_restore_guide(&operation);
            outputln!("To go back to the Line 6 driver:")?;
            for status in setup::restore_status(&bindings) {
                outputln!("{status}")?;
            }
            for (number, step) in setup::RESTORE_STEPS.iter().enumerate() {
                outputln!("{}. {step}", number + 1)?;
            }
            if open && !check.can_open_zadig() {
                return Err(CommandError::refused(
                    "Zadig is needed only for a listed connection without WinUSB.",
                ));
            }
            if open {
                let result = setup::open_zadig();
                setup::record_launch(&operation, &result);
                result.map_err(CommandError::refused)?;
                outputln!("Zadig is open.")?;
            }
        }
        (W::DiagnosticsStatus, []) => {
            let folder = output_paths::log();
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
            let folder = match root {
                Some(path) => session_log::data_root(Some(path))
                    .as_deref()
                    .map(session_log::legacy_log_folder),
                None => output_paths::log(),
            }
            .ok_or("Log folder unavailable.")?;
            if open {
                session_log::open_folder(&folder)
                    .map_err(|error| format!("Could not open log folder: {error}"))?;
            }
            if command == W::LogFolder {
                outputln!("{}", folder.display())?;
            } else {
                let mut files = listed_logs(&folder)?;
                if root.is_none() {
                    for previous in [
                        output_paths::previous_documents_log(),
                        session_log::default_data_root()
                            .as_deref()
                            .map(session_log::legacy_log_folder),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        if previous != folder {
                            files.extend(listed_logs(&previous)?);
                        }
                    }
                }
                files.sort_by(|left, right| {
                    left.file_name()
                        .cmp(&right.file_name())
                        .then(left.cmp(right))
                });
                files.dedup();
                for file in files {
                    outputln!("{}", file.display())?;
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

fn listed_logs(folder: &Path) -> Result<Vec<std::path::PathBuf>, CommandError> {
    match session_log::session_files(folder) {
        Ok(files) => Ok(files),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Could not list session logs: {error}").into()),
    }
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
