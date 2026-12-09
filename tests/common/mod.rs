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
    let temp = std::path::absolute(std::env::temp_dir()).expect("absolute temporary directory");
    assert!(
        root.starts_with(&temp) && root != temp,
        "test data must be inside a temporary fixture: {}",
        root.display()
    );
    assert!(
        !root
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir)),
        "test data path must not escape its fixture"
    );
    let existing = root
        .ancestors()
        .find(|path| path.exists())
        .expect("existing fixture ancestor");
    assert!(
        existing
            .canonicalize()
            .unwrap()
            .starts_with(temp.canonicalize().unwrap()),
        "test data must not escape the temporary directory through a symlink"
    );
    let mut command = Command::new(executable);
    command.env("VARIAX_TEST_FIXTURE_ROOT", existing);
    // User-installed Git wrappers may depend on the real HOME. Prefer the
    // system Git when a CLI test inspects a temporary repository on Linux.
    #[cfg(target_os = "linux")]
    {
        let mut paths = vec![std::path::PathBuf::from("/usr/bin")];
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        command.env("PATH", std::env::join_paths(paths).unwrap());
    }
    command.env("VARIAX_WORKBENCH_DATA_DIR", &root);
    let home = root.join("test-home");
    command.env("HOME", &home);
    command.env("XDG_CONFIG_HOME", root.join("config"));
    command.env("XDG_CACHE_HOME", root.join("cache"));
    command.env("XDG_STATE_HOME", root.join("state"));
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
