use line6_devices::family::variax::diagnostic::{Observation, Operation, Reason, Reply};
use serde::{Serialize, Serializer};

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
        StringLevelsStore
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
