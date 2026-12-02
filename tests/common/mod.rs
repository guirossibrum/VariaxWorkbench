use std::{path::Path, process::Command};

/// Build a Cargo binary command with a data root owned by the caller's
/// temporary fixture. Keep that fixture alive until the child has exited.
macro_rules! workbench_command {
    ($binary:literal, $root:expr) => {
        $crate::common::isolated_command(env!(concat!("CARGO_BIN_EXE_", $binary)), $root)
    };
}

pub(crate) use workbench_command;

pub(crate) fn isolated_command(executable: &str, root: impl AsRef<Path>) -> Command {
    let root = std::path::absolute(root).expect("absolute temporary data directory");
    let mut command = Command::new(executable);
    command.env("VARIAX_WORKBENCH_DATA_DIR", &root);
    let home = root.join("test-home");
    #[cfg(target_os = "windows")]
    command.env("USERPROFILE", home);
    #[cfg(target_os = "macos")]
    command.env("HOME", home).env_remove("XDG_DOCUMENTS_DIR");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    command.env("XDG_DOCUMENTS_DIR", home.join("Documents"));

    // Keep the native fallback inside the fixture too. The app override
    // takes precedence, so tests can assert against the same path on each OS.
    #[cfg(not(target_os = "macos"))]
    let fallback = root.join("platform-data");
    #[cfg(target_os = "windows")]
    command.env("LOCALAPPDATA", fallback);
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    command.env("XDG_DATA_HOME", fallback);

    command
}
