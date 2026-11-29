// Desktop unit tests live in the library test harness.
#![cfg(not(test))]

#[path = "../src/gui.rs"]
mod editor;
mod launcher;

pub(crate) use variax_workbench::{APP_VERSION, BUILD_NUMBER};

fn main() -> Result<(), variax_workbench::cli_output::CommandError> {
    match launcher::launch(std::env::args().skip(1)) {
        Err(error) if error.is_broken_pipe() => Ok(()),
        result => result,
    }
}
