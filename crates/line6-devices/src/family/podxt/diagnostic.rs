//! Bounded facts from existing PODxt exchanges and verification steps.

use super::BankKind;
use crate::session::ReplyKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Identity,
    CurrentTone,
    StoredTone,
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryReason {
    OrphanTail,
    Timeout,
    Incomplete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verification {
    Identity,
    StorePreflight,
    StoreReadback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecallPhase {
    Send,
    ProgramEcho,
    ControllerEcho,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshPhase {
    InstalledPacks,
    Library,
    CurrentProgram,
    EditedState,
    EditBuffer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredFailure {
    InterruptedFrame,
    OrphanBytes,
    UnfinishedFrame,
    UnexpectedReply,
    MalformedTone,
    MissingTone,
    WrongMember,
    Transport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observation {
    UnexpectedMessage {
        kind: ReplyKind,
        length: usize,
    },
    StoredReadFailed {
        reason: StoredFailure,
    },
    Attempt {
        read: Read,
        number: u8,
        limit: u8,
    },
    Retry {
        read: Read,
        reason: RetryReason,
        next_attempt: u8,
    },
    Bank {
        kind: BankKind,
    },
    Refresh {
        phase: RefreshPhase,
    },
    RecallPhase {
        phase: RecallPhase,
    },
    Verify {
        check: Verification,
    },
}
