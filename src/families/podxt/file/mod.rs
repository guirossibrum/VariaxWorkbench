#![forbid(unsafe_code)]
//! PODxt Live tone and bank files.
use crate::shared::document;
use crate::shared::file::{PathFacts, ToneError};
use crate::shared::iff as preset;
use std::io::Read;
use std::{ops::Range, path::Path};

mod bank;
mod controls;
mod draft;
mod edit;
mod history;
mod iff_edit;
mod library;
mod metadata;
mod parameters;
mod practice;
mod startup;
#[cfg(test)]
pub(crate) mod tests;
mod tone;

pub use bank::*;
pub use controls::*;
pub use draft::*;
pub use history::*;
pub use library::*;
pub use metadata::*;
pub use parameters::*;
pub use practice::PracticeTone;
#[doc(hidden)]
pub use practice::{sample_amp_effects_tone, sample_pod_bundle, sample_stomp_model_tone};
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
    files.sort();
    Ok(files)
}
