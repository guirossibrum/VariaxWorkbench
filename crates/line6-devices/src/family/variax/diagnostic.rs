//! Bounded facts from Variax protocol decisions. These records never carry
//! identity bytes, names, control values, program data or display errors.

use super::Preset;
use crate::session::{Link, Outcome, Request, Session};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Identity,
    Preflight,
    SessionOn,
    SessionOff,
    BridgeOn,
    BridgeOff,
    MetadataFirst,
    MetadataSecond,
    BufferSpan,
    ProgramChecksum,
    PresetSelect,
    PresetRead,
    BankRead,
    LibrarySweep,
    PresetMatch,
    PresetReturn,
    FollowSetup,
    FollowReceive,
    Listen,
    SlotRead,
    FirmwareRead,
    FullUpload,
    EditReadback,
    ToneEdit,
    DspBypass,
    DspRestore,
    Difference,
    Store,
    StoreReadback,
    BankRename,
    StringLevelsRead,
    StringLevelsEdit,
    StringLevelsStore,
    CaptureLibrary,
    CaptureOpen,
    CaptureContinuity,
    CaptureStartPosition,
    CaptureReturnPosition,
    CaptureRelease,
    CaptureLateCancellation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Identity,
    Span,
    BankName,
    Slot,
    DifferenceAck,
    StoreAck,
    StringLevels,
    Connected,
    Disconnected,
    ProgramChange,
    Volume,
    TonePosition,
    TuningOverride,
    Clip,
    DspOverload,
    MidiQueueOverflow,
    OtherSysex,
    OtherMidi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Cancelled,
    PolicyOrRoute,
    TransportOrFraming,
    SendFailed,
    Silence,
    OrphanTail,
    Incomplete,
    UnexpectedReply,
    MalformedReply,
    UnsupportedIdentity,
    AttachmentMismatch,
    UnrelatedTraffic,
    Checksum,
    NoMatch,
    MultipleMatches,
    ReadbackMismatch,
    ReadFailed,
    CleanupFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryCounts {
    pub presets: u8,
    pub bank_names: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Observation {
    pub retry: bool,
    pub operation: Operation,
    /// Expected or classified reply, when relevant to the decision.
    pub reply: Option<Reply>,
    pub reason: Option<Reason>,
    /// One-based attempt on this exchange. Identity and preflight have at
    /// most two attempts and span reads have at most three.
    pub ordinal: Option<u8>,
    /// Zero-based library position in bank-major order (0 through 59).
    pub preset: Option<u8>,
    pub counts: Option<LibraryCounts>,
}

impl Reply {
    pub(super) fn other(event: &crate::midi::Event) -> Self {
        match event {
            crate::midi::Event::Sysex(_) => Self::OtherSysex,
            crate::midi::Event::Short(message)
                if message.first().is_some_and(|status| status & 0xf0 == 0xc0) =>
            {
                Self::ProgramChange
            }
            crate::midi::Event::Short(_) => Self::OtherMidi,
        }
    }

    pub(super) fn notice(opcode: u8) -> Option<Self> {
        match opcode {
            0x28 => Some(Self::Clip),
            0x4d => Some(Self::DspOverload),
            0x74 => Some(Self::MidiQueueOverflow),
            _ => None,
        }
    }
}

impl Operation {
    pub(super) fn event(self) -> Observation {
        Observation {
            operation: self,
            retry: false,
            reply: None,
            reason: None,
            ordinal: None,
            preset: None,
            counts: None,
        }
    }
}

impl Observation {
    pub(super) fn reply(mut self, reply: Reply) -> Self {
        self.reply = Some(reply);
        self
    }

    pub(super) fn reason(mut self, reason: Reason) -> Self {
        self.reason = Some(reason);
        self
    }

    pub(super) fn attempt(mut self, ordinal: u8) -> Self {
        self.ordinal = Some(ordinal);
        self
    }

    pub(super) fn preset(mut self, preset: Preset) -> Self {
        self.preset = Some(preset.bank() * super::PRESETS_PER_BANK + preset.slot());
        self
    }

    pub(super) fn counts(mut self, presets: usize, bank_names: usize) -> Self {
        self.counts = Some(LibraryCounts {
            presets: presets.min(60) as u8,
            bank_names: bank_names.min(12) as u8,
        });
        self
    }

    pub(super) fn record(self, session: &mut Session<impl Link>, outcome: Outcome) {
        session.observe_variax(self, outcome);
    }

    pub(super) fn retry(mut self, session: &mut Session<impl Link>) {
        self.retry = true;
        self.record(session, Outcome::Started);
    }

    pub(super) fn send(
        self,
        session: &mut Session<impl Link>,
        request: impl Request,
        failure: Reason,
    ) -> Result<(), String> {
        self.record(session, Outcome::Started);
        let result = session.send(request);
        self.sent(session, result, failure)
    }

    pub(super) fn sent<E>(
        self,
        session: &mut Session<impl Link>,
        result: Result<(), E>,
        failure: Reason,
    ) -> Result<(), E> {
        match &result {
            Ok(()) => self.record(session, Outcome::Sent),
            Err(_) => self.reason(failure).record(session, Outcome::Failed),
        }
        result
    }

    pub(super) fn result<T, E>(
        self,
        session: &mut Session<impl Link>,
        result: Result<T, E>,
        failure: Reason,
    ) -> Result<T, E> {
        match &result {
            Ok(_) => self.record(
                session,
                if self.reply.is_some() {
                    Outcome::Reply
                } else {
                    Outcome::Succeeded
                },
            ),
            Err(_) => self.reason(failure).record(session, Outcome::Failed),
        }
        result
    }
}
