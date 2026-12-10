//! The offline file state shared by the PODxt editor and CLI session.

use super::*;

pub fn parse_podxt_draft(bytes: Vec<u8>) -> Result<(Library, Option<PodBundleLibrary>), ToneError> {
    if matches!(bytes.get(8..12), Some(b"L6BA" | b"L6CO")) {
        let bundle = PodBundleLibrary::parse(bytes)?;
        let library = podxt_bundle_tones(&bundle)?;
        Ok((library, Some(bundle)))
    } else {
        let mut library = Library::default();
        library.import_bytes(bytes)?;
        Ok((library, None))
    }
}

/// Parse one editor selection, recording when a compatible source was retagged.
pub fn parse_podxt_editor_draft(
    bytes: Vec<u8>,
) -> Result<(Library, Option<PodBundleLibrary>, bool), ToneError> {
    if matches!(bytes.get(8..12), Some(b"L6BA" | b"L6CO")) {
        let (library, bundle) = parse_podxt_draft(bytes)?;
        return Ok((library, bundle, false));
    }

    let (tone, retagged) = PodTone::import_editor_tone(bytes)?;
    let mut library = Library::default();
    library.import_tone(tone);
    // The original Live editor's registered controls read the selected
    // patch on open; their getters create any missing model/parameters.
    // Keep malformed or non-Live files open without guessing a repair.
    if library
        .tone(0)
        .is_some_and(|tone| tone.container() == ContainerKind::L6pa)
    {
        for key in super::SOURCE_INITIALIZED_CONTROLS {
            let _ = library.initialize_source_read(0, key);
        }
    }
    Ok((library, None, retagged))
}

/// Save an individual opened PODxt tone by replacing the eligible source atomically.
pub fn save_open_podxt_tone(
    library: &mut Library,
    index: usize,
    source: &Path,
    match_name: bool,
) -> Result<std::path::PathBuf, ToneError> {
    use crate::shared::file::{editor_save_target, replace_editor_file};
    let entry = library
        .tones
        .get(index)
        .ok_or_else(|| ToneError::format("Select a PODxt tone."))?;
    let canonical = editor_save_target(source).map_err(ToneError::format)?;
    let destination = if match_name {
        let extension = source
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("l6t");
        let destination =
            crate::document::matching_patch_path(source, entry.tone.name(), extension)
                .ok_or_else(|| ToneError::format("The tone and filename already match."))?;
        entry.tone.save_copy(&destination)?;
        destination
    } else {
        replace_editor_file(&canonical, &entry.saved, entry.tone.as_bytes())
            .map_err(ToneError::format)?;
        source.to_owned()
    };
    library.note_saved(index)?;
    Ok(destination)
}

pub fn save_open_podxt_bundle(
    bundle: &mut PodBundleLibrary,
    source: &Path,
) -> Result<(), ToneError> {
    use crate::shared::file::{editor_save_target, replace_editor_file};
    let path = editor_save_target(source).map_err(ToneError::format)?;
    replace_editor_file(&path, &bundle.saved, bundle.as_bytes()).map_err(ToneError::format)?;
    bundle.note_saved();
    Ok(())
}

pub fn save_open_podxt_draft_bundle(
    library: &mut Library,
    bundle: &mut PodBundleLibrary,
    source: &Path,
) -> Result<(), ToneError> {
    save_open_podxt_bundle(bundle, source)?;
    note_bundle_tones_saved(library);
    Ok(())
}

fn note_bundle_tones_saved(library: &mut Library) {
    for entry in &mut library.tones {
        entry.saved = entry.tone.as_bytes().to_vec();
        entry.clean = None;
        entry.applied_models = false;
    }
}

pub fn podxt_bundle_tones(bundle: &PodBundleLibrary) -> Result<Library, ToneError> {
    let mut library = Library::default();
    for index in 0..bundle.entry_count() {
        let (bank, slot) = bundle.entry_location(index).expect("entry index in range");
        library.import_bytes(bundle.tone(bank, slot)?.into_bytes())?;
    }
    Ok(library)
}

pub fn podxt_draft_dirty(library: &Library, bundle: Option<&PodBundleLibrary>) -> bool {
    library.any_dirty() || bundle.is_some_and(PodBundleLibrary::is_dirty)
}

pub fn podxt_pending_file_changes(
    library: &Library,
    bundle: Option<&PodBundleLibrary>,
) -> Vec<String> {
    if let Some(bundle) = bundle {
        if !podxt_draft_dirty(library, Some(bundle)) {
            return Vec::new();
        }
        let kind = if bundle.as_bytes().get(8..12) == Some(b"L6CO") {
            "collection"
        } else {
            "bank"
        };
        return vec![format!("Offline PODxt {kind} edits")];
    }
    (0..library.len())
        .filter(|&index| library.is_dirty(index))
        .filter_map(|index| {
            let tone = library.tone(index)?;
            Some(format!("Tone {}: {}", index + 1, tone.name()))
        })
        .collect()
}

/// Restore every entry to the last imported or saved state.
pub fn revert_podxt_draft(
    library: &mut Library,
    bundle: Option<&mut PodBundleLibrary>,
) -> Result<(), ToneError> {
    if let Some(bundle) = bundle {
        bundle.revert()?;
        *library = podxt_bundle_tones(bundle)?;
    } else {
        for index in 0..library.len() {
            library.revert_unsaved(index)?;
        }
    }
    Ok(())
}

pub fn replace_podxt_draft_tone(
    library: &mut Library,
    bundle: &mut Option<PodBundleLibrary>,
    index: usize,
    bytes: Vec<u8>,
) -> Result<(), ToneError> {
    let mut candidate = library.clone();
    candidate.replace(index, bytes.clone())?;
    if let Some(bundle) = bundle {
        bundle.replace_entry(index, bytes)?;
    }
    *library = candidate;
    Ok(())
}

pub fn save_podxt_draft_copy(
    library: &mut Library,
    bundle: Option<&mut PodBundleLibrary>,
    index: usize,
    path: &Path,
) -> Result<(), ToneError> {
    if let Some(bundle) = bundle {
        bundle.save_copy(path)?;
        bundle.note_saved();
        note_bundle_tones_saved(library);
    } else {
        let tone = library
            .tone(index)
            .ok_or_else(|| ToneError::format("Select a PODxt tone"))?;
        tone.save_copy(path)?;
        library.note_saved(index)?;
    }
    Ok(())
}

/// Save the file already opened by the editor, using its last saved bytes as
/// the replacement baseline.
pub fn save_podxt_draft_open(
    library: &mut Library,
    bundle: Option<&mut PodBundleLibrary>,
    index: usize,
    path: &Path,
) -> Result<(), ToneError> {
    if let Some(bundle) = bundle {
        document::save_open(path, &bundle.saved, bundle.as_bytes()).map_err(ToneError::format)?;
        bundle.note_saved();
        note_bundle_tones_saved(library);
    } else {
        let entry = library
            .tones
            .get(index)
            .ok_or_else(|| ToneError::format("Select a PODxt tone"))?;
        document::save_open(path, &entry.saved, entry.tone.as_bytes())
            .map_err(ToneError::format)?;
        library.note_saved(index)?;
    }
    Ok(())
}
