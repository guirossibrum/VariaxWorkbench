use super::super::transfer::tests::{events, tone};
use super::*;
use crate::gate::{AllClosed, GatePolicy};
use crate::identity::tests::PODXT_LIVE;
use crate::session::testing::{AllowAll, Fake};
use crate::session::{Log, Quiet};

fn identity() -> Vec<u8> {
    let mut identity = PODXT_LIVE.to_vec();
    identity[12..16].copy_from_slice(&[0, 3, 0, 1]);
    identity
}

fn slot(index: u16) -> Location {
    Location::new(BankKind::Tones, index).unwrap()
}

fn plan(slot: Location) -> ConfirmedStore {
    PreparedStore {
        slot,
        original: Some(tone()),
        candidate: Some(tone()),
    }
    .confirm(&format!("STORE PODXT {}", slot.slot_name()))
    .unwrap()
}

type Script = Vec<(Vec<u8>, Vec<Vec<u8>>)>;

fn preflight(slot: Location) -> Script {
    vec![
        (PodxtRequest::Identity.bytes(), vec![identity()]),
        (
            PodxtRequest::Stored(slot).bytes(),
            vec![tone().edit_dump().raw],
        ),
    ]
}

fn replay(case: &str, slot: Location, readback: Option<EditBuffer>) -> Script {
    let mut script = preflight(slot);
    let frames = events(case, "out ");
    let replies = events(case, "in ");
    script.push((frames[0].clone(), vec![]));
    script.push((frames[1].clone(), replies));
    if let Some(dump) = readback {
        script.push((PodxtRequest::Stored(slot).bytes(), vec![dump.raw]));
    }
    script
}

#[test]
fn store_and_block_end_match_original_transcripts_at_three_slot_addresses() {
    for (case, index) in [("ok-16d", 63), ("ok-17a", 64), ("ok-32d", 127)] {
        let slot = slot(index);
        let script = replay(case, slot, Some(tone().edit_dump()));
        let control = StoreControl::default();
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut quiet,
        );
        let result = store_tone(&mut session, plan(slot), &control).unwrap();
        let StoreResult::Verified {
            slot: actual,
            tone: echoed,
        } = result
        else {
            panic!("expected verified readback: {result:?}");
        };
        assert_eq!(actual, slot);
        assert_eq!(echoed.raw, tone().edit_dump().raw);
        assert!(control.started());
        assert!(!control.cancel());
        session.link.assert_finished();
    }
}

#[test]
fn negative_reply_silence_and_readback_mismatch_report_slot_state_unknown() {
    let slot = slot(64);
    let control = StoreControl::default;
    for (case, expected) in [("fail", "03 51"), ("timeout", "within 7 seconds")] {
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, replay(case, slot, None)),
            &AllowAll,
            &mut quiet,
        );
        let result = store_tone(&mut session, plan(slot), &control()).unwrap();
        assert!(
            matches!(result, StoreResult::SlotStateUnknown { reason, .. } if reason.contains(expected))
        );
        session.link.assert_finished();
    }
    let mut quiet = Quiet;
    let mut mismatch = tone().edit_dump();
    mismatch.raw[39 + 13] = 23;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, replay("ok-17a", slot, Some(mismatch))),
        &AllowAll,
        &mut quiet,
    );
    let result = store_tone(&mut session, plan(slot), &control()).unwrap();
    assert!(
        matches!(result, StoreResult::SlotStateUnknown { reason, .. } if reason.contains("byte for byte"))
    );
    session.link.assert_finished();
}

// The 03 73 request carries the slot address. The 03 74 reply has no slot
// address to check, so exercise failures the transaction can observe.
fn assert_unverified_after_ack(replies: Vec<Vec<u8>>, expected_reason: &str) {
    let slot = slot(64); // 17A, wire address 01 40.
    let mut script = replay("ok-17a", slot, None);
    script.push((
        vec![0xf0, 0, 1, 0x0c, 3, 0x73, 1, 0x40, 0, 0, 0xf7],
        replies,
    ));
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, script),
        &AllowAll,
        &mut quiet,
    );
    let result = store_tone(&mut session, plan(slot), &StoreControl::default()).unwrap();
    let StoreResult::SlotStateUnknown {
        slot: unverified,
        reason,
    } = result
    else {
        panic!("expected unknown slot state: {result:?}");
    };
    assert_eq!(unverified, slot);
    assert!(reason.contains(expected_reason), "{reason}");
    // After the store and block end, the fake permits exactly one write:
    // the addressed verification request. Any extra write fails the script.
    session.link.assert_finished();
}

