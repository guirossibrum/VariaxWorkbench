//! Offline projection of the 3.10 preset-store handler after it accepts the
//! index and trailer. Source: the ordered flash calls in
//! docs/research/firmware-variax-dispatch.md. A stop during a call records its
//! invocation without assuming it returned or knowing what reached flash.

use super::{Effect, Outcome, full, guitar, receiver, replay};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlashCall {
    StageSpare,
    MarkTargetForReplacement,
    EraseTarget,
    ProgramTarget,
    EraseSpare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    BeforeFlash,
    During(FlashCall),
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlashEvidence {
    UntouchedByHandler,
    UnknownAfterAttempt,
}

struct StoreTrace {
    calls: Vec<FlashCall>,
    target: FlashEvidence,
    spare: FlashEvidence,
    reply_intent: Option<u8>,
}

impl StoreTrace {
    fn observe_reply(&self, delivered: bool) -> Option<u8> {
        self.reply_intent.filter(|_| delivered)
    }
}

fn trace_accepted_store(stop: Stop) -> StoreTrace {
    use FlashCall::*;
    use FlashEvidence::*;

    let mut trace = StoreTrace {
        calls: Vec::new(),
        target: UntouchedByHandler,
        spare: UntouchedByHandler,
        reply_intent: None,
    };
    if stop == Stop::BeforeFlash {
        return trace;
    }
    for call in [
        StageSpare,
        MarkTargetForReplacement,
        EraseTarget,
        ProgramTarget,
        EraseSpare,
    ] {
        trace.calls.push(call);
        match call {
            StageSpare | EraseSpare => trace.spare = UnknownAfterAttempt,
            MarkTargetForReplacement | EraseTarget | ProgramTarget => {
                trace.target = UnknownAfterAttempt;
            }
        }
        if stop == Stop::During(call) {
            return trace;
        }
    }
    // The reply path is reached only after the flash helper returns.
    trace.reply_intent = Some(0x71);
    trace
}

// Supply an admissible synthetic host sequence. Host shape and updater
// refusal are exercised by replay; the flash trace starts at the separate
// application-handler boundary and models no bridge delivery or flash cells.
fn accepted_store_fixture(index: u8, stop: Stop) -> StoreTrace {
    let mut model = receiver();
    let mut trace = None;
    let frames = [
        guitar(0x2a, &[1]),
        full(),
        guitar(0x61, &[index]),
        guitar(0x2a, &[0]),
    ];
    assert_eq!(
        replay(frames, |frame| {
            match frame[6] {
                0x43 => assert_eq!(
                    model.receive(frame[6], &frame[7..]),
                    Outcome::Complete(&[Effect::Reload])
                ),
                0x61 => {
                    assert_eq!(&frame[7..], &[index, 0xf7]);
                    trace = Some(trace_accepted_store(stop));
                }
                _ => {}
            }
        }),
        Ok(BTreeSet::from([0x43, 0x61]))
    );
    trace.unwrap()
}

#[test]
fn application_store_stops_at_each_abstract_flash_call() {
    use FlashCall::*;
    use FlashEvidence::*;

    let ordered = [
        StageSpare,
        MarkTargetForReplacement,
        EraseTarget,
        ProgramTarget,
        EraseSpare,
    ];
    for (stop, expected_calls, target, spare, reply) in [
        (
            Stop::BeforeFlash,
            0,
            UntouchedByHandler,
            UntouchedByHandler,
            None,
        ),
        (
            Stop::During(StageSpare),
            1,
            UntouchedByHandler,
            UnknownAfterAttempt,
            None,
        ),
        (
            Stop::During(MarkTargetForReplacement),
            2,
            UnknownAfterAttempt,
            UnknownAfterAttempt,
            None,
        ),
        (
            Stop::During(EraseTarget),
            3,
            UnknownAfterAttempt,
            UnknownAfterAttempt,
            None,
        ),
        (
            Stop::During(ProgramTarget),
            4,
            UnknownAfterAttempt,
            UnknownAfterAttempt,
            None,
        ),
        (
            Stop::During(EraseSpare),
            5,
            UnknownAfterAttempt,
            UnknownAfterAttempt,
            None,
        ),
        (
            Stop::None,
            5,
            UnknownAfterAttempt,
            UnknownAfterAttempt,
            Some(0x71),
        ),
    ] {
        let trace = accepted_store_fixture(0, stop);
        assert_eq!(trace.calls, ordered[..expected_calls], "{stop:?}");
        assert_eq!(trace.target, target, "{stop:?}");
        assert_eq!(trace.spare, spare, "{stop:?}");
        assert_eq!(trace.reply_intent, reply, "{stop:?}");
        assert_eq!(trace.observe_reply(true), reply, "{stop:?}");
    }
}

#[test]
fn application_store_reply_loss_and_unaddressed_reply_leave_flash_unverified() {
    let interrupted = accepted_store_fixture(0, Stop::During(FlashCall::StageSpare));
    let completed = accepted_store_fixture(0, Stop::None);
    let other_slot = accepted_store_fixture(1, Stop::None);

    assert_eq!(completed.reply_intent, Some(0x71));
    assert_eq!(
        completed.observe_reply(false),
        interrupted.observe_reply(true)
    );
    assert_eq!(completed.observe_reply(false), None);
    assert_eq!(completed.target, FlashEvidence::UnknownAfterAttempt);
    assert_eq!(completed.spare, FlashEvidence::UnknownAfterAttempt);

    let received = completed.observe_reply(true);
    assert_eq!(received, Some(0x71));
    assert_eq!(received, other_slot.observe_reply(true));
    // A difference handler can issue the same unaddressed reply. A bare
    // opcode does not provide provenance or verify the intended slot.
    let mut edit = receiver();
    let Outcome::Complete([Effect::Reply(difference_reply), Effect::Reload]) =
        edit.receive(0x3b, &[0xf7])
    else {
        panic!("expected the difference reply before reload");
    };
    assert_eq!(received, Some(*difference_reply));
}
