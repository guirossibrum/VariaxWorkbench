use super::*;
use crate::{
    bundle::BundleFile,
    document::EditorDocument,
    session_patch::{PatchSelection, SelectionSource},
    variax_editor_library::prepare_connection_buffer,
    variax_library::open_verified_backup,
    variax_live_buffer::{
        BufferWrite, FOLLOW_DRAFT_REPLAY_LOCK_REASON, FOLLOW_DRAFT_REPLAY_LOCKED, PreparedSend,
        prepare_send,
    },
};
use line6_devices::{
    family::variax::{self, editor_library},
    session::{Link, Session},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) struct Drafts {
    sends: BTreeMap<(usize, usize), PreparedSend>,
    pending: Option<(EditorDocument, Option<PathBuf>)>,
}

impl Drafts {
    #[cfg(test)]
    pub(super) fn from_sends(sends: BTreeMap<(usize, usize), PreparedSend>) -> Self {
        Self {
            sends,
            pending: None,
        }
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

    pub(super) fn send(&self, position: (usize, usize)) -> Option<&PreparedSend> {
        self.sends.get(&position)
    }

    pub(super) fn download_baseline<L: Link>(
        &mut self,
        session: &mut Session<L>,
        stopping: impl Fn() -> bool,
    ) -> Result<(), String> {
        let Some((mut document, preferences)) = self.pending.take() else {
            return Ok(());
        };
        let prepare = Some(|metadata| prepare_connection_buffer(preferences.as_deref(), metadata));
        let (result, cleanup_failed) =
            editor_library::download_on_connect(session, prepare, stopping, |_| {});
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
        let baseline = BundleFile::from_editor_variax(&completed.library, "")?;
        document.use_guitar_baseline(baseline)?;
        self.sends = prepare_document(document, preferences.as_deref())?;
        Ok(())
    }
}

pub(super) fn prepare(request: &Request, preferences: Option<&Path>) -> Result<Drafts, String> {
    let Some(draft) = &request.follow_draft else {
        return Ok(Drafts {
            sends: BTreeMap::new(),
            pending: None,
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
        if let Some(backup) = request.follow_backup.as_deref() {
            let (_, backup) = open_verified_backup(backup)?;
            document.use_guitar_baseline(backup.into_bundle())?;
            Ok(Drafts {
                sends: prepare_document(document, preferences)?,
                pending: None,
            })
        } else {
            Ok(Drafts {
                sends: BTreeMap::new(),
                pending: Some((document, preferences.map(Path::to_path_buf))),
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
    draft: &PreparedSend,
    stopping: impl Fn() -> bool,
) -> Result<(), String> {
    let selection = EditorAction::Selection {
        old: None,
        new: position(preset).into(),
        input: WidgetInput::Other,
    };
    trace.variax_editor(selection, Disposition::Accepted);
    let result = run_if_unlocked(Gate::EditBufferWrite, || {
        session.exchange(&BufferWrite, &mut Quiet, |session| {
            draft
                .send_connected(session, None, Some(trace), stopping)
                .map(|_| ())
        })
    });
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
