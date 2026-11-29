use crate::session_log::podxt_ui::BankName;
use line6_devices::family::podxt::{
    BankKind,
    diagnostic::{Observation, Read, RecallPhase, RefreshPhase, RetryReason, Verification},
};
use serde::{Serialize, Serializer};

pub(super) struct Facts(pub(super) Observation);

impl Serialize for Facts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Fact::serialize(&self.0, serializer)
    }
}

#[derive(Serialize)]
#[serde(remote = "Observation", tag = "event", rename_all = "snake_case")]
enum Fact {
    Attempt {
        #[serde(with = "ReadName")]
        read: Read,
        number: u8,
        limit: u8,
    },
    Retry {
        #[serde(with = "ReadName")]
        read: Read,
        #[serde(with = "RetryName")]
        reason: RetryReason,
        next_attempt: u8,
    },
    Bank {
        #[serde(with = "BankName")]
        kind: BankKind,
    },
    Refresh {
        #[serde(with = "RefreshPhaseName")]
        phase: RefreshPhase,
    },
    RecallPhase {
        #[serde(with = "RecallPhaseName")]
        phase: RecallPhase,
    },
    Verify {
        #[serde(with = "CheckName")]
        check: Verification,
    },
}

#[derive(Serialize)]
#[serde(remote = "Read", rename_all = "snake_case")]
enum ReadName {
    Identity,
    CurrentTone,
    StoredTone,
    Global,
}

#[derive(Serialize)]
#[serde(remote = "RetryReason", rename_all = "snake_case")]
enum RetryName {
    OrphanTail,
    Timeout,
    Incomplete,
}

#[derive(Serialize)]
#[serde(remote = "Verification", rename_all = "snake_case")]
enum CheckName {
    Identity,
    StorePreflight,
    StoreReadback,
}

#[derive(Serialize)]
#[serde(remote = "RecallPhase", rename_all = "snake_case")]
enum RecallPhaseName {
    Send,
    ProgramEcho,
    ControllerEcho,
}

#[derive(Serialize)]
#[serde(remote = "RefreshPhase", rename_all = "snake_case")]
enum RefreshPhaseName {
    InstalledPacks,
    Library,
    CurrentProgram,
    EditedState,
    EditBuffer,
}
