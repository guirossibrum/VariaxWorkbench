//! Atomic non-overwriting saves for editor copies.
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

pub fn save_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    save_new_from(path, bytes)
}

pub fn save_new_from(path: &Path, mut source: impl Read) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    io::copy(&mut source, &mut temporary).map_err(|e| e.to_string())?;
    temporary.as_file().sync_all().map_err(|e| e.to_string())?;
    temporary
        .persist_noclobber(path)
        .map_err(|e| format!("{}: {}", path.display(), e.error))?;
    Ok(())
}

/// Save the original selection as individual copies. A competing save claims
/// its chosen name atomically and the next numbered name remains available.
pub(crate) fn save_named_copies<'a>(
    directory: &Path,
    extension: &str,
    entries: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Vec<PathBuf>, String> {
    use std::io::Write;
    entries
        .into_iter()
        .map(|(name, bytes)| {
            let stem: String = name
                .chars()
                .map(|ch| {
                    if ch.is_control() || "/\\:*?\"<>|".contains(ch) {
                        '_'
                    } else {
                        ch
                    }
                })
                .collect();
            let stem = stem.trim_matches([' ', '.']);
            let stem = if stem.is_empty() { "(unnamed)" } else { stem };

            let mut temporary =
                tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
            temporary
                .write_all(bytes)
                .map_err(|error| error.to_string())?;
            temporary
                .as_file()
                .sync_all()
                .map_err(|error| error.to_string())?;
            for index in 0.. {
                let file = if index == 0 {
                    format!("{stem}.{extension}")
                } else {
                    format!("{stem} ({index}).{extension}")
                };
                let path = directory.join(file);
                match temporary.persist_noclobber(&path) {
                    Ok(_) => return Ok(path),
                    Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                        temporary = error.file;
                    }
                    Err(error) => return Err(format!("{}: {}", path.display(), error.error)),
                }
            }
            unreachable!("unbounded sequence")
        })
        .collect()
}

/// Replace a regular editor source after verifying the current bytes.
pub(crate) fn save_open(path: &Path, saved: &[u8], bytes: &[u8]) -> Result<(), String> {
    use std::{fs, io::Write};

    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    let canonical = path.canonicalize().map_err(|error| error.to_string())?;
    let protected = [path, canonical.as_path()].into_iter().any(|location| {
        location.ancestors().skip(1).any(|directory| {
            directory.join("MANIFEST.sha256").exists()
                || directory.file_name().is_some_and(|name| {
                    matches!(
                        name.to_ascii_lowercase().to_str(),
                        Some(
                            "backup"
                                | "backups"
                                | "logs"
                                | "capture"
                                | "captures"
                                | "vendor"
                                | "firmware"
                        )
                    )
                })
        })
    });
    if protected || !metadata.is_file() || metadata.permissions().readonly() {
        return Err("Save requires a writable editor source outside protected folders.".into());
    }
    let parent = canonical.parent().expect("canonical source has a parent");
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    temporary
        .write_all(bytes)
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .set_permissions(metadata.permissions())
        .map_err(|error| error.to_string())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;

    let mut current = Vec::new();
    fs::File::open(&canonical)
        .and_then(|file| file.take(saved.len() as u64 + 1).read_to_end(&mut current))
        .map_err(|error| error.to_string())?;
    if current != saved {
        return Err("The original changed on disk. Use Save As to keep your edits.".into());
    }
    temporary
        .persist(canonical)
        .map_err(|error| error.to_string())?;
    Ok(())
}
