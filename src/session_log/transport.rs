//! Serialize payload-free observations from the shared device crate.

use std::{cell::RefCell, rc::Rc};

use line6_devices::session::{
    self, Boundary, Observation, Outcome, ReplyKind, RequestKind, RouteClass, Stage,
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
            RouteClass::LinuxVariaxUsbInterface => Self::LinuxVariaxUsbInterface,
            RouteClass::MacVariaxUsbInterface => Self::MacVariaxUsbInterface,
            RouteClass::PodHdVdi => Self::PodHdVdi,
            RouteClass::HelixVdi => Self::HelixVdi,
        }
    }
}

thread_local! {
    static DEVICE_OBSERVER: RefCell<Option<Operation>> = const { RefCell::new(None) };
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
    pub(crate) fn current_device_observer() -> Option<Self> {
        DEVICE_OBSERVER.with_borrow(Clone::clone)
    }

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
        struct Restore(Option<Operation>);
        impl Drop for Restore {
            fn drop(&mut self) {
                DEVICE_OBSERVER.replace(self.0.take());
            }
        }
        let _restore = Restore(DEVICE_OBSERVER.replace(Some(self.clone())));
        let operation = self.clone();
        let pending = Rc::new(RefCell::new(Vec::<Pending>::new()));
        let callback_pending = Rc::clone(&pending);
        let result = session::with_observer(
            Rc::new(move |observation| {
                if idle_poll(&observation) || !retain(&observation) {
                    return;
                }
                if routine_repeat(&observation) {
                    let key = repeat_key(&observation);
                    let mut items = callback_pending.borrow_mut();
                    if let Some(item) = items
                        .iter_mut()
                        .find(|item| repeat_key(&item.observation) == key)
                    {
                        item.count = item.count.saturating_add(1);
                        item.duration_ms = item
                            .duration_ms
                            .saturating_add(observation.duration.map_or(0, millis));
                    } else {
                        items.push(Pending {
                            observation,
                            count: 1,
                            duration_ms: observation.duration.map_or(0, millis),
                        });
                    }
                    let full = items.len() >= 64;
                    drop(items);
                    if full {
                        flush_repeats(&operation, &callback_pending);
                    }
                    return;
                }
                flush_repeats(&operation, &callback_pending);
                operation.transport(observation);
            }),
            run,
        );
        flush_repeats(&self.clone(), &pending);
        result
    }
}

struct Pending {
    observation: Observation,
    count: u64,
    duration_ms: u64,
}

fn routine_repeat(observation: &Observation) -> bool {
    use line6_devices::session::{Boundary, Outcome};
    matches!(
        (observation.stage, observation.outcome),
        (Stage::Poll, Outcome::Started | Outcome::NoPacket)
            | (
                Stage::Boundary(Boundary::InterruptRearm),
                Outcome::Started | Outcome::Succeeded
            )
    )
}

fn repeat_key(observation: &Observation) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        observation.stage,
        observation.request,
        observation.outcome,
        observation.route,
        observation.request_kind,
        observation.reply_kind,
        observation.sequence,
        observation.send_size
    )
}

fn flush_repeats(operation: &Operation, pending: &Rc<RefCell<Vec<Pending>>>) {
    for item in pending.borrow_mut().drain(..) {
        if item.count > 1 {
            operation.transport_summary(item.observation, item.count, item.duration_ms);
        } else {
            operation.transport(item.observation);
        }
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
        Stage::Boundary(_) => "Boundary",
        Stage::IdentityInput { .. } => "IdentityInput",
        Stage::Podxt(_) => "Podxt",
        Stage::Variax(_) => "Variax",
    }
}

fn boundary_name(boundary: Boundary) -> &'static str {
    label!(
        boundary,
        Boundary,
        ForegroundAdmission,
        PassiveAdmission,
        FollowAdmission,
        InheritedAdmission,
        ActiveIntentWait,
        RigWait,
        DownloadWait,
        FollowHandoff,
        RecoveryOpen,
        UsbDriverCheck,
        UsbDriverDetach,
        UsbClaim,
        UsbAlternate,
        UsbSettle,
        UsbInterfaceRelease,
        UsbDriverAttach,
        UsbDriverRetry,
        UsbGetConfiguration,
        UsbConfigurationActivation,
        UsbInterfacePublication,
        RawInputRead,
        InterruptSubmit,
        InterruptRearm,
        InterruptCancel,
        InterruptDrain,
        InterruptQuarantine
    )
}

