//! Line 6 Edit 3.06 L6SharcToneEditor targeted transfer and setup-save actions.

use super::edit_buffer;
use crate::{
    hardware_gates::{self, Gate, PodxtEditorWrite, run_if_unlocked},
    pod_preset::{ContainerKind, PodTone, pod_parameter_table},
    session_log::PodxtAction,
};
use line6_devices::{
    family::podxt::{
        self, BankKind, ConfirmedStore, EditBuffer, EditorStoreResult, Location, StoreControl,
        TonePayload,
    },
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};

// Switch path: PODxt Live targeted working-buffer send
// #450 opens the separate #395 working-buffer and confirmed Amp Setup paths.
const TARGETED_BUFFER_SEND_APPROVED: bool = true;
// Switch path: PODxt Live Save Amp Setup
// #450 opens the separate #395 working-buffer and confirmed Amp Setup paths.
const AMP_SETUP_FLASH_SEND_APPROVED: bool = true;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Get,
    Send,
    SaveAmp,
    SaveFx,
}

impl Action {
    pub const ALL: [Self; 4] = [Self::Get, Self::Send, Self::SaveAmp, Self::SaveFx];

    pub fn label(self) -> &'static str {
        match self {
            Self::Get => "Get current patch from...",
            Self::Send => "Send current patch to...",
            Self::SaveAmp => "Save Amp Setup",
            Self::SaveFx => "Save FX Setup",
        }
    }

    pub fn command(self) -> PodxtAction {
        match self {
            Self::Get => PodxtAction::GetCurrentPatchFrom,
            Self::Send => PodxtAction::SendCurrentPatchTo,
            Self::SaveAmp => PodxtAction::SaveAmpSetup,
            Self::SaveFx => PodxtAction::SaveFxSetup,
        }
    }

    pub fn bank(self) -> BankKind {
        match self {
            Self::Get | Self::Send => BankKind::Tones,
            Self::SaveAmp => BankKind::AmpSetups,
            Self::SaveFx => BankKind::FxSetups,
        }
    }
}

pub enum Change {
    Current { tone: PodTone, payload: TonePayload },
    Slot(PodTone),
    Unchanged,
}

pub fn amp_slot(current: &PodTone) -> Result<Location, String> {
    let model = current.amp_model_id().ok_or("Select an amp model first.")?;
    pod_parameter_table()
        .catalog
        .iter()
        .find(|entry| entry.block == "amp" && entry.id == model)
        .and_then(|entry| Location::new(BankKind::AmpSetups, u16::from(entry.index)))
        .ok_or_else(|| "The current amp model has no setup slot.".into())
}

/// Get and the setup saves copy models while retaining the recipient's patch
/// identity. Targeted Send instead copies the whole current Tone.
pub fn plan(
    action: Action,
    current: &PodTone,
    current_slot: Option<Location>,
    slot: Location,
    cached: &PodTone,
    fx_name: &str,
) -> Result<Change, String> {
    current
        .require_live_target()
        .map_err(|error| error.detail())?;
    cached
        .require_live_target()
        .map_err(|error| error.detail())?;
    let expected = match action.bank() {
        BankKind::Tones => ContainerKind::L6pa,
        BankKind::AmpSetups => ContainerKind::L6as,
        BankKind::FxSetups => ContainerKind::L6fs,
    };
    if slot.kind() != action.bank()
        || current.container() != ContainerKind::L6pa
        || cached.container() != expected
    {
        return Err("The current patch and selected device slot have incompatible types.".into());
    }
    if action == Action::SaveAmp && amp_slot(current)? != slot {
        return Err("The amp setup slot must match the current amp model.".into());
    }
    if current_slot == Some(slot) {
        return Ok(Change::Unchanged);
    }
    let models = |target: &PodTone, source: &PodTone| {
        target
            .with_patch_models(source)
            .map_err(|error| error.detail())
    };
    match action {
        Action::Get => {
            let tone = models(current, cached)?;
            let payload = edit_buffer::encode(&tone)?;
            Ok(Change::Current { tone, payload })
        }
        Action::Send => Ok(Change::Slot(current.clone())),
        Action::SaveAmp | Action::SaveFx => {
            let mut setup = models(cached, current)?;
            if action == Action::SaveFx {
                let name = if fx_name.is_empty() {
                    cached.name()
                } else {
                    fx_name
                };
                if name.is_empty() {
                    return Err("Please specify a name for the FX setup.".into());
                }
                setup.rename(name).map_err(|error| error.detail())?;
            }
            Ok(Change::Slot(setup))
        }
    }
}

