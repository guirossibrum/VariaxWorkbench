use super::*;
use crate::{
    document::EditorDocument,
    variax_library::open_verified_backup,
    variax_live_buffer::{
        BufferWrite, FOLLOW_DRAFT_REPLAY_LOCK_REASON, FOLLOW_DRAFT_REPLAY_LOCKED, PreparedSend,
        prepare_send,
    },
};
use std::{collections::BTreeMap, path::Path};

pub(super) type Drafts = BTreeMap<(usize, usize), PreparedSend>;

pub(super) fn prepare(request: &Request, preferences: Option<&Path>) -> Result<Drafts, String> {
    let Some(draft) = &request.follow_draft else {
        return Ok(Drafts::new());
    };
    if !request.confirm {
        return Err("Supply --confirm to replay Variax drafts in the working buffer.".into());
    }
    if FOLLOW_DRAFT_REPLAY_LOCKED {
        return Err(FOLLOW_DRAFT_REPLAY_LOCK_REASON.into());
    }
    run_if_unlocked(Gate::EditBufferWrite, || {
        let backup = request
            .follow_backup
            .as_deref()
            .ok_or("Choose a verified backup.")?;
        let (_, backup) = open_verified_backup(backup)?;
        let mut document = EditorDocument::open(draft)?;
        document.use_guitar_baseline(backup.into_bundle())?;
        let mut drafts = Drafts::new();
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
    })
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