fn request_name(kind: RequestKind) -> &'static str {
    label!(
        kind,
        RequestKind,
        Identity,
        VariaxSessionOn,
        VariaxSessionOff,
        WorkbenchHdSessionOn,
        WorkbenchHdModelQuery,
        VariaxMetadataFirst,
        VariaxMetadataSecond,
        VariaxBridgeEnable,
        VariaxBridgeDisable,
        ProgramChange,
        Controller,
        VariaxBankName,
        VariaxPresetSpan,
        VariaxSlotRead,
        VariaxDifference,
        VariaxFullProgram,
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
        Succeeded,
        Cancelled,
        Busy,
        Yielded,
        Quarantined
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
    let boundary = match observation.stage {
        Stage::Boundary(boundary) => Some(boundary_name(boundary)),
        _ => None,
    };
    let identity_input = match observation.stage {
        Stage::IdentityInput {
            before_request,
            counts,
        } => Some(IdentityInputFacts {
            before_request,
            variax: counts.variax,
            podxt: counts.podxt,
            other_identity: counts.other_identity,
            malformed_identity: counts.malformed_identity,
            other_messages: counts.other_messages,
            duplicates: counts.duplicates,
        }),
        _ => None,
    };
    let orphan_quiet = observation.outcome == Outcome::OrphanQuiet;
    let fields = 8
        + usize::from(orphan_quiet)
        + usize::from(variax.is_some())
        + usize::from(podxt.is_some())
        + usize::from(boundary.is_some())
        + usize::from(identity_input.is_some())
        + 3 * usize::from(observation.send_size.is_some());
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
    if let Some(size) = observation.send_size {
        record.serialize_field("payload_bytes", &size.payload_bytes)?;
        record.serialize_field("usb_packets", &size.usb_packets)?;
        record.serialize_field("changed_words", &size.changed_words)?;
    }
    if orphan_quiet {
        // An orphaned fragment has no complete reply header. The active
        // request above is wait context, not proof of who sent the fragment.
        record.serialize_field("orphan_origin", "unattributed_fragment")?;
    }
    if let Some(name) = boundary {
        record.serialize_field("boundary", name)?;
    }
    if let Some(facts) = variax {
        record.serialize_field("variax", &facts)?;
    }
    if let Some(facts) = podxt {
        record.serialize_field("podxt", &facts)?;
    }
    if let Some(facts) = identity_input {
        record.serialize_field("identity_input", &facts)?;
    }
    record.end()
}

#[derive(serde::Serialize)]
struct IdentityInputFacts {
    before_request: bool,
    variax: usize,
    podxt: usize,
    other_identity: usize,
    malformed_identity: usize,
    other_messages: usize,
    duplicates: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::{ConnectionReason, Endpoint, SessionLog, Severity};

    #[test]
    fn routine_repeat_keys_ignore_duration_but_keep_result_and_sequence() {
        let observation = Observation {
            stage: Stage::Poll,
            request: None,
            outcome: Outcome::NoPacket,
            duration: Some(std::time::Duration::from_millis(100)),
            route: RouteClass::LinuxUsbInterrupt,
            request_kind: Some(RequestKind::Identity),
            send_size: None,
            reply_kind: None,
            sequence: Some(7),
        };
        let mut repeated = observation;
        repeated.duration = Some(std::time::Duration::from_millis(101));
        assert!(routine_repeat(&observation));
        assert_eq!(repeat_key(&observation), repeat_key(&repeated));
        repeated.outcome = Outcome::Timeout;
        assert!(!routine_repeat(&repeated));
        repeated.outcome = Outcome::NoPacket;
        repeated.sequence = Some(8);
        assert_ne!(repeat_key(&observation), repeat_key(&repeated));
    }

    #[test]
    fn transport_boundary_records_keep_closed_names_and_quarantine_severity() {
        let directory = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(directory.path().into()), Severity::Trace);
        let operation = Operation::with_log(&log, Endpoint::Workbench);
        let cases = [
            (
                Boundary::UsbSettle,
                Outcome::Succeeded,
                "UsbSettle",
                "Succeeded",
                "TRACE",
            ),
            (
                Boundary::ForegroundAdmission,
                Outcome::Busy,
                "ForegroundAdmission",
                "Busy",
                "TRACE",
            ),
            (
                Boundary::FollowHandoff,
                Outcome::Yielded,
                "FollowHandoff",
                "Yielded",
                "TRACE",
            ),
            (
                Boundary::InterruptCancel,
                Outcome::Cancelled,
                "InterruptCancel",
                "Cancelled",
                "TRACE",
            ),
            (
                Boundary::InterruptQuarantine,
                Outcome::Quarantined,
                "InterruptQuarantine",
                "Quarantined",
                "ERROR",
            ),
        ];
        for (boundary, outcome, _, _, _) in cases {
            operation.transport(Observation {
                stage: Stage::Boundary(boundary),
                request: None,
                outcome,
                duration: None,
                route: RouteClass::LinuxUsbInterrupt,
                request_kind: None,
                send_size: None,
                reply_kind: None,
                sequence: None,
            });
        }
        operation.transport(Observation {
            stage: Stage::Release,
            request: None,
            outcome: Outcome::Succeeded,
            duration: None,
            route: RouteClass::LinuxUsbInterrupt,
            request_kind: None,
            send_size: None,
            reply_kind: None,
            sequence: None,
        });

        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = text
            .lines()
            .map(|row| serde_json::from_str(row).unwrap())
            .filter(|row: &serde_json::Value| row["category"] == "transport")
            .collect();
        assert_eq!(rows.len(), cases.len() + 1);
        for (row, (_, _, boundary, outcome, severity)) in rows.iter().zip(cases) {
            assert_eq!(row["severity"], severity);
            assert_eq!(row["observation"]["stage"], "Boundary");
            assert_eq!(row["observation"]["boundary"], boundary);
            assert_eq!(row["observation"]["outcome"], outcome);
        }
        let release = &rows.last().unwrap()["observation"];
        assert_eq!(release["stage"], "Release");
        assert!(release.get("boundary").is_none());
    }

    #[test]
    fn transport_connection_reasons_serialize_as_closed_snake_case_labels() {
        use ConnectionReason::*;

        let reasons = [
            (ConfirmedScan, "confirmed_scan"),
            (PassiveNotice, "passive_notice"),
            (TimedCheck, "timed_check"),
            (Rearmed, "rearmed"),
            (RawInputFallback, "raw_input_fallback"),
            (ForegroundYield, "foreground_yield"),
            (LeaseLost, "lease_lost"),
            (NoOffer, "no_offer"),
            (SpawnRefused, "spawn_refused"),
            (QuitDeadline, "quit_deadline"),
        ];
        for (reason, label) in reasons {
            assert_eq!(serde_json::to_value(reason).unwrap(), label);
        }
    }
}
