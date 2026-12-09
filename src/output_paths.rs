//! Default folders for user-visible Workbench and Rig Check output.

use std::path::{Path, PathBuf};

pub fn rig_check_root() -> Option<PathBuf> {
    let root = root_for_platform(cfg!(windows), crate::variax_preferences::absolute_env);
    #[cfg(debug_assertions)]
    if let Some(root) = &root {
        crate::test_path_guard::check(&root.join("log"));
    }
    root
}

fn root_for_platform(windows: bool, absolute: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let home = if windows { "USERPROFILE" } else { "HOME" };
    let documents = (!windows)
        .then(|| absolute("XDG_DOCUMENTS_DIR"))
        .flatten()
        .or_else(|| absolute(home).map(|home| home.join("Documents")))?;
    Some(documents.join("Rig Check"))
}

pub fn backup() -> Option<PathBuf> {
    rig_check_root().map(|root| root.join("backup"))
}

pub fn log() -> Option<PathBuf> {
    rig_check_root().map(|root| root.join("log"))
}

pub fn rig_check_log() -> Option<PathBuf> {
    log().map(|root| root.join("rig-check"))
}

pub fn report() -> Option<PathBuf> {
    rig_check_root().map(|root| root.join("report"))
}

pub fn log_exports() -> Option<PathBuf> {
    log().map(|root| root.join("export"))
}

pub fn device_check_reports() -> Option<PathBuf> {
    report().map(|root| root.join("device-check"))
}

pub fn report_copies() -> Option<PathBuf> {
    report().map(|root| root.join("copy"))
}

pub fn file_copies() -> Option<PathBuf> {
    rig_check_root().map(|root| root.join("copy"))
}

/// Prepare a suggested picker folder. The native picker can still open
/// without a starting directory if this folder is unavailable.
pub fn picker_directory(folder: Option<PathBuf>) -> Option<PathBuf> {
    folder.filter(|path| std::fs::create_dir_all(path).is_ok())
}

pub(crate) fn legacy_loose_reports(report_dir: &Path) -> Option<&Path> {
    let parent = report_dir.parent()?;
    (report_dir.file_name()? == "report" && parent.file_name()? == "Rig Check").then_some(parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_root_uses_home_on_unix_and_userprofile_on_windows() {
        let unix = tempfile::tempdir().unwrap();
        let windows = tempfile::tempdir().unwrap();
        let read = |key: &str| match key {
            "HOME" => Some(unix.path().to_owned()),
            "USERPROFILE" => Some(windows.path().to_owned()),
            _ => None,
        };
        assert_eq!(
            root_for_platform(false, read),
            Some(unix.path().join("Documents/Rig Check"))
        );
        assert_eq!(
            root_for_platform(true, read),
            Some(windows.path().join("Documents/Rig Check"))
        );
    }

    #[test]
    fn default_export_folders_accept_new_copies_inside_temporary_documents() {
        const FIXTURE: &str = "VARIAX_TEST_OUTPUT_HOME";
        if let Some(home) = std::env::var_os(FIXTURE).map(PathBuf::from) {
            let root = home.join("Documents/Rig Check");
            for (directory, relative) in [
                (backup(), "backup"),
                (log_exports(), "log/export"),
                (device_check_reports(), "report/device-check"),
                (report_copies(), "report/copy"),
                (file_copies(), "copy"),
            ] {
                let directory = picker_directory(directory).unwrap();
                assert_eq!(directory, root.join(relative));
                let path = directory.join("copy.txt");
                crate::document::save_new(&path, b"fixture").unwrap();
                assert_eq!(std::fs::read(path).unwrap(), b"fixture");
            }
            return;
        }

        let home = tempfile::tempdir().unwrap();
        let name = std::thread::current();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name.name().unwrap()])
            .env(FIXTURE, home.path())
            .env(
                if cfg!(windows) { "USERPROFILE" } else { "HOME" },
                home.path(),
            )
            .env_remove("XDG_DOCUMENTS_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    }
}
