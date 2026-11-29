use std::path::Path;
use variax_workbench::{document::save_new_from, open_regular_file, path_facts};

pub(super) fn copy(input: &Path, output: &Path) -> Result<(), String> {
    let input_error = |error: std::io::Error| format!("{}: {error}", input.display());
    if !path_facts(input).map_err(input_error)?.regular_file {
        return Err(format!("{}: input must be a regular file", input.display()));
    }
    let source = open_regular_file(input).map_err(input_error)?;
    save_new_from(output, source)
}

pub(super) fn cancelled() -> Result<(), variax_workbench::cli_output::CommandError> {
    Err(variax_workbench::cli_output::CommandError::cancelled(
        "Cancelled.",
    ))
}
