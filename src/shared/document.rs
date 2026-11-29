//! Atomic non-overwriting saves for editor copies.
use std::{
    io::{self, Read},
    path::Path,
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