#[test]
fn acknowledged_store_with_no_verification_dump_reports_slot_state_unknown() {
    assert_unverified_after_ack(vec![], "No dump for stored tone 17A.");
}

#[test]
fn acknowledged_store_with_a_short_verification_dump_reports_slot_state_unknown() {
    let mut short_dump = tone().edit_dump().raw;
    short_dump.remove(short_dump.len() - 2); // Keep EOX but leave the payload short.
    assert_unverified_after_ack(vec![short_dump], "Unexpected SysEx reply:");
}

#[test]
fn acknowledged_store_with_unfinished_verification_sysex_reports_slot_state_unknown() {
    let mut unfinished_dump = tone().edit_dump().raw;
    assert_eq!(unfinished_dump.pop(), Some(0xf7));
    assert_unverified_after_ack(
        vec![unfinished_dump],
        "Unfinished SysEx during a stored PODxt read.",
    );
}

#[test]
fn typed_confirmation_and_closed_policy_stop_before_store() {
    let slot = slot(64);
    let prepared = plan(slot).0;
    assert!(prepared.confirm("STORE PODXT 17B").is_err());

    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, vec![]),
        &AllClosed,
        &mut quiet,
    );
    let control = StoreControl::default();
    assert!(
        store_tone(&mut session, plan(slot), &control)
            .unwrap_err()
            .contains("closed")
    );
    assert!(!control.started());
    assert!(session.link.writes.is_empty());
}

#[test]
fn cancellation_immediately_before_dispatch_prevents_both_write_frames() {
    struct CancelOnDump<'a>(&'a StoreControl);

    impl Log for CancelOnDump<'_> {
        fn line(&mut self, line: String) {
            if line.contains("IN  f0 00 01 0c 03 74") {
                assert!(self.0.cancel());
            }
        }
    }

    let slot = slot(64);
    let control = StoreControl::default();
    let mut log = CancelOnDump(&control);
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, preflight(slot)),
        &AllowAll,
        &mut log,
    );
    let result = store_tone(&mut session, plan(slot), &control);
    assert!(result.unwrap_err().contains("cancelled"));
    assert!(!control.started());
    session.link.assert_finished();
}

#[test]
fn first_transport_error_is_indeterminate_and_is_never_retried() {
    let slot = slot(64);
    let mut script = preflight(slot);
    script.push((events("fail", "out ").remove(0), vec![]));
    let mut link = Fake::from_bytes(Path::PodxtMidi, script);
    link.fail_at.push(2);
    let mut quiet = Quiet;
    let mut session = Session::new(link, &AllowAll, &mut quiet);
    let result = store_tone(&mut session, plan(slot), &StoreControl::default()).unwrap();
    assert!(
        matches!(result, StoreResult::SlotStateUnknown { reason, .. } if reason.contains("simulated write failure"))
    );
    session.link.assert_finished();
}

struct BusyInbox(Duration);

impl Link for BusyInbox {
    fn path(&self) -> Path {
        Path::PodxtMidi
    }
    fn write(&mut self, _: &[u8]) -> Result<(), String> {
        panic!("wait must never write")
    }
    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.pause(wait);
        // A foreign ACK with the same status and unrelated PODxt Clip SysEx.
        Ok(Some(vec![
            0xf0, 0, 1, 0x0c, 7, 0x50, 0xf7, 0xf0, 0, 1, 0x0c, 3, 0x0f, 0xf7,
        ]))
    }
    fn elapsed(&self) -> Duration {
        self.0
    }
    fn pause(&mut self, duration: Duration) {
        self.0 += duration;
    }
}

#[test]
fn unrelated_frames_cannot_extend_the_seven_second_deadline() {
    let mut quiet = Quiet;
    let mut session = Session::new(BusyInbox(Duration::ZERO), &AllClosed, &mut quiet);
    assert!(
        wait_for_store(&mut session, false, None)
            .unwrap_err()
            .contains("within 7 seconds")
    );
    assert_eq!(session.link.elapsed(), STORE_WAIT);
}

#[test]
fn stale_destination_and_unavailable_readback_gate_prevent_dispatch() {
    let slot = slot(64);
    let mut script = preflight(slot);
    script[1].1[0][39 + 7] = 32; // Even live-state CC bytes must match a stored-slot backup.
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, script),
        &AllowAll,
        &mut quiet,
    );
    assert!(
        store_tone(&mut session, plan(slot), &StoreControl::default())
            .unwrap_err()
            .contains("differs")
    );
    session.link.assert_finished();

    struct NoLibrary;
    impl GatePolicy for NoLibrary {
        fn allows(&self, op: Operation) -> bool {
            op != Operation::PodxtLibraryRead
        }
    }
    let mut script = preflight(slot);
    script.truncate(1);
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, script),
        &NoLibrary,
        &mut quiet,
    );
    assert!(
        store_tone(&mut session, plan(slot), &StoreControl::default())
            .unwrap_err()
            .contains("PodxtLibraryRead")
    );
    session.link.assert_finished();
}

