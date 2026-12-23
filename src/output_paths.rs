//! Default folders for user-visible Workbench output.

use std::path::PathBuf;

const OUTPUT_ROOT: &str = "Variax Workbench";
const BACKUP_ROOT: &str = "Rig Check";

pub fn documents_output_root() -> Option<PathBuf> {
    let root = root_for_platform(cfg!(windows), crate::variax_preferences::absolute_env)?;
    #[cfg(debug_assertions)]
    crate::test_path_guard::check(&root.join("log"));
    Some(root)
}

fn root_for_platform(windows: bool, absolute: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    documents(windows, absolute).map(|documents| documents.join(OUTPUT_ROOT))
}

fn documents(windows: bool, absolute: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let home = if windows { "USERPROFILE" } else { "HOME" };
    (!windows)
        .then(|| absolute("XDG_DOCUMENTS_DIR"))
        .flatten()
        .or_else(|| absolute(home).map(|home| home.join("Documents")))
}

fn rig_check_folder(name: &str) -> Option<PathBuf> {
    let folder = documents(cfg!(windows), crate::variax_preferences::absolute_env)?
        .join(BACKUP_ROOT)
        .join(name);
    #[cfg(debug_assertions)]
    crate::test_path_guard::check(&folder);
    Some(folder)
}

pub fn backup() -> Option<PathBuf> {
    rig_check_folder("backup")
}

pub fn previous_documents_log() -> Option<PathBuf> {
    rig_check_folder("log")
}

pub fn log() -> Option<PathBuf> {
    documents_output_root().map(|root| root.join("log"))
}

pub fn report() -> Option<PathBuf> {
    documents_output_root().map(|root| root.join("report"))
}

pub fn log_exports() -> Option<PathBuf> {
    log().map(|root| root.join("export"))
}

pub fn device_check_reports() -> Option<PathBuf> {
    report().map(|root| root.join("device-check"))
}

pub fn file_copies() -> Option<PathBuf> {
    documents_output_root().map(|root| root.join("copy"))
}

/// Prepare a suggested picker folder. The native picker can still open
/// without a starting directory if this folder is unavailable.
pub fn picker_directory(folder: Option<PathBuf>) -> Option<PathBuf> {
    folder.filter(|path| std::fs::create_dir_all(path).is_ok())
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
            Some(unix.path().join("Documents/Variax Workbench"))
        );
        assert_eq!(
            root_for_platform(true, read),
            Some(windows.path().join("Documents/Variax Workbench"))
        );
    }

    #[test]
    fn default_export_folders_accept_new_copies_inside_temporary_documents() {
        const FIXTURE: &str = "VARIAX_TEST_OUTPUT_HOME";
        if let Some(home) = std::env::var_os(FIXTURE).map(PathBuf::from) {
            let documents = home.join("Documents");
            let root = documents.join("Variax Workbench");
            assert_eq!(backup(), Some(documents.join("Rig Check/backup")));
            assert_eq!(log(), Some(root.join("log")));
            assert_eq!(report(), Some(root.join("report")));
            assert_eq!(
                previous_documents_log(),
                Some(documents.join("Rig Check/log"))
            );
            for (directory, relative) in [
                (log_exports(), "log/export"),
                (device_check_reports(), "report/device-check"),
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
