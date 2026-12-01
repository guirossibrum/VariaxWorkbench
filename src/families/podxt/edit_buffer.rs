//! Shared PODxt Live editor transfer semantics.

use crate::{
    hardware_gates::{Gate, PodxtEditorRead, PodxtEditorWrite, run_if_unlocked},
    pod_preset::{ContainerKind, PodTone},
    session_log::PodxtAction,
};
use line6_devices::{
    family::podxt::{self, TonePayload},
    gate::{GatePolicy, Operation},
    session::{Link, Session},
};

// Switch path: PODxt Live working-buffer Get, Send and Swap audition
// #450 opens the original #393 working-buffer transfers.
const EDIT_BUFFER_SEND_APPROVED: bool = true;
pub const SEND_LOCK_REASON: &str = "PODxt edit-buffer sends are disabled in this build.";

#[derive(Clone, Copy)]
pub enum Command {
    Get,
    Send,
    Swap(SwapAction),
}

impl Command {
    pub const ALL: [Self; 5] = [
        Self::Swap(SwapAction::Copy),
        Self::Swap(SwapAction::Paste),
        Self::Swap(SwapAction::Exchange),
        Self::Get,
        Self::Send,
    ];

    pub fn action(self) -> PodxtAction {
        match self {
            Self::Get => PodxtAction::GetEditBuffer,
            Self::Send => PodxtAction::SendEditBuffer,
            Self::Swap(SwapAction::Copy) => PodxtAction::CopyEditBufferToSwap,
            Self::Swap(SwapAction::Paste) => PodxtAction::PasteSwapToEditBuffer,
            Self::Swap(SwapAction::Exchange) => PodxtAction::ExchangeEditBufferWithSwap,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Get => "Get Edit Buffer",
            Self::Send => "Send Edit Buffer",
            Self::Swap(SwapAction::Copy) => "Copy Current Tone to Swap Buffer",
            Self::Swap(SwapAction::Paste) => "Paste Swap Buffer to Current Tone",
            Self::Swap(SwapAction::Exchange) => "Swap Current Tone with Swap Buffer",
        }
    }

    pub fn sends(self, swap: &SwapBuffer) -> bool {
        match self {
            Self::Get | Self::Send => true,
            Self::Swap(action) => swap.will_apply(action),
        }
    }
}

pub fn send_admission() -> Result<(), &'static str> {
    if EDIT_BUFFER_SEND_APPROVED && PodxtEditorWrite::admitted() {
        Ok(())
    } else {
        Err(SEND_LOCK_REASON)
    }
}

/// A send here uses the editor's current tone and applies no store operation.
pub enum Exchange<'a> {
    Request,
    Send(&'a TonePayload),
}

impl Exchange<'_> {
    pub fn run<L: Link>(
        self,
        session: &mut Session<L>,
        stopped: impl Fn() -> bool,
        outstanding: &mut bool,
    ) -> Result<Option<TonePayload>, String> {
        if *outstanding || stopped() {
            return Err("The PODxt edit-buffer exchange is unavailable on this link.".into());
        }
        let exchange = || {
            run_if_unlocked(Gate::IdentityRequest, || {
                session.require_expected_sysex();
                podxt::identify_podxt_live(session)
            })?;
            if stopped() {
                return Err("PODxt edit-buffer exchange cancelled.".into());
            }
            match self {
                Self::Request => {
                    podxt::request_editor_patch(session, stopped, outstanding).map(Some)
                }
                Self::Send(payload) => podxt::send_editor_patch(session, payload).map(|()| None),
            }
        };
        match self {
            Self::Request => run_if_unlocked(Gate::CurrentSettingsRead, exchange),
            Self::Send(_) => {
                send_admission()?;
                PodxtEditorWrite::run(exchange)
            }
        }
    }
}

/// Restrict this session to working-buffer traffic and connection identity.
pub struct Policy;

impl GatePolicy for Policy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::PodxtEditBufferWrite | Operation::PodxtKeepEditBufferChanges => {
                send_admission().is_ok() && PodxtEditorWrite.allows(operation)
            }
            Operation::PodxtRead | Operation::PodxtIdentity => PodxtEditorRead.allows(operation),
            _ => false,
        }
    }
}

