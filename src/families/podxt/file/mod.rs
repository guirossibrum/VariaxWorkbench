#![forbid(unsafe_code)]
//! Guitar XT tone files and PODxt Live banks.
use crate::shared::document;
use crate::shared::file::{PathFacts, ToneError};
use crate::shared::iff as preset;
use std::io::Read;
use std::{ops::Range, path::Path};

mod bank;
mod bass_collection;
mod controls;
mod draft;
mod edit;
mod history;
mod iff_edit;
mod library;
mod library_delete;
mod metadata;
mod mixed_view;
mod model_packs;
mod parameters;
mod startup;
#[cfg(test)]
pub(crate) mod tests;
mod tone;

pub use bank::*;
pub use bass_collection::*;
pub use controls::*;
pub use draft::*;
pub use history::*;
pub use library::*;
pub use library_delete::*;
pub use metadata::*;
pub use mixed_view::*;
pub use model_packs::{podxt_model_is_installed, podxt_model_pack};
pub use parameters::*;
pub use startup::*;
pub use tone::*;

/// Read an offline document using the same bounded input path for the editor and CLI.
pub fn read_podxt_file(path: &Path) -> Result<Vec<u8>, ToneError> {
    read_regular_bundle(crate::path_facts(path), || {
        let file = std::fs::File::open(path)?;
        let metadata = file.metadata()?;
        Ok((
            PathFacts {
                regular_file: metadata.is_file(),
                len: metadata.len(),
            },
            file,
        ))
    })
}

/// List the supported filename candidates shown by the offline Tone Locker.
pub fn list_podxt_files(directory: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut files: Vec<_> = std::fs::read_dir(directory)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ["l6t", "tone", "l6a", "l6s", "l6f", "l6b", "l6c", "vwb"]
                        .iter()
                        .any(|kind| ext.eq_ignore_ascii_case(kind))
                })
        })
        .collect();
    sort_podxt_paths(&mut files, false);
    Ok(files)
}

/// Match the file browser's name or extension ordering without touching files.
pub fn sort_podxt_paths(paths: &mut [std::path::PathBuf], by_type: bool) {
    paths.sort_by_key(|path| {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let extension = if by_type {
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
        } else {
            String::new()
        };
        (extension, name)
    });
}
