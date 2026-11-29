// Desktop unit tests live in the library test harness.
#![cfg(not(test))]

mod cli;
#[cfg(feature = "gui")]
#[path = "gui.rs"]
mod editor;
#[cfg(feature = "gui")]
#[path = "../app/launcher.rs"]
mod launcher;

#[cfg(feature = "gui")]
pub(crate) use variax_workbench::{APP_VERSION, BUILD_NUMBER};

use std::{env, ffi::OsString, process::ExitCode};
use variax_workbench::{
    cli_actions::{Command, WorkbenchCommand},
    cli_output::CommandError,
};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let command = Command::resolve(&args);
    let result = if command == Some(Command::Workbench(WorkbenchCommand::Gui)) {
        launch_gui(args.into_iter().skip(1))
    } else {
        // The debug coefficient/parser frames exceed the Windows main-thread stack.
        // Keep the CLI's bounded workspace independent of the platform default.
        std::thread::Builder::new()
            .name("variax-offline-command".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || cli::run(command, args))
            .map_err(|error| CommandError::from(format!("cannot start command worker: {error}")))
            .and_then(|worker| {
                worker
                    .join()
                    .map_err(|_| CommandError::from("command worker panicked"))
            })
            .and_then(|result| result)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.is_broken_pipe() => ExitCode::SUCCESS,
        Err(error) => {
            if !error.reported {
                eprintln!("{}", error.detail);
            }
            ExitCode::from(error.status.exit_code())
        }
    }
}

#[cfg(feature = "gui")]
fn launch_gui(args: impl Iterator<Item = OsString>) -> Result<(), CommandError> {
    let args: Vec<_> = args
        .map(|arg| {
            arg.into_string()
                .map_err(|_| CommandError::usage("GUI arguments must be valid Unicode."))
        })
        .collect::<Result<_, _>>()?;
    launcher::launch(args)
}

#[cfg(not(feature = "gui"))]
fn launch_gui(_args: impl Iterator<Item = OsString>) -> Result<(), CommandError> {
    Err(CommandError::refused(
        "GUI unavailable in this build. Build with the gui feature to use this command.",
    ))
}
