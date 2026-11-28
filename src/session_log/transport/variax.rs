use crate::session_log::{Endpoint, Operation as AppOperation};
use line6_devices::family::variax::diagnostic::{Observation, Operation, Reason, Reply};
use line6_devices::{
    family::variax::{
        StoredPreset,
        backup::{self, CaptureAttachment, FinalizedCapture, SelectedCapture, SnapshotCoverage},
    },
    gate::GatePolicy,
    session::{self, Quiet, RouteClass, Stage},
};
use serde::{Serialize, Serializer};

impl AppOperation {
    /// Run the attachment-scoped capture as a Variax child operation.
    /// The capture owns the existing gate checks, rig lock and checked release.
    pub fn capture_variax_library<A: CaptureAttachment>(
        &self,
        selected: SelectedCapture<A>,
        coverage: SnapshotCoverage,
        policy: &dyn GatePolicy,
        cancelled: impl Fn() -> bool,
        progress: impl FnMut(&StoredPreset),
    ) -> Result<FinalizedCapture, String> {
        self.observe_variax_capture(|| {
            backup::capture_library(selected, coverage, policy, &mut Quiet, cancelled, progress)
        })
    }

    fn observe_variax_capture<T, E>(&self, capture: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        self.child(Endpoint::Variax).observe_device(|| {
            session::observe_boundary(
                RouteClass::Unspecified,
                Stage::Variax(Observation {
                    operation: Operation::CaptureLibrary,
                    retry: false,
                    reply: None,
                    reason: None,
                    ordinal: None,
                    preset: None,
                    counts: None,
                }),
                capture,
            )
        })
    }
}

pub(super) struct Facts(pub(super) Observation);

impl Serialize for Facts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Counts {
            presets: u8,
            bank_names: u8,
        }

        #[derive(Serialize)]
        struct Fields {
            operation: &'static str,
            retry: bool,
            reply: Option<&'static str>,
            reason: Option<&'static str>,
            ordinal: Option<u8>,
            preset: Option<u8>,
            counts: Option<Counts>,
        }

        let event = self.0;
        let max_attempt = match event.operation {
            Operation::Identity | Operation::Preflight => 2,
            Operation::BufferSpan | Operation::MetadataFirst | Operation::MetadataSecond => 3,
            _ => 0,
        };
        let counts = event.counts.and_then(|counts| {
            (event.operation == Operation::LibrarySweep
                && counts.presets <= 60
                && counts.bank_names <= 12)
                .then_some(Counts {
                    presets: counts.presets,
                    bank_names: counts.bank_names,
                })
        });
        Fields {
            operation: operation_name(event.operation),
            retry: event.retry,
            reply: event.reply.map(reply_name),
            reason: event.reason.map(reason_name),
            ordinal: event
                .ordinal
                .filter(|ordinal| (1..=max_attempt).contains(ordinal)),
            preset: event.preset.filter(|preset| *preset < 60),
            counts,
        }
        .serialize(serializer)
    }
}

fn operation_name(operation: Operation) -> &'static str {
    label!(
        operation,
        Operation,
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
        CaptureLateCancellation
    )
}

fn reply_name(reply: Reply) -> &'static str {
    label!(
        reply,
        Reply,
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
        OtherMidi
    )
}

fn reason_name(reason: Reason) -> &'static str {
    label!(
        reason,
        Reason,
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
        CleanupFailed
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::{SessionLog, Severity};
    use serde_json::Value;

    #[test]
    fn scoped_capture_observations_share_the_callers_variax_child() {
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Info);
        let parent = AppOperation::with_log(&log, Endpoint::Workbench);
        let parent_id = serde_json::json!(parent.id());
        let result = parent.observe_variax_capture(|| {
            // The sealed capture adapter has its own crate-level protocol fixture.
            session::observe_boundary(RouteClass::LinuxVariaxViaPodxtUsb, Stage::Release, || {
                Err::<(), _>("private adapter failure")
            })
        });
        assert_eq!(result, Err("private adapter failure"));
        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(!text.contains("private adapter failure"));
        let rows: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let transport: Vec<_> = rows
            .iter()
            .filter(|row| row["category"] == "transport")
            .collect();
        assert_eq!(transport.len(), 3);
        for row in &transport {
            assert_eq!(row["endpoint"], "variax");
            assert_eq!(row["parent_operation"], parent_id);
            assert_eq!(row["operation"], transport[0]["operation"]);
        }
        assert_eq!(
            transport[0]["observation"]["variax"]["operation"],
            "CaptureLibrary"
        );
        assert_eq!(transport[0]["observation"]["outcome"], "Started");
        assert_eq!(transport[1]["observation"]["stage"], "Release");
        assert_eq!(transport[1]["observation"]["outcome"], "Failed");
        assert_eq!(
            transport[2]["observation"]["variax"]["operation"],
            "CaptureLibrary"
        );
        assert_eq!(transport[2]["observation"]["outcome"], "Failed");
    }
}
