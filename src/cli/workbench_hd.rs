use std::{ffi::OsString, path::Path};

use variax_workbench::{
    cli_actions::WorkbenchCommand,
    cli_output::CommandError,
    outputln,
    session_log::{self, Endpoint, Operation, ShellInput},
    workbench_hd_bank_bundle::{BANKS_PER_BUNDLE, PRESETS_PER_BANK},
    workbench_hd_factory,
};

pub(super) fn factory(args: &[OsString]) -> Result<(), CommandError> {
    let [data_root] = args else {
        return Err(CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::Wb2Factory.spec().usage()
        )));
    };
    let _log = session_log::start(variax_workbench::output_paths::log());
    let operation = Operation::begin(Endpoint::Workbench);
    let path = workbench_hd_factory::path(Path::new(data_root));
    let Some(names) = workbench_hd_factory::load(&path, &operation, ShellInput::Cli)? else {
        return Err(CommandError::refused(format!(
            "No local Workbench HD factory bundle at {}.",
            path.display()
        )));
    };
    outputln!(
        "Workbench HD factory bundle: {BANKS_PER_BUNDLE} banks, {} presets.",
        names.len()
    )?;
    for (index, name) in names.iter().enumerate() {
        let bank = index / PRESETS_PER_BANK + 1;
        let slot = index % PRESETS_PER_BANK + 1;
        outputln!("preset\t{bank}\t{slot}\t{name:?}")?;
    }
    Ok(())
}
