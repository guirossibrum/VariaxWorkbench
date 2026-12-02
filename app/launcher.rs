use variax_workbench::{cli_output::CommandError, output, outputln, session_log};

// Keep one discoverable marker in every thin Workbench executable. The
// metadata command and static package check read these same compiled bytes.
static LOG_DEFAULT: &str = match session_log::DEFAULT_LEVEL {
    session_log::Severity::Trace => "Variax Workbench log default v1: TRACE\n",
    session_log::Severity::Error => "Variax Workbench log default v1: ERROR\n",
    _ => panic!("Unsupported package default log level"),
};

pub(crate) fn launch(arguments: impl IntoIterator<Item = String>) -> Result<(), CommandError> {
    let title = variax_workbench::app_title();
    let arguments: Vec<_> = arguments
        .into_iter()
        .filter(|arg| !cfg!(target_os = "macos") || !arg.starts_with("-psn_"))
        .collect();
    if arguments == ["--log-default-level"] {
        let metadata = std::hint::black_box(LOG_DEFAULT);
        return output!(
            "{}",
            metadata.split_once(": ").expect("compiled log default").1
        );
    }
    if arguments == ["--version"] {
        return outputln!("{title}");
    }
    if arguments
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        return outputln!("{}", crate::editor::USAGE);
    }
    let logging = (!cfg!(test))
        .then(|| session_log::start(variax_workbench::output_paths::log()))
        .flatten();
    let result = crate::editor::run(&title, arguments);
    if logging.is_some()
        && result.is_err()
        && let Some(log) = session_log::current()
    {
        log.gui_startup_failed();
    }
    result.map_err(|error| error.to_string().into())
}
