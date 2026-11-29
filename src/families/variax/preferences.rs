use crate::preset::legacy_text_issue;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{ffi::OsString, fs, io::Write};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub default_author: String,
    pub artwork: Option<OsString>,
    pub body_definitions: Option<OsString>,
}

pub fn settings_path(editor_preferences: &Path) -> PathBuf {
    editor_preferences.with_file_name("variax-preferences.json")
}

pub fn load(path: &Path) -> Result<Preferences, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Preferences::default());
        }
        Err(error) => return Err(format!("Could not read Variax preferences: {error}")),
    };
    let preferences: Preferences = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Could not read Variax preferences: {error}"))?;
    if let Some(error) = legacy_text_issue(&preferences.default_author, false) {
        return Err(format!("Invalid Variax default author. {error}"));
    }
    Ok(preferences)
}

fn update(path: &Path, change: impl FnOnce(&mut Preferences)) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    // Lock a separate file so replacing the settings file cannot release
    // another window's lock halfway through a read-modify-write.
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_extension("lock"))
        .map_err(|error| error.to_string())?;
    lock.try_lock().map_err(|error| error.to_string())?;
    let mut preferences = load(path)?;
    change(&mut preferences);
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    serde_json::to_writer_pretty(&mut temporary, &preferences)
        .map_err(|error| error.to_string())?;
    temporary
        .write_all(b"\n")
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    temporary
        .persist(path)
        .map_err(|error| error.error.to_string())?;
    Ok(())
}

pub fn save_author(editor_preferences: &Path, author: &str) -> Result<(), String> {
    if let Some(error) = legacy_text_issue(author, false) {
        return Err(error.into());
    }
    update(&settings_path(editor_preferences), |prefs| {
        author.clone_into(&mut prefs.default_author);
    })
}

pub fn remember_body_definitions(editor_preferences: &Path, folder: &Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err("Choose the Workbench body definitions folder.".into());
    }
    update(&settings_path(editor_preferences), |prefs| {
        prefs.body_definitions = Some(folder.as_os_str().to_os_string());
    })
}

pub fn remember_artwork(editor_preferences: &Path, folder: &Path) -> Result<(), String> {
    update(&settings_path(editor_preferences), |prefs| {
        prefs.artwork = Some(folder.as_os_str().to_os_string());
    })
}

pub fn default_artwork_from_checkout(installed: PathBuf, checkout: &Path) -> PathBuf {
    let extracted = checkout.join("assets/original-ui/modules/variax/editor/images");
    if !installed.is_dir() && extracted.is_dir() {
        return extracted;
    }
    installed
}

pub fn absolute_env(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

pub fn default_data_root() -> PathBuf {
    absolute_env("VARIAX_WORKBENCH_DATA_DIR").unwrap_or_else(|| platform_data_root(absolute_env))
}

fn platform_data_root(absolute_env: impl Fn(&str) -> Option<PathBuf>) -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(path) = absolute_env("LOCALAPPDATA") {
        return path.join("VariaxWorkbench");
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    if let Some(path) = absolute_env("XDG_DATA_HOME") {
        return path.join("variax-workbench");
    }
    if let Some(home) = absolute_env("HOME") {
        #[cfg(target_os = "macos")]
        return home.join("Library/Application Support/VariaxWorkbench");
        #[cfg(not(target_os = "macos"))]
        return home.join(".local/share/variax-workbench");
    }
    // This is only an optional artwork lookup; never create or write this path.
    std::env::temp_dir().join("variax-workbench")
}