#[test]
fn setup_slots_use_their_own_addresses_and_the_same_store_transaction() {
    for (kind, index, address, label) in [
        (BankKind::AmpSetups, 0, [0, 64], "AMP 1"),
        (BankKind::AmpSetups, 64, [2, 0], "AMP 65"),
        (BankKind::AmpSetups, 106, [2, 42], "AMP 107"),
        (BankKind::FxSetups, 63, [1, 63], "FX 64"),
    ] {
        let slot = Location::new(kind, index).unwrap();
        let original = tone();
        let mut bytes = *original.as_bytes();
        bytes[32 + 13] = 27;
        let candidate = TonePayload::from_bytes(bytes).unwrap();
        let prepared = PreparedStore {
            slot,
            original: Some(original),
            candidate: Some(candidate.clone()),
        };
        assert_eq!(prepared.confirmation(), format!("STORE PODXT {label}"));
        let confirm = prepared.confirm(&format!("STORE PODXT {label}")).unwrap();
        let mut script = preflight(slot);
        let mut payload = vec![0xf0, 0, 1, 0x0c, 3, 0x71, 0x0a, address[0], address[1]];
        payload.extend(bytes);
        payload.push(0xf7);
        script.extend([
            (payload, vec![]),
            (
                vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7],
                vec![vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7]],
            ),
            (
                PodxtRequest::Stored(slot).bytes(),
                vec![candidate.edit_dump().raw],
            ),
        ]);
        let mut quiet = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut quiet,
        );
        let result = store_tone(&mut session, confirm, &StoreControl::default()).unwrap();
        assert!(matches!(result, StoreResult::Verified { slot: stored, .. } if stored == slot));
        session.link.assert_finished();
    }
}

#[test]
fn single_slot_editor_store_uses_only_original_store_and_commit_frames() {
    for (case, index, failure) in [
        ("ok-16d", 63, None),
        ("ok-17a", 64, None),
        ("ok-32d", 127, None),
        ("fail", 64, Some("03 51")),
        ("timeout", 64, Some("within 7 seconds")),
    ] {
        let slot = slot(index);
        let mut script = replay(case, slot, None);
        script.remove(1); // Editor preserves identity but has no addressed read.
        for route in [
            crate::session::RouteClass::Unspecified,
            crate::session::RouteClass::WindowsPodxtUsb,
        ] {
            let mut log = Quiet;
            let mut link = Fake::from_bytes(Path::PodxtMidi, script.clone());
            link.route = route;
            let mut session = Session::new(link, &AllowAll, &mut log);
            let control = StoreControl::default();
            let result = store_editor_tone(&mut session, plan(slot), &control).unwrap();
            match (result, failure) {
                (
                    EditorStoreResult::Acknowledged {
                        slot: actual,
                        tone: sent,
                    },
                    None,
                ) => {
                    assert_eq!(actual, slot);
                    assert_eq!(sent, tone().edit_dump());
                }
                (
                    EditorStoreResult::SlotStateUnknown {
                        slot: actual,
                        reason,
                    },
                    Some(expected),
                ) => {
                    assert_eq!(actual, slot);
                    assert!(reason.contains(expected), "{reason}");
                }
                (actual, expected) => {
                    panic!("unexpected outcome {actual:?}, expected {expected:?}")
                }
            }
            assert!(control.started());
            session.link.assert_finished();
        }
    }
}

#[test]
fn unrelated_sysex_restarts_only_the_editors_seven_second_wait() {
    struct TimedReplies {
        time: Duration,
        replies: std::collections::VecDeque<(Duration, Vec<u8>)>,
    }

    impl Link for TimedReplies {
        fn path(&self) -> Path {
            Path::PodxtMidi
        }

        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            panic!("reply wait must not send")
        }

        fn read(&mut self, window: Duration) -> Result<Option<Vec<u8>>, String> {
            self.time += window;
            Ok(self
                .replies
                .front()
                .is_some_and(|(when, _)| *when <= self.time)
                .then(|| self.replies.pop_front().unwrap().1))
        }

        fn elapsed(&self) -> Duration {
            self.time
        }

        fn pause(&mut self, duration: Duration) {
            self.time += duration;
        }
    }

    let mut log = Quiet;
    for editor in [false, true] {
        let link = TimedReplies {
            time: Duration::ZERO,
            replies: [
                (
                    Duration::from_secs(6),
                    vec![0xf0, 0, 1, 0x0c, 3, 0x0f, 0xf7],
                ),
                (
                    Duration::from_secs(12),
                    vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7],
                ),
            ]
            .into(),
        };
        let mut session = Session::new(link, &AllowAll, &mut log);
        assert_eq!(wait_for_store(&mut session, editor, None).is_ok(), editor);
    }
}

