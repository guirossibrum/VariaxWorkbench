use super::*;
use crate::{
    bundle::BundleFile,
    document::EditorDocument,
    session_patch::{PatchSelection, SelectionSource},
    variax_editor_library::prepare_connection_buffer,
    variax_library::open_verified_backup,
    variax_live_buffer::{
        BufferWrite, FOLLOW_DRAFT_REPLAY_LOCK_REASON, FOLLOW_DRAFT_REPLAY_LOCKED,
        FOLLOW_DRAFT_SETTLE, FOLLOW_SLOT_SETTLE, PreparedSend, prepare_send,
    },
};
use line6_devices::{
    family::variax::{self, editor_library},
    session::{Link, Session},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) struct Drafts {
    sends: BTreeMap<(usize, usize), PreparedSend>,
    pending: Option<PendingDraft>,
    standalone: Option<EditorDocument>,
    preferences: Option<PathBuf>,
    selected: Option<(usize, usize)>,
}

enum PendingDraft {
    Library(EditorDocument, Option<PathBuf>),
    Standalone(EditorDocument, Option<PathBuf>),
}

impl Drafts {
    #[cfg(test)]
    pub(super) fn from_sends(sends: BTreeMap<(usize, usize), PreparedSend>) -> Self {
        Self {
            sends,
            pending: None,
            standalone: None,
            preferences: None,
            selected: None,
        }
    }

    #[cfg(test)]
    pub(super) fn from_standalone(document: EditorDocument, preferences: Option<PathBuf>) -> Self {
        let selected = document.selection();
        Self {
            sends: BTreeMap::new(),
            pending: None,
            standalone: Some(document),
            preferences,
            selected,
        }
    }

    #[cfg(test)]
    pub(super) fn use_prepared_slot(&mut self, position: (usize, usize), send: PreparedSend) {
        self.sends.insert(position, send);
    }

    pub(super) fn selected_position(&self) -> Option<(usize, usize)> {
        self.selected
    }

    #[cfg(test)]
    pub(super) fn set_selected_position(&mut self, position: Option<(usize, usize)>) {
        self.selected = position;
    }

