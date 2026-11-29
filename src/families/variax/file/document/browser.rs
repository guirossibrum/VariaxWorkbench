//! Local file navigation shared by the Variax librarian and the CLI session.
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

mod platform;

pub struct LibraryDirectory {
    home: PathBuf,
    current: PathBuf,
}

pub struct LibraryEntry {
    pub path: PathBuf,
    pub directory: bool,
}

impl LibraryDirectory {
    pub fn new(home: PathBuf) -> Self {
        Self {
            current: home.clone(),
            home,
        }
    }

    pub fn current(&self) -> &Path {
        &self.current
    }

    pub fn set_home(&mut self, home: PathBuf) {
        self.home = home;
    }

    pub fn go_home(&mut self) -> Result<(), String> {
        self.go_to(self.home.clone())
    }

    pub fn go_to(&mut self, path: PathBuf) -> Result<(), String> {
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        fs::read_dir(&path).map_err(|error| error.to_string())?;
        self.current = path;
        Ok(())
    }

    pub fn entries(&self) -> Result<Vec<LibraryEntry>, String> {
        let entries = fs::read_dir(&self.current).map_err(|error| error.to_string())?;
        let mut visible = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            let path = entry.path();
            if kind.is_dir() || kind.is_file() && is_library_file(&path) {
                visible.push(LibraryEntry {
                    path,
                    directory: kind.is_dir(),
                });
            }
        }
        visible.sort_by(|left, right| {
            right
                .directory
                .cmp(&left.directory)
                .then_with(|| left.path.cmp(&right.path))
        });
        Ok(visible)
    }

    pub fn create_folder(&self, name: &str) -> Result<(), String> {
        let path = self.current.join(valid_name(name)?);
        fs::create_dir(path).map_err(|error| error.to_string())
    }

    pub fn rename(&self, path: &Path, name: &str) -> Result<PathBuf, String> {
        let directory = self.check_item(path)?;
        let destination = self.current.join(valid_name(name)?);
        let destination = if directory {
            destination
        } else {
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .expect("Workbench file extension");
            super::with_file_extension(destination, extension)
        };
        if destination != path {
            platform::rename(path, &destination)?;
        }
        Ok(destination)
    }

    pub fn delete(&self, paths: &[PathBuf]) -> Result<(), String> {
        let items = paths
            .iter()
            .map(|path| self.check_item(path).map(|directory| (path, directory)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut errors = Vec::new();
        for (path, directory) in items {
            if let Err(error) = platform::trash(path, directory) {
                errors.push(format!("{}: {error}", path.display()));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }

    fn check_item(&self, path: &Path) -> Result<bool, String> {
        if path.parent() != Some(self.current()) {
            return Err("Select a file or folder in the current library directory.".into());
        }
        let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
        if metadata.is_dir() {
            Ok(true)
        } else if metadata.is_file() && is_library_file(path) {
            Ok(false)
        } else {
            Err("Select a Workbench file or a folder.".into())
        }
    }
}

fn valid_name(name: &str) -> Result<&str, String> {
    let mut components = Path::new(name).components();
    if let Some(Component::Normal(component)) = components.next()
        && component == name
        && components.next().is_none()
        && !name.trim().is_empty()
    {
        Ok(name)
    } else {
        Err("Enter a folder name without path separators.".into())
    }
}

pub fn is_library_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["vwm", "vwb", "l6c"]
            .iter()
            .any(|kind| extension.eq_ignore_ascii_case(kind))
    })
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn navigation_and_rename_preserve_native_sources_and_refuse_collisions() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("First.vwm");
        let other = temp.path().join("Second.vwm");
        fs::write(&source, b"first fixture").unwrap();
        fs::write(&other, b"second fixture").unwrap();
        fs::write(temp.path().join("ignore.txt"), b"unrelated").unwrap();
        let mut view = LibraryDirectory::new(temp.path().to_owned());
        view.go_home().unwrap();
        view.create_folder("Session").unwrap();
        assert_eq!(view.entries().unwrap().len(), 3);
        assert!(view.create_folder("../outside").is_err());
        assert!(view.rename(&source, "Second").is_err());
        assert_eq!(fs::read(&other).unwrap(), b"second fixture");
        let renamed = view.rename(&source, "Encore").unwrap();
        assert_eq!(renamed, temp.path().join("Encore.vwm"));
        assert_eq!(fs::read(renamed).unwrap(), b"first fixture");
        assert!(!source.exists());
        view.go_to(temp.path().join("Session")).unwrap();
        assert!(view.entries().unwrap().is_empty());
        assert!(view.delete(std::slice::from_ref(&other)).is_err());
        assert!(other.is_file());
        view.go_home().unwrap();
        assert_eq!(view.current(), temp.path());
    }
}
