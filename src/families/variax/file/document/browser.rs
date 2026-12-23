//! Local file navigation shared by the Variax librarian and the CLI session.
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

mod platform;

pub struct LibraryDirectory {
    home: PathBuf,
    current: PathBuf,
    podxt: bool,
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
            podxt: false,
        }
    }

    /// File management for the PODxt librarian, using the same native adapters.
    pub fn podxt(home: PathBuf) -> Self {
        Self {
            current: home.clone(),
            home,
            podxt: true,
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
            if kind.is_dir() || kind.is_file() && self.accepts_file(&path) {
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
            if self.podxt
                && let Some(extension) = path.extension()
            {
                let mut name = destination.into_os_string();
                name.push(".");
                name.push(extension);
                PathBuf::from(name)
            } else {
                destination
            }
        } else {
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .expect("Workbench file extension");
            if self.podxt {
                let mut name = destination.into_os_string();
                name.push(".");
                name.push(extension);
                PathBuf::from(name)
            } else {
                super::with_file_extension(destination, extension)
            }
        };
        if destination != path {
            platform::rename(path, &destination)?;
        }
        Ok(destination)
    }

    pub fn delete(&self, paths: &[PathBuf]) -> Result<(), String> {
        self.delete_with(paths, platform::trash)
    }

    fn delete_with(
        &self,
        paths: &[PathBuf],
        mut trash: impl FnMut(&Path, bool) -> Result<(), String>,
    ) -> Result<(), String> {
        let items = paths
            .iter()
            .map(|path| self.check_item(path).map(|directory| (path, directory)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut errors = Vec::new();
        for (path, directory) in items {
            if let Err(error) = trash(path, directory) {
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
        if path.parent() != Some(self.current()) || path.file_name().is_none() {
            return Err("Select a file or folder in the current library directory.".into());
        }
        let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
        if metadata.is_dir() {
            Ok(true)
        } else if metadata.is_file() && self.accepts_file(path) {
            Ok(false)
        } else {
            Err("Select a Workbench file or a folder.".into())
        }
    }

    /// Check that a selected item belongs to this browser before acting on it.
    pub fn item_is_directory(&self, path: &Path) -> Result<bool, String> {
        self.check_item(path)
    }

    fn accepts_file(&self, path: &Path) -> bool {
        if self.podxt {
            path.extension().is_some_and(|extension| {
                ["l6t", "tone", "l6a", "l6s", "l6f", "l6b", "l6c", "vwb"]
                    .iter()
                    .any(|kind| extension.eq_ignore_ascii_case(kind))
            })
        } else {
            is_library_file(path)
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
    fn podxt_folder_rename_and_fake_trash_preserve_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let view = LibraryDirectory::podxt(temp.path().to_owned());
        view.create_folder("New Folder").unwrap();
        assert!(view.create_folder("New Folder").is_err());
        assert!(view.create_folder("../outside").is_err());
        let source = temp.path().join("source.l6c");
        let collision = temp.path().join("occupied.l6c");
        fs::write(&source, b"synthetic source").unwrap();
        fs::write(&collision, b"keep").unwrap();
        assert!(view.rename(&source, "occupied").is_err());
        assert_eq!(fs::read(&source).unwrap(), b"synthetic source");
        assert_eq!(fs::read(&collision).unwrap(), b"keep");
        let renamed = view.rename(&source, "renamed").unwrap();
        assert_eq!(fs::read(&renamed).unwrap(), b"synthetic source");
        let mut calls = Vec::new();
        view.delete_with(
            &[renamed.clone(), temp.path().join("New Folder")],
            |path, is_dir| {
                calls.push((path.to_owned(), is_dir));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            calls,
            [(renamed, false), (temp.path().join("New Folder"), true)]
        );
        assert!(
            view.delete_with(&[temp.path().join("../outside")], |_, _| panic!(
                "must refuse before trash"
            ))
            .is_err()
        );
        assert!(view.item_is_directory(&temp.path().join("..")).is_err());
    }

    #[test]
    fn navigation_and_rename_preserve_native_sources_and_refuse_collisions() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("Library");
        fs::create_dir(&home).unwrap();
        let alias = temp.path().join("Alias");
        std::os::unix::fs::symlink(&home, &alias).unwrap();
        fs::write(home.join("First.vwm"), b"first fixture").unwrap();
        fs::write(home.join("Second.vwm"), b"second fixture").unwrap();
        fs::write(home.join("ignore.txt"), b"unrelated").unwrap();

        // macOS temporary directories can have an aliased parent. Go Home
        // resolves it, and the browser supplies selections from that directory.
        let mut view = LibraryDirectory::new(alias);
        view.go_home().unwrap();
        let canonical_home = home.canonicalize().unwrap();
        assert_eq!(view.current(), canonical_home);
        view.create_folder("Session").unwrap();
        let paths: Vec<_> = view
            .entries()
            .unwrap()
            .into_iter()
            .map(|item| item.path)
            .collect();
        assert_eq!(
            paths,
            ["Session", "First.vwm", "Second.vwm"].map(|name| canonical_home.join(name))
        );
        let [session, source, other] = paths.as_slice() else {
            unreachable!("the browser returned three entries");
        };
        assert!(view.create_folder("../outside").is_err());
        assert!(view.rename(source, "Second").is_err());
        assert_eq!(fs::read(source).unwrap(), b"first fixture");
        assert_eq!(fs::read(other).unwrap(), b"second fixture");
        let renamed = view.rename(source, "Encore").unwrap();
        assert_eq!(renamed, canonical_home.join("Encore.vwm"));
        assert_eq!(fs::read(renamed).unwrap(), b"first fixture");
        assert!(!source.exists());
        view.go_to(session.clone()).unwrap();
        assert!(view.entries().unwrap().is_empty());
        assert!(
            view.delete_with(std::slice::from_ref(other), |_, _| panic!(
                "must refuse before trash"
            ))
            .is_err()
        );
        assert!(other.is_file());
        view.go_home().unwrap();
        assert_eq!(view.current(), canonical_home);
    }
}
