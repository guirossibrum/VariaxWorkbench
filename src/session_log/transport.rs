//! Serialize payload-free observations from the shared device crate.

use std::{cell::RefCell, rc::Rc};

use line6_devices::session::{
    self, Observation, Outcome, ReplyKind, RequestKind, RouteClass, Stage,
};
use serde::ser::{SerializeStruct, Serializer};

use super::{ConnectionRoute, Operation, millis};

impl From<RouteClass> for ConnectionRoute {
    fn from(route: RouteClass) -> Self {
        match route {
            RouteClass::Unspecified => Self::Unspecified,
            RouteClass::LinuxUsbInterrupt => Self::LinuxUsbInterrupt,
            RouteClass::LinuxVariaxViaPodxtUsb => Self::LinuxVariaxViaPodxtUsb,
            RouteClass::LinuxPodxtRawMidi => Self::LinuxPodxtRawMidi,
            RouteClass::LinuxVariaxViaPodxtRawMidi => Self::LinuxVariaxViaPodxtRawMidi,
            RouteClass::MacUsbInterrupt => Self::MacUsbInterrupt,
            RouteClass::MacVariaxViaPodxtUsb => Self::MacVariaxViaPodxtUsb,
            RouteClass::MacPodxtInterrupt => Self::MacPodxtInterrupt,
            RouteClass::MacVariaxViaPodxtInterrupt => Self::MacVariaxViaPodxtInterrupt,
            RouteClass::WindowsWinMm => Self::WindowsWinMm,
        }
    }
}

thread_local! {
    static DEVICE_CHECK_STAGE: RefCell<Option<Operation>> = const { RefCell::new(None) };
}

impl Operation {
    /// Forward the accepted stage to the legacy Device Check backends.
    pub fn observe_device_check_stage<T>(&self, run: impl FnOnce() -> T) -> T {
        struct Restore(Option<Operation>);
        impl Drop for Restore {
            fn drop(&mut self) {
                DEVICE_CHECK_STAGE.replace(self.0.take());
            }
        }
        let _restore = Restore(DEVICE_CHECK_STAGE.replace(Some(self.clone())));
        self.observe_device(run)
    }

    pub(crate) fn device_check_child(endpoint: super::Endpoint) -> Option<Self> {
        DEVICE_CHECK_STAGE.with_borrow(|stage| stage.as_ref().map(|stage| stage.child(endpoint)))
    }
}

impl Operation {
    /// Observe calls made by this closure on the current worker thread.
    pub fn observe_device<T>(&self, run: impl FnOnce() -> T) -> T {
        self.observe_device_filtered(|_| true, run)
    }

    pub(crate) fn observe_device_filtered<T>(
        &self,
        retain: impl Fn(&Observation) -> bool + 'static,
        run: impl FnOnce() -> T,
    ) -> T {
        if !self.sink.as_ref().is_some_and(super::SessionLog::accepting) {
            return run();
        }
        let operation = self.clone();
        session::with_observer(
            Rc::new(move |observation| {
                if !idle_poll(&observation) && retain(&observation) {
                    operation.transport(observation);
                }
            }),
            run,
        )
    }
}

fn idle_poll(observation: &Observation) -> bool {
    observation.stage == Stage::Poll
        && matches!(observation.outcome, Outcome::Started | Outcome::NoPacket)
        && observation.request.is_none()
        && observation.request_kind.is_none()
        && observation.sequence.is_none()
}

/// Long PODxt addressed sweeps retain each request, received packet and
/// logical reply. Omit routine empty polls and successful continuity samples
/// so other operations can log their own results during a sweep.
pub(super) fn routine_podxt_addressed_poll(observation: &Observation) -> bool {
    use line6_devices::gate::Operation::PodxtLibraryRead;

    observation.request == Some(PodxtLibraryRead)
        && matches!(
            (observation.stage, observation.outcome),
            (Stage::Poll, Outcome::Started | Outcome::NoPacket)
                | (Stage::Continuity, Outcome::Started | Outcome::Succeeded)
        )
}

/// Exhaustive over the unit variants. A producer cannot add payload data
/// here by extending a Debug implementation.
macro_rules! label {
    ($value:expr, $kind:ident, $($variant:ident),+ $(,)?) => {
        match $value {
            $($kind::$variant => stringify!($variant)),+
        }
    };
}

mod podxt;
mod variax;

fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Send => "Send",
        Stage::WaitForReply => "WaitForReply",
        Stage::Poll => "Poll",
        Stage::Reply => "Reply",
        Stage::Retry => "Retry",
        Stage::Continuity => "Continuity",
        Stage::Cleanup => "Cleanup",
        Stage::Open => "Open",
        Stage::Release => "Release",
        Stage::Podxt(_) => "Podxt",
        Stage::Variax(_) => "Variax",
    }
}

fn request_name(kind: RequestKind) -> &'static str {
    label!(
        kind,
        RequestKind,
        Identity,
        VariaxSessionOn,
        VariaxSessionOff,
        VariaxMetadataFirst,
        VariaxMetadataSecond,
        VariaxBridgeEnable,
        VariaxBridgeDisable,
        ProgramChange,
        Controller,
        VariaxBankName,
        VariaxPresetSpan,
        VariaxSlotRead,
        PodxtTone,
        PodxtStoredTone,
        PodxtGlobal,
        PodxtPacks,
        PodxtStoreTone,
        PodxtStoreCommit,
        FamilyCommand
    )
}

fn reply_name(kind: ReplyKind) -> &'static str {
    label!(
        kind,
        ReplyKind,
        Identity,
        VariaxSysEx,
        PodxtSysEx,
        PodxtTone,
        PodxtGlobal,
        PodxtStoreAck,
        PodxtStoredReadEnd,
        OtherSysEx,
        ProgramChange,
        Controller,
        OtherMidi,
        Multiple
    )
}

fn outcome_name(outcome: Outcome) -> &'static str {
    label!(
        outcome,
        Outcome,
        Started,
        Sent,
        Reply,
        Packet,
        NoPacket,
        Timeout,
        Incomplete,
        OrphanQuiet,
        Rejected,
        Blocked,
        Failed,
        Succeeded
    )
}

pub(super) fn serialize_observation<S: Serializer>(
    observation: &Observation,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let variax = match observation.stage {
        Stage::Variax(facts) => Some(variax::Facts(facts)),
        _ => None,
    };
    let podxt = match observation.stage {
        Stage::Podxt(facts) => Some(podxt::Facts(facts)),
        _ => None,
    };
    let fields = 8 + usize::from(variax.is_some()) + usize::from(podxt.is_some());
    let mut record = serializer.serialize_struct("TransportObservation", fields)?;
    record.serialize_field("stage", stage_name(observation.stage))?;
    // The legacy gate operation ID is a closed, fieldless enum.
    record.serialize_field(
        "request",
        &observation.request.map(|request| format!("{request:?}")),
    )?;
    record.serialize_field("outcome", outcome_name(observation.outcome))?;
    record.serialize_field("duration_ms", &observation.duration.map(millis))?;
    record.serialize_field("route", &ConnectionRoute::from(observation.route))?;
    record.serialize_field("request_kind", &observation.request_kind.map(request_name))?;
    record.serialize_field("reply_kind", &observation.reply_kind.map(reply_name))?;
    record.serialize_field("sequence", &observation.sequence)?;
    if let Some(facts) = variax {
        record.serialize_field("variax", &facts)?;
    }
    if let Some(facts) = podxt {
        record.serialize_field("podxt", &facts)?;
    }
    record.end()
}
