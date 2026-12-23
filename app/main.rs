// Desktop unit tests live in the library test harness.
#![cfg(not(test))]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[path = "../src/gui.rs"]
mod editor;
mod launcher;

pub(crate) use variax_workbench::{APP_VERSION, BUILD_NUMBER};

fn main() -> Result<(), variax_workbench::cli_output::CommandError> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    #[cfg(all(windows, not(debug_assertions)))]
    if args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--version" | "--log-default-level" | "--help" | "-h"
        )
    }) {
        variax_workbench::windows_startup::attach_parent_console();
    }
    match launcher::launch(args) {
        Err(error) if error.is_broken_pipe() => Ok(()),
        #[cfg(windows)]
        Err(error) => {
            if let Some(status) = variax_workbench::session_log::status() {
                variax_workbench::windows_startup::show_failure(
                    "Variax Workbench",
                    &error.detail,
                    status.folder.as_deref(),
                );
            }
            Err(error)
        }
        result => result,
    }
}