pub struct SetupApplication {
    pub tone: PodTone,
    pub payload: TonePayload,
    pub unavailable_models: Vec<&'static str>,
}

pub fn apply_librarian_setup(
    current: &PodTone,
    mut setup: PodTone,
    packs: Option<podxt::Packs>,
) -> Result<SetupApplication, String> {
    let unavailable_models = edit_buffer::check_installed_models(&mut setup, packs)?;
    let tone = current
        .with_librarian_setup(&setup)
        .map_err(|error| error.detail())?;
    let payload = edit_buffer::encode(&tone)?;
    Ok(SetupApplication {
        tone,
        payload,
        unavailable_models,
    })
}

pub fn buffer_admission() -> Result<(), String> {
    if TARGETED_BUFFER_SEND_APPROVED && PodxtEditorWrite::admitted() {
        Ok(())
    } else {
        Err("Targeted PODxt edit-buffer sends are disabled in this build.".into())
    }
}

pub fn flash_admission() -> Result<(), String> {
    if !AMP_SETUP_FLASH_SEND_APPROVED || !hardware_gates::STORE_OWNER_APPROVED {
        return Err("PODxt Amp Setup flash writes are disabled in this build.".into());
    }
    hardware_gates::run_podxt_store(|| Ok(()))
}

pub fn prepare_flash(slot: Location, candidate: TonePayload) -> Result<ConfirmedStore, String> {
    if slot.kind() != BankKind::AmpSetups {
        return Err("Immediate setup store requires an Amp Setup slot.".into());
    }
    let prepared = podxt::PreparedStore::replacement(slot, candidate);
    // Only callers that have passed both original confirmation prompts reach
    // here. The CLI represents the same choices with explicit flags.
    let phrase = prepared.confirmation();
    prepared.confirm(&phrase)
}

pub struct BufferPolicy;

impl GatePolicy for BufferPolicy {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::PodxtIdentity
                | Operation::PodxtEditBufferWrite
                | Operation::PodxtKeepEditBufferChanges
        ) && PodxtEditorWrite.allows(operation)
    }
}

pub fn send_buffer<L: Link>(
    session: &mut Session<L>,
    payload: &TonePayload,
    stopping: impl Fn() -> bool,
) -> Result<(), String> {
    buffer_admission()?;
    send_buffer_on(session, payload, stopping)
}

fn send_buffer_on<L: Link>(
    session: &mut Session<L>,
    payload: &TonePayload,
    stopping: impl Fn() -> bool,
) -> Result<(), String> {
    PodxtEditorWrite::run(|| {
        run_if_unlocked(Gate::IdentityRequest, || {
            session.require_expected_sysex();
            podxt::identify_podxt_live(session)
        })?;
        if stopping() {
            return Err("PODxt patch transfer cancelled.".into());
        }
        podxt::send_editor_patch(session, payload)
    })
}

pub fn send_flash<L: Link>(
    session: &mut Session<L>,
    confirmed: ConfirmedStore,
    control: &StoreControl,
) -> Result<EditBuffer, String> {
    flash_admission()?;
    send_flash_on(session, confirmed, control)
}

fn send_flash_on<L: Link>(
    session: &mut Session<L>,
    confirmed: ConfirmedStore,
    control: &StoreControl,
) -> Result<EditBuffer, String> {
    hardware_gates::run_podxt_store(|| {
        match podxt::store_editor_tone(session, confirmed, control)? {
            EditorStoreResult::Acknowledged { tone, .. } => Ok(tone),
            EditorStoreResult::SlotStateUnknown { slot, reason } => {
                Err(format!("{} state unknown. {reason}", slot.slot_name()))
            }
        }
    })
}

#[cfg(test)]
mod tests;