#[test]
fn editor_batch_sends_tone_amp_and_fx_in_one_block_and_uses_first_decisive_reply() {
    let slots = [
        slot(127),
        Location::new(BankKind::AmpSetups, 106).unwrap(),
        Location::new(BankKind::FxSetups, 63).unwrap(),
    ];
    for (receipt, expected) in [(0x50, true), (0x51, false)] {
        let mut script = vec![(PodxtRequest::Identity.bytes(), vec![identity()])];
        for slot in slots {
            let mut bytes = vec![
                0xf0,
                0,
                1,
                0x0c,
                3,
                0x71,
                0x0a,
                (slot.address() >> 7) as u8,
                (slot.address() & 0x7f) as u8,
            ];
            bytes.extend(&tone().edit_dump().raw[7..]);
            script.push((bytes, vec![]));
        }
        script.push((
            vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7],
            vec![
                [
                    [0xf0, 0, 1, 0x0c, 4, 0x50, 0xf7], // Wrong family.
                    [0xf0, 0, 1, 0x0c, 3, receipt, 0xf7],
                    [
                        0xf0,
                        0,
                        1,
                        0x0c,
                        3,
                        if expected { 0x51 } else { 0x50 },
                        0xf7,
                    ],
                ]
                .concat(),
            ],
        ));
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut log,
        );
        let result = store_editor_block(
            &mut session,
            slots.map(|slot| plan(slot).0),
            &StoreControl::default(),
            || false,
        )
        .unwrap();
        match result {
            EditorBlockResult::Acknowledged(entries) => {
                assert!(expected);
                assert_eq!(
                    entries
                        .iter()
                        .map(|entry| entry.location)
                        .collect::<Vec<_>>(),
                    slots
                );
                assert!(entries.iter().all(|entry| entry.tone == tone().edit_dump()));
            }
            EditorBlockResult::Unknown {
                slots: attempted,
                reason,
            } => {
                assert!(!expected);
                assert_eq!(attempted, slots);
                assert!(reason.contains("03 51"), "{reason}");
            }
        }
        session.link.assert_finished();
    }
}

#[test]
fn editor_batch_cancelled_before_dispatch_sends_no_messages() {
    let mut log = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, vec![]),
        &AllowAll,
        &mut log,
    );
    let result = store_editor_block(
        &mut session,
        [plan(slot(0)).0],
        &StoreControl::default(),
        || true,
    );
    assert!(result.is_err());
    session.link.assert_finished();
}

#[test]
fn editor_sync_reselects_saved_or_unsynchronized_current_patch_without_reads() {
    let current_slot = slot(12);
    let saved = tone();
    let mut bytes = *saved.as_bytes();
    bytes[0] ^= 1;
    let draft = TonePayload::from_bytes(bytes).unwrap();
    for (current_draft, stored_current, expect_edit) in [
        (false, false, false),
        (true, false, true),
        (true, true, false),
    ] {
        let expected = if expect_edit {
            draft.edit_dump().raw
        } else {
            vec![0xc0, 12]
        };
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, vec![(expected, vec![])]),
            &AllowAll,
            &mut log,
        );
        let acknowledged: Vec<_> = stored_current
            .then(|| StoredTone {
                location: current_slot,
                tone: draft.edit_dump(),
            })
            .into_iter()
            .collect();
        let selection = reselect_after_editor_sync(
            &mut session,
            EditorSyncCurrent {
                saved: StoredTone {
                    location: current_slot,
                    tone: saved.edit_dump(),
                },
                draft: current_draft.then(|| draft.clone()),
            },
            &acknowledged,
        )
        .unwrap();
        assert_eq!(selection.saved.location, current_slot);
        assert_eq!(
            selection.saved.tone,
            if stored_current {
                draft.edit_dump()
            } else {
                saved.edit_dump()
            }
        );
        assert_eq!(selection.edited, expect_edit.then(|| draft.edit_dump()));
        session.link.assert_finished();
    }
}