    pub(super) fn needs_baseline_download(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn is_ready(&self) -> bool {
        self.pending.is_none()
    }

    pub(super) fn selection(&self, position: (usize, usize)) -> Option<PatchSelection> {
        self.sends
            .get(&position)
            .map(|_| PatchSelection::EditBuffer)
    }

    pub(super) fn settle_time(&self, preset: variax::Preset) -> Duration {
        if self.sends.contains_key(&position(preset)) {
            FOLLOW_DRAFT_SETTLE
        } else {
            FOLLOW_SLOT_SETTLE
        }
    }

    pub(super) fn send(&self, position: (usize, usize)) -> Option<&PreparedSend> {
        self.sends.get(&position)
    }

    pub(super) fn note_selection(&mut self, position: (usize, usize)) -> Option<(usize, usize)> {
        let previous = self.selected.replace(position);
        previous.filter(|previous| *previous != position)
    }

    pub(super) fn restore_selection(&mut self, position: Option<(usize, usize)>) {
        self.selected = position;
    }

    pub(super) fn is_standalone(&self) -> bool {
        self.standalone.is_some() || matches!(&self.pending, Some(PendingDraft::Standalone(..)))
    }

    pub(super) fn needs_save(&self) -> bool {
        let document = self.standalone.as_ref().or(match &self.pending {
            Some(PendingDraft::Standalone(document, _)) => Some(document),
            _ => None,
        });
        document.is_some_and(|document| {
            crate::session_patch::follow_standalone_needs_save(
                document.is_dirty(),
                document.banks().is_some(),
            )
        })
    }

    pub(super) fn close_standalone(&mut self) {
        self.standalone = None;
        if matches!(&self.pending, Some(PendingDraft::Standalone(..))) {
            self.pending = None;
        }
    }

    pub(super) fn apply_tone_position(&mut self, value: u8) -> Result<(), String> {
        let document = self.standalone.as_mut().or(match &mut self.pending {
            Some(PendingDraft::Standalone(document, _)) => Some(document),
            _ => None,
        });
        let Some(document) = document else {
            return Ok(());
        };
        let preset = document.preset();
        let wiring = crate::edit::WIRING;
        if preset.is_legacy_electric()
            && preset.edit_availability(wiring, Some(0x200004)).is_ok()
            && preset
                .parameter(wiring, 0x200004)
                .is_some_and(|parameter| parameter.value_type == 1)
        {
            let position = f32::from(value) / 127.0;
            document
                .apply(|preset| preset.set_parameter(wiring, 0x200004, 1, position.to_bits()))?;
        }
        Ok(())
    }

    pub(super) fn resolve_unsaved(
        &mut self,
        choice: super::FollowUnsavedChoice,
    ) -> Result<Option<PreparedSend>, String> {
        let Some(document) = self.standalone.as_mut() else {
            return Err("The standalone Variax model is no longer open.".into());
        };
        match choice {
            super::FollowUnsavedChoice::Save => {
                let source = document.source.clone();
                document.save_open_file(&source)?;
                self.standalone = None;
                Ok(None)
            }
            super::FollowUnsavedChoice::Discard => {
                self.standalone = None;
                Ok(None)
            }
            super::FollowUnsavedChoice::Cancel => {
                let send = prepare_send(self.preferences.as_deref(), document.preset(), None)?;
                Ok(Some(send))
            }
        }
    }

    pub(super) fn download_baseline<L: Link>(
        &mut self,
        session: &mut Session<L>,
        stopping: impl Fn() -> bool,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Option<editor_library::StartupSelection>, String> {
        let Some(pending) = self.pending.take() else {
            return Ok(None);
        };
        let (mut document, preferences, standalone) = match pending {
            PendingDraft::Library(document, preferences) => (document, preferences, false),
            PendingDraft::Standalone(document, preferences) => (document, preferences, true),
        };
        let prepare = Some(|metadata| prepare_connection_buffer(preferences.as_deref(), metadata));
        let mut read = 0;
        let (result, cleanup_failed) =
            editor_library::download_on_connect(session, prepare, stopping, |_| {
                read += 1;
                progress(read, 60);
            });
        let completed = result
            .map_err(|error| {
                if cleanup_failed {
                    format!("{error} Guitar library download cleanup failed.")
                } else {
                    error
                }
            })?
            .ok_or("Guitar library download cancelled.")?;
        if let Some(error) = completed.playback_failure {
            return Err(format!(
                "Guitar library download playback failed: {error:?}"
            ));
        }
        let selection = completed.startup_selection;
        if standalone {
            self.standalone = Some(document);
            self.preferences = preferences;
        } else {
            let baseline = BundleFile::from_editor_variax(&completed.library, "")?;
            document.use_guitar_baseline(baseline)?;
            self.sends = prepare_document(document, preferences.as_deref())?;
        }
        Ok(Some(selection))
    }
}

pub(super) fn prepare(request: &Request, preferences: Option<&Path>) -> Result<Drafts, String> {
    let Some(draft) = request
        .follow_draft
        .as_ref()
        .filter(|_| request.family == Some(DeviceFamily::VariaxWorkbench))
    else {
        return Ok(Drafts {
            sends: BTreeMap::new(),
            pending: None,
            standalone: None,
            preferences: preferences.map(Path::to_path_buf),
            selected: None,
        });
    };
    if !request.confirm {
        return Err("Supply --confirm to replay Variax drafts in the working buffer.".into());
    }
    if FOLLOW_DRAFT_REPLAY_LOCKED {
        return Err(FOLLOW_DRAFT_REPLAY_LOCK_REASON.into());
    }
    run_if_unlocked(Gate::EditBufferWrite, || {
        let mut document = EditorDocument::open(draft)?;
        if document.banks().is_none() {
            let selected = document.selection();
            if let Some(backup) = request.follow_backup.as_deref() {
                let _ = open_verified_backup(backup)?;
                return Ok(Drafts {
                    sends: BTreeMap::new(),
                    pending: None,
                    standalone: Some(document),
                    preferences: preferences.map(Path::to_path_buf),
                    selected,
                });
            }
            return Ok(Drafts {
                sends: BTreeMap::new(),
                pending: Some(PendingDraft::Standalone(
                    document,
                    preferences.map(Path::to_path_buf),
                )),
                standalone: None,
                preferences: preferences.map(Path::to_path_buf),
                selected,
            });
        }
        if let Some(backup) = request.follow_backup.as_deref() {
            let (_, backup) = open_verified_backup(backup)?;
            document.use_guitar_baseline(backup.into_bundle())?;
            let selected = document.selection();
            let sends = prepare_document(document, preferences)?;
            Ok(Drafts {
                sends,
                pending: None,
                standalone: None,
                preferences: preferences.map(Path::to_path_buf),
                selected,
            })
        } else {
            let selected = document.selection();
            Ok(Drafts {
                sends: BTreeMap::new(),
                pending: Some(PendingDraft::Library(
                    document,
                    preferences.map(Path::to_path_buf),
                )),
                standalone: None,
                preferences: preferences.map(Path::to_path_buf),
                selected,
            })
        }
    })
}

fn prepare_document(
    document: EditorDocument,
    preferences: Option<&Path>,
) -> Result<BTreeMap<(usize, usize), PreparedSend>, String> {
    let mut drafts = BTreeMap::new();
    for bank in 0..variax::BANKS.len() {
        for (slot, model) in document.modified_guitar_models(bank) {
            let position = (bank, slot);
            if document
                .slot_sync(position)
                .selection(SelectionSource::Hardware)
                == PatchSelection::EditBuffer
            {
                drafts.insert(position, prepare_send(preferences, model, None)?);
            }
        }
    }
    Ok(drafts)
}

pub(super) fn position(preset: variax::Preset) -> (usize, usize) {
    (usize::from(preset.bank()), usize::from(preset.slot()))
}

pub(super) fn send<L: Link>(
    session: &mut Session<L>,
    trace: &Trace,
    preset: variax::Preset,
    previous: Option<(usize, usize)>,
    draft: &PreparedSend,
    stopping: impl Fn() -> bool,
) -> Result<(), String> {
    let selection = EditorAction::Selection {
        old: previous.map(Into::into),
        new: position(preset).into(),
        input: WidgetInput::Other,
    };
    trace.variax_editor(selection, Disposition::Accepted);
    let result = send_buffer(session, trace, draft, stopping);
    trace.variax_editor(
        selection,
        if result.is_ok() {
            Disposition::Applied
        } else {
            Disposition::Failed
        },
    );
    result
}

pub(super) fn cancel_selection(
    trace: &Trace,
    preset: variax::Preset,
    previous: Option<(usize, usize)>,
) {
    trace.variax_editor(
        EditorAction::Selection {
            old: previous.map(Into::into),
            new: position(preset).into(),
            input: WidgetInput::Other,
        },
        Disposition::Cancelled,
    );
}

pub(super) fn send_buffer<L: Link>(
    session: &mut Session<L>,
    trace: &Trace,
    draft: &PreparedSend,
    stopping: impl Fn() -> bool,
) -> Result<(), String> {
    run_if_unlocked(Gate::EditBufferWrite, || {
        session.exchange(&BufferWrite, &mut Quiet, |session| {
            draft
                .send_connected(session, None, Some(trace), stopping)
                .map(|_| ())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::PresetFile;

    fn dirty_standalone(path: &Path) -> EditorDocument {
        let preset = PresetFile::parse(
            include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm").to_vec(),
        )
        .unwrap();
        let mut document = EditorDocument::from_preset(preset, path.to_path_buf());
        document
            .apply(|model| model.rename("Unsaved model"))
            .unwrap();
        document
    }

    fn drafts(path: &Path) -> Drafts {
        Drafts {
            sends: BTreeMap::new(),
            pending: None,
            standalone: Some(dirty_standalone(path)),
            preferences: path.parent().map(|parent| parent.join("preferences.txt")),
            selected: None,
        }
    }

    #[test]
    #[cfg_attr(
        all(feature = "portable-math", not(feature = "pinned-math")),
        ignore = "Rendered Variax replay requires pinned-glibc-corpus-v1 or host-std-v1"
    )]
    fn standalone_cancel_keeps_and_prepares_the_unsaved_model() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("model.vwm");
        let mut drafts = drafts(&path);
        let send = drafts
            .resolve_unsaved(FollowUnsavedChoice::Cancel)
            .unwrap()
            .unwrap();
        assert!(drafts.is_standalone());
        assert!(drafts.needs_save());
        assert!(send.program().is_ok());
    }

    #[test]
    fn standalone_discard_closes_without_a_replay() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("model.vwm");
        let mut drafts = drafts(&path);
        assert!(
            drafts
                .resolve_unsaved(FollowUnsavedChoice::Discard)
                .unwrap()
                .is_none()
        );
        assert!(!drafts.is_standalone());
    }

    #[test]
    fn standalone_save_writes_then_closes_without_a_replay() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("model.vwm");
        let clean = PresetFile::parse(
            include_bytes!("../../../../tests/fixtures/synthetic-host-preset.vwm").to_vec(),
        )
        .unwrap();
        std::fs::write(&path, clean.as_bytes()).unwrap();
        let mut drafts = drafts(&path);
        assert!(
            drafts
                .resolve_unsaved(FollowUnsavedChoice::Save)
                .unwrap()
                .is_none()
        );
        assert!(!drafts.is_standalone());
        let saved = PresetFile::parse(std::fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.name(), "Unsaved model");
    }
}
