use super::*;
use crate::{
    hardware_gates::PodxtEditorWrite,
    pod_preset::{ContainerKind, PodTone, read_podxt_file},
    podxt_live_actions::session_draft_admission,
    session_log::PodxtCommandInput,
    session_patch::{PatchSelection, SelectionSource},
};
use std::collections::BTreeMap;

pub(super) type Drafts = BTreeMap<u16, podxt::TonePayload>;

pub(super) fn prepare(request: &Request) -> Result<Drafts, String> {
    let (Some(path), Some(channel)) = (&request.follow_draft, request.follow_draft_channel) else {
        return Ok(Drafts::new());
    };
    if !request.confirm {
        return Err("Supply --confirm to replay a PODxt Live draft in the working buffer.".into());
    }
    session_draft_admission()?;
    PodxtEditorWrite::run(|| {
        let tone = read_podxt_file(path)
            .and_then(PodTone::parse_live)
            .map_err(|error| error.detail())?;
        if tone.container() != ContainerKind::L6pa {
            return Err("Supply an individual PODxt Live tone for Follow.".into());
        }
        let payload = crate::podxt_edit_buffer::encode(&tone)?;
        Ok(Drafts::from([(channel.address(), payload)]))
    })
}

pub(super) struct Policy(pub ReadCommand, pub bool);

impl GatePolicy for Policy {
    fn allows(&self, operation: Operation) -> bool {
        PodxtEditorReadPolicy(self.0).allows(operation)
            || self.1
                && matches!(
                    operation,
                    Operation::PodxtEditBufferWrite | Operation::PodxtKeepEditBufferChanges
                )
                && PodxtEditorWrite.allows(operation)
    }
}

pub(super) fn select<L: Link>(
    session: &mut Session<L>,
    drafts: &Drafts,
    channel: podxt::Location,
    trace: &Trace,
) -> Result<Option<podxt::EditBuffer>, String> {
    match drafts
        .slot_sync(channel)
        .selection(SelectionSource::Hardware)
    {
        PatchSelection::EditBuffer => {
            let payload = drafts
                .modified_copy(channel)
                .expect("unsynchronized slot has a draft");
            let record = |disposition| {
                trace.podxt_command(
                    PodxtAction::ReplaySessionDraft,
                    PodxtCommandInput::Cli,
                    disposition,
                );
            };
            record(Disposition::Accepted);
            let result = PodxtEditorWrite::run(|| podxt::send_editor_patch(session, payload));
            record(if result.is_ok() {
                Disposition::Applied
            } else {
                Disposition::Failed
            });
            result.map(|()| Some(payload.edit_dump()))
        }
        PatchSelection::Follow => Ok(None),
        PatchSelection::ProgramChange => unreachable!("hardware selection"),
    }
}