pub fn encode(tone: &PodTone) -> Result<TonePayload, String> {
    TonePayload::from_bytes(tone.to_podxt_payload().map_err(|error| error.detail())?)
}

pub fn decode(payload: &TonePayload) -> Result<PodTone, String> {
    PodTone::from_podxt_payload(payload.as_bytes(), ContainerKind::L6pa)
        .map_err(|error| error.detail())
}

pub const MODEL_PACKS_URL: &str = "http://www.line6.com/modelPacks/";

/// Get checks models against the installed packs already known to the editor.
pub fn decode_get(
    payload: &TonePayload,
    packs: Option<podxt::Packs>,
) -> Result<(PodTone, Vec<&'static str>), String> {
    let mut tone = decode(payload)?;
    let unavailable = check_installed_models(&mut tone, packs)?;
    Ok((tone, unavailable))
}

pub(super) fn check_installed_models(
    tone: &mut PodTone,
    packs: Option<podxt::Packs>,
) -> Result<Vec<&'static str>, String> {
    use podxt::models;

    let mut unavailable = Vec::new();
    let Some(packs) = packs else {
        return Ok(unavailable);
    };
    let amp = tone.amp_model_id();
    let fallback_amp = if amp.is_some_and(|model| (0x0003_0001..=0x0003_001c).contains(&model)) {
        0x0002_002e
    } else {
        0x0002_0000
    };
    for (selector, model, fallback, enable) in [
        ("AMP_MODEL", amp, fallback_amp, None),
        ("CAB_MODEL", tone.cab_model_id(), 0x0102_0000, None),
        (
            "STOMP_MODEL",
            tone.stomp_model_id(),
            0x0205_0000,
            Some("STOMP_ENABLE"),
        ),
        (
            "MOD_MODEL",
            tone.mod_model_id(),
            0x0203_0004,
            Some("MOD_ENABLE"),
        ),
        (
            "DELAY_MODEL",
            tone.delay_model_id(),
            0x0202_0002,
            Some("DELAY_ENABLE"),
        ),
    ] {
        if let Some(model) = model
            && models::required_pack(model).is_some_and(|bit| packs.0 & bit == 0)
        {
            tone.replace_uninstalled_model(selector, fallback, enable)
                .map_err(|error| error.detail())?;
            unavailable.push(models::name(model).unwrap_or("Unknown PODxt model"));
        }
    }
    Ok(unavailable)
}

/// Get always sends after AskSave. A Cancel or failed Save resends the
/// outgoing editor tone and leaves its selection intact.
pub fn get_followup(
    incoming: &PodTone,
    outgoing: Option<&PodTone>,
    accepted: bool,
) -> Result<TonePayload, String> {
    let tone = if accepted {
        incoming
    } else {
        outgoing.ok_or("There is no outgoing tone to restore.")?
    };
    encode(tone)
}

pub fn merge(current: &PodTone, payload: &TonePayload) -> Result<PodTone, String> {
    copy_models(current, &decode(payload)?)
}

fn copy_models(current: &PodTone, source: &PodTone) -> Result<PodTone, String> {
    current
        .with_patch_models(source)
        .map_err(|error| error.detail())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwapAction {
    Copy,
    Paste,
    Exchange,
}

#[derive(Default)]
pub struct SwapBuffer(Option<PodTone>);

impl SwapBuffer {
    pub fn will_apply(&self, action: SwapAction) -> bool {
        action != SwapAction::Copy && self.0.is_some()
    }

    pub fn apply(
        &mut self,
        action: SwapAction,
        current: &PodTone,
    ) -> Result<Option<PodTone>, String> {
        let replacement = if self.will_apply(action) {
            self.0
                .as_ref()
                .map(|source| copy_models(current, source))
                .transpose()?
        } else {
            None
        };
        if action != SwapAction::Paste {
            self.0 = Some(current.clone());
        }
        Ok(replacement)
    }
}
