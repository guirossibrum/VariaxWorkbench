use crate::preset::legacy_text_issue;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{collections::BTreeSet, ffi::OsString, fs, io::Write};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub default_author: String,
    pub artwork: Option<OsString>,
    pub body_definitions: Option<OsString>,
    #[serde(rename = "show_help_on_startup")]
    legacy_startup_help: bool,
    pub double_click_opens_editor: bool,
    pub library_home: Option<OsString>,
    pub podxt_installed_packs: u8,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    optional_dialogs: BTreeSet<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            default_author: String::new(),
            artwork: None,
            body_definitions: None,
            legacy_startup_help: true,
            double_click_opens_editor: true,
            library_home: None,
            podxt_installed_packs: 0,
            optional_dialogs: BTreeSet::new(),
        }
    }
}

impl Preferences {
    /// Stored value for the General preferences CLI JSON schema 1.
    pub fn legacy_startup_help(&self) -> bool {
        self.legacy_startup_help
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorFamily {
    Variax,
    Podxt,
}

impl EditorFamily {
    pub fn id(self) -> &'static str {
        match self {
            Self::Variax => "variax",
            Self::Podxt => "podxt",
        }
    }

    pub fn settings_path(self, editor_preferences: &Path) -> PathBuf {
        match self {
            Self::Variax => settings_path(editor_preferences),
            Self::Podxt => editor_preferences.with_file_name("podxt-preferences.json"),
        }
    }

    pub fn library_home(self, settings: &Preferences) -> Option<PathBuf> {
        if let Some(path) = &settings.library_home {
            return Some(PathBuf::from(path));
        }
        let folder = match self {
            Self::Variax => "Variax Workbench",
            Self::Podxt => "Line 6 Edit",
        };
        let documents = absolute_env("XDG_DOCUMENTS_DIR").or_else(|| {
            absolute_env(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|home| home.join("Documents"))
        });
        documents.map(|documents| documents.join("Line 6").join("Tones").join(folder))
    }
}

#[derive(Default)]
pub struct GeneralChanges {
    pub default_author: Option<String>,
    pub double_click_opens_editor: Option<bool>,
    pub library_home: Option<PathBuf>,
}

pub fn save_general(
    path: &Path,
    family: EditorFamily,
    changes: GeneralChanges,
) -> Result<(), String> {
    if let Some(author) = &changes.default_author {
        if family == EditorFamily::Variax {
            if let Some(error) = legacy_text_issue(author, false) {
                return Err(error.into());
            }
        } else if author.contains('\0') {
            return Err("The default author cannot contain NUL.".into());
        }
    }
    if let Some(home) = &changes.library_home
        && (!home.is_absolute() || !home.is_dir())
    {
        return Err("Choose an existing home directory.".into());
    }
    update(&family.settings_path(path), |settings| {
        if let Some(author) = changes.default_author {
            settings.default_author = author;
        }
        if let Some(opens) = changes.double_click_opens_editor {
            settings.double_click_opens_editor = opens;
        }
        if let Some(home) = changes.library_home {
            settings.library_home = Some(home.into_os_string());
        }
    })
}

pub fn optional_dialog_hidden(path: &Path, family: EditorFamily, key: &str) -> bool {
    load(&family.settings_path(path)).is_ok_and(|settings| settings.optional_dialogs.contains(key))
}

pub fn set_optional_dialog_hidden(
    path: &Path,
    family: EditorFamily,
    key: &str,
    hidden: bool,
) -> Result<(), String> {
    update(&family.settings_path(path), |settings| {
        if hidden {
            settings.optional_dialogs.insert(key.to_owned());
        } else {
            settings.optional_dialogs.remove(key);
        }
    })
}

pub fn clear_optional_dialogs(path: &Path, family: EditorFamily) -> Result<(), String> {
    update(&family.settings_path(path), |settings| {
        settings.optional_dialogs.clear()
    })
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
    if path.file_name() == Some(std::ffi::OsStr::new("variax-preferences.json"))
        && let Some(error) = legacy_text_issue(&preferences.default_author, false)
    {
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

/// Remember an already-observed PODxt pack mask for a later editor session.
pub fn remember_podxt_packs(editor_preferences: &Path, packs: u8) -> Result<(), String> {
    update(
        &EditorFamily::Podxt.settings_path(editor_preferences),
        |settings| {
            settings.podxt_installed_packs = packs;
        },
    )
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
    let root = absolute_env("VARIAX_WORKBENCH_DATA_DIR")
        .unwrap_or_else(|| platform_data_root(absolute_env));
    #[cfg(debug_assertions)]
    crate::test_path_guard::check(&root);
    root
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

#[cfg(test)]
mod general_tests {
    use super::*;

    #[test]
    fn general_preferences_preserve_legacy_values_and_are_scoped_per_family() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("editor-preferences.txt");
        let variax = EditorFamily::Variax.settings_path(&path);
        fs::write(
            &variax,
            br#"{"default_author":"Existing author","optional_dialogs":["translation_warning"],"show_help_on_startup":false,"last_help_version":"0.1"}"#,
        )
        .unwrap();
        let legacy = load(&variax).unwrap();
        assert!(!legacy.legacy_startup_help());
        assert!(legacy.double_click_opens_editor);
        assert_eq!(legacy.default_author, "Existing author");

        for family in [EditorFamily::Podxt, EditorFamily::Variax] {
            save_general(
                &path,
                family,
                GeneralChanges {
                    double_click_opens_editor: Some(false),
                    library_home: Some(dir.path().to_owned()),
                    ..GeneralChanges::default()
                },
            )
            .unwrap();
            let restarted = load(&family.settings_path(&path)).unwrap();
            assert_eq!(
                restarted.legacy_startup_help(),
                family == EditorFamily::Podxt
            );
            assert!(!restarted.double_click_opens_editor);
            assert_eq!(family.library_home(&restarted).as_deref(), Some(dir.path()));
        }

        clear_optional_dialogs(&path, EditorFamily::Variax).unwrap();
        let after_reset = load(&variax).unwrap();
        assert!(after_reset.optional_dialogs.is_empty());
        assert!(!after_reset.double_click_opens_editor);
        assert_eq!(after_reset.default_author, "Existing author");
        assert!(
            load(&EditorFamily::Podxt.settings_path(&path))
                .unwrap()
                .default_author
                .is_empty()
        );
    }
    #[test]
    fn podxt_pack_mask_round_trips_without_changing_other_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("editor-preferences.txt");
        let pod = EditorFamily::Podxt.settings_path(&path);
        assert_eq!(load(&pod).unwrap().podxt_installed_packs, 0);
        save_general(
            &path,
            EditorFamily::Podxt,
            GeneralChanges {
                default_author: Some("Author".into()),
                ..GeneralChanges::default()
            },
        )
        .unwrap();
        remember_podxt_packs(&path, 0x8d).unwrap();
        let reopened = load(&pod).unwrap();
        assert_eq!(reopened.podxt_installed_packs, 0x8d);
        assert_eq!(reopened.default_author, "Author");
        assert_eq!(
            load(&EditorFamily::Variax.settings_path(&path))
                .unwrap()
                .podxt_installed_packs,
            0
        );
    }
}
