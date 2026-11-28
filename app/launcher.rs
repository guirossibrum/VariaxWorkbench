use std::path::PathBuf;
use variax_workbench::session_log;

pub(crate) use variax_workbench::BUILD_NUMBER;

pub(crate) const APP_VERSION: &str = if env!("CARGO_PKG_VERSION_MINOR").len() == 1 {
    concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ".0",
        env!("CARGO_PKG_VERSION_MINOR")
    )
} else {
    concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ".",
        env!("CARGO_PKG_VERSION_MINOR")
    )
};

// Keep one discoverable marker in every thin Workbench executable. The
// metadata command and static package check read these same compiled bytes.
static LOG_DEFAULT: &str = match session_log::DEFAULT_LEVEL {
    session_log::Severity::Trace => "Variax Workbench log default v1: TRACE\n",
    session_log::Severity::Error => "Variax Workbench log default v1: ERROR\n",
    _ => panic!("Unsupported package default log level"),
};

pub(crate) fn launch(arguments: impl IntoIterator<Item = String>) -> eframe::Result {
    let title = format!("Variax Workbench {APP_VERSION} (build {BUILD_NUMBER})");
    let arguments: Vec<_> = arguments
        .into_iter()
        .filter(|arg| !cfg!(target_os = "macos") || !arg.starts_with("-psn_"))
        .collect();
    if arguments == ["--log-default-level"] {
        let metadata = std::hint::black_box(LOG_DEFAULT);
        print!(
            "{}",
            metadata.split_once(": ").expect("compiled log default").1
        );
        return Ok(());
    }
    let metadata_only = arguments == ["--version"]
        || arguments
            .iter()
            .any(|arg| matches!(arg.as_str(), "--help" | "-h"));
    let logging = (!cfg!(test) && !metadata_only)
        .then(|| session_log::start(log_data_root(&arguments)))
        .flatten();
    let result = crate::editor::run(&title, arguments);
    if logging.is_some()
        && result.is_err()
        && let Some(log) = session_log::current()
    {
        log.gui_startup_failed();
    }
    result
}

fn log_data_root(arguments: &[String]) -> Option<PathBuf> {
    if let Some(data_root) = arguments.windows(2).rev().find_map(|pair| {
        (pair[0] == "--data-dir" && !pair[1].starts_with("--")).then(|| PathBuf::from(&pair[1]))
    }) {
        return if data_root.is_absolute() {
            Some(data_root)
        } else {
            std::env::current_dir().ok().map(|cwd| cwd.join(data_root))
        };
    }

    session_log::default_data_root()
}
