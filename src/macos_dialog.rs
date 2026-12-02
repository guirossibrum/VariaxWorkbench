//! Catalina-compatible Finder-style dialogs through macOS Standard Additions.

use std::ffi::OsStr;
use std::path::PathBuf;

pub enum Dialog {
    Open,
    OpenIn(PathBuf),
    Folder,
    Save(String),
    SaveIn { name: String, dir: PathBuf },
}

impl Dialog {
    pub fn save_in(name: String, directory: Option<PathBuf>) -> Self {
        match directory {
            Some(dir) => Self::SaveIn { name, dir },
            None => Self::Save(name),
        }
    }

    pub fn select(self) -> Option<PathBuf> {
        let (action, arguments): (_, &[&OsStr]) = match &self {
            Self::Open => ("choose file", &[]),
            Self::OpenIn(dir) => (
                "choose file default location (POSIX file (item 1 of argv) as alias)",
                &[dir.as_os_str()],
            ),
            Self::Folder => ("choose folder", &[]),
            Self::Save(name) => (
                "choose file name default name (item 1 of argv)",
                &[OsStr::new(name)],
            ),
            Self::SaveIn { name, dir } => (
                "choose file name default name (item 1 of argv) default location (POSIX file (item 2 of argv) as alias)",
                &[OsStr::new(name), dir.as_os_str()],
            ),
        };
        let script = format!(
            "on run argv\nactivate\nset chosenPath to {action}\nreturn POSIX path of chosenPath\nend run"
        );
        let output = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script, "--"])
            .args(arguments)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let path = String::from_utf8(output.stdout).ok()?;
        let path = path.strip_suffix('\n').unwrap_or(&path);
        (!path.is_empty()).then(|| PathBuf::from(path))
    }
}
