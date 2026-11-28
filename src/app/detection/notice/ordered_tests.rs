use super::*;
use line6_devices::{
    family::podxt::{
        BankKind, CachedRecall, EditorBuffer, EditorRecall, Global, Packs, PodxtRequest,
        read_stored_tone_tracking_saves, recall_live_channel, try_cached_recall,
    },
    gate::{GatePolicy, Operation},
    session::{Link, Path, Quiet, Request, Session},
};
use std::{collections::VecDeque, time::Duration};

struct ReadAndRecall;

impl GatePolicy for ReadAndRecall {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::PodxtIdentity
                | Operation::PodxtRead
                | Operation::PodxtLibraryRead
                | Operation::PodxtGlobalRead
                | Operation::PodxtPackQuery
                | Operation::PodxtChannelSwitch
        )
    }
}

type Exchange = (PodxtRequest, Vec<Vec<u8>>);

#[derive(Default)]
struct Wire {
    requests: VecDeque<Exchange>,
    pending: VecDeque<Vec<u8>>,
    elapsed: Duration,
    closed: bool,
}

impl Link for Wire {
    fn path(&self) -> Path {
        Path::PodxtMidi
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert!(self.pending.is_empty(), "queued MIDI before write");
        let (expected, packets) = self.requests.pop_front().expect("unexpected request");
        assert_eq!(bytes, expected.bytes());
        self.pending.extend(packets);
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if self.closed {
            return Err("fake descriptor closed".into());
        }
        let packet = self.pending.pop_front();
        if packet.is_none() {
            self.elapsed += wait;
        }
        Ok(packet)
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }
}

fn slot(index: u16) -> Location {
    Location::new(BankKind::Tones, index).unwrap()
}

fn save(bank: u8, index: u8) -> Vec<u8> {
    vec![0xf0, 0, 1, 12, 3, 0x24, bank, index, 0xf7]
}

fn identity() -> Exchange {
    (
        PodxtRequest::Identity,
        vec![variax_workbench::identity_stage::bridge_reply()],
    )
}

fn global(field: Global, value: u8) -> Exchange {
    (
        PodxtRequest::QueryGlobal(field),
        vec![vec![
            0xf0,
            0,
            1,
            12,
            3,
            0x56,
            field.id(),
            0,
            0,
            value >> 4,
            value & 15,
            0xf7,
        ]],
    )
}

fn current(index: u8) -> Exchange {
    global(Global::CurrentChannel, index)
}

fn stored(tone: &StoredTone) -> Exchange {
    (
        PodxtRequest::Stored(tone.location),
        vec![tone.tone.raw.clone()],
    )
}

fn tone(index: u16, name: &[u8]) -> StoredTone {
    let mut raw = vec![0; 168];
    raw[..7].copy_from_slice(&[0xf0, 0, 1, 12, 3, 0x74, 10]);
    raw[7..7 + name.len()].copy_from_slice(name);
    raw[167] = 0xf7;
    StoredTone {
        location: slot(index),
        tone: line6_devices::family::podxt::EditBuffer::parse(raw).unwrap(),
    }
}

fn refresh(
    session: &mut Session<'_, Wire>,
    listener: &SaveListener,
    location: Location,
) -> Option<FreshSavedSlot> {
    let proof = listener.begin_saved_slot_refresh(location).unwrap();
    let mut pending = false;
    let result = read_stored_tone_tracking_saves(session, location, || false, &mut pending)
        .unwrap()
        .unwrap();
    assert!(!pending);
    listener.ingress.reconcile_saved_slot(proof, result)
}

#[test]
fn one_receiver_keeps_coverage_through_passive_input_addressed_reads_and_recall() {
    let ingress = Arc::new(PodxtSaveIngress::default());
    let listener = ingress.begin();
    let source = tone(5, b"Playing");
    let target = tone(6, b"Target");
    let unrelated = save(2, 5);
    let mut target_reply = stored(&target);
    // The first chunk contains the complete addressed reply and the start of
    // an unrelated save. The rest arrives during the same read's settle time.
    target_reply.1[0].extend(&unrelated[..7]);
    target_reply.1.push(unrelated[7..].to_vec());
    let first = save(1, 12);
    let second = [first[7..].to_vec(), save(3, 12), vec![0xc0, 5]].concat();
    let mut log = Quiet;
    let mut session = Session::new(
        Wire {
            requests: [
                identity(),
                stored(&source),
                target_reply,
                identity(),
                current(5),
                global(Global::Edited, 0),
                (PodxtRequest::Program(slot(6)), vec![]),
                current(6),
                global(Global::Edited, 0),
            ]
            .into(),
            pending: [first[..7].to_vec(), second].into(),
            ..Wire::default()
        },
        &ReadAndRecall,
        &mut log,
    )
    .with_receive_observer(&listener);

    let initial = ingress.revision();
    assert_eq!(session.poll(Duration::ZERO).unwrap(), Some(vec![]));
    assert_eq!(ingress.revision(), initial);
    let events = session.poll(Duration::ZERO).unwrap().unwrap();
    assert_eq!(events.last(), Some(&Event::Short(vec![0xc0, 5])));
    {
        let state = ingress.state.lock().unwrap();
        let fx = Location::new(BankKind::FxSetups, 12).unwrap();
        assert_eq!(state.slots[&slot(12).address()], initial + 1);
        assert_eq!(state.slots[&fx.address()], initial + 2);
    }
    line6_devices::family::podxt::identify_podxt_live(&mut session).unwrap();
    let a = refresh(&mut session, &listener, slot(5)).unwrap();
    let b = refresh(&mut session, &listener, slot(6)).unwrap();
    assert_eq!(ingress.revision(), initial + 3);

    let current = EditorBuffer {
        channel: slot(5),
        tone: a.stored.tone.clone(),
        packs: Packs(0),
    };
    let observed = || {
        ingress.fresh_saved_slot(slot(5), &a).is_some()
            && ingress.fresh_saved_slot(slot(6), &b).is_some()
    };
    let picked = try_cached_recall(
        &mut session,
        slot(6),
        CachedRecall {
            current: &current,
            source: &a.stored.tone,
            destination: &b.stored,
            still_observed: &observed,
        },
        || false,
        &mut false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(picked.tone, target.tone);
    assert!(observed());
    assert!(session.link.requests.is_empty());
    assert!(session.link.pending.is_empty());

    session.receive_gap(); // Closing or yielding the descriptor ends only this epoch.
    assert!(!observed());
}

#[test]
fn save_after_a_global_reply_forces_checked_fallback_on_the_same_receiver() {
    let ingress = Arc::new(PodxtSaveIngress::default());
    let listener = ingress.begin();
    let a = tone(5, b"Playing");
    let old = tone(6, b"Old target");
    let new = tone(6, b"New target");
    let edit = |tone: &StoredTone| (PodxtRequest::EditBuffer, vec![tone.tone.raw.clone()]);
    let mut edited = global(Global::Edited, 0);
    edited.1[0].extend(save(1, 6));

    let mut log = Quiet;
    let mut session = Session::new(
        Wire {
            requests: [
                identity(),
                stored(&a),
                stored(&old),
                identity(),
                current(5),
                edited,
                // The checked fallback re-reads the live and addressed tones
                // before the only Program Change in this transaction.
                identity(),
                current(5),
                edit(&a),
                stored(&a),
                stored(&new),
                (
                    PodxtRequest::InstalledPacks,
                    vec![vec![0xf0, 0, 1, 12, 3, 0x0e, 10, 0, 0xf7]],
                ),
                edit(&a),
                current(5),
                (PodxtRequest::Program(slot(6)), vec![]),
                edit(&new),
                current(6),
            ]
            .into(),
            ..Wire::default()
        },
        &ReadAndRecall,
        &mut log,
    )
    .with_receive_observer(&listener);
    line6_devices::family::podxt::identify_podxt_live(&mut session).unwrap();
    let source = refresh(&mut session, &listener, slot(5)).unwrap();
    let target = refresh(&mut session, &listener, slot(6)).unwrap();
    let current = EditorBuffer {
        channel: slot(5),
        tone: a.tone.clone(),
        packs: Packs(0),
    };
    let before = ingress.revision();
    let mut pending = false;
    assert!(
        try_cached_recall(
            &mut session,
            slot(6),
            CachedRecall {
                current: &current,
                source: &source.stored.tone,
                destination: &target.stored,
                still_observed: &|| ingress.fresh_saved_slot(slot(6), &target).is_some(),
            },
            || false,
            &mut pending,
        )
        .unwrap()
        .is_none()
    );
    assert!(!pending);
    assert_eq!(ingress.revision(), before + 1);
    assert!(ingress.fresh_saved_slot(slot(6), &target).is_none());
    assert!(ingress.fresh_saved_slot(slot(5), &source).is_some());
    let EditorRecall::Playing(result) =
        recall_live_channel(&mut session, slot(6), None, || false).unwrap()
    else {
        panic!("checked recall should finish")
    };
    assert_eq!(result.tone, new.tone);
    assert!(session.link.requests.is_empty());
    assert!(session.link.pending.is_empty());
    assert_eq!(ingress.revision(), before + 1);
}

#[test]
fn same_slot_save_in_the_addressed_settle_window_refuses_freshness() {
    let ingress = Arc::new(PodxtSaveIngress::default());
    let listener = ingress.begin();
    let saved = tone(6, b"Target");
    let mut reply = stored(&saved);
    reply.1.push(save(1, 6));
    let mut log = Quiet;
    let mut session = Session::new(
        Wire {
            requests: [identity(), reply, stored(&saved)].into(),
            ..Wire::default()
        },
        &ReadAndRecall,
        &mut log,
    )
    .with_receive_observer(&listener);
    line6_devices::family::podxt::identify_podxt_live(&mut session).unwrap();
    assert!(refresh(&mut session, &listener, slot(6)).is_none());
    assert!(refresh(&mut session, &listener, slot(6)).is_some());
    assert!(session.link.requests.is_empty());
}

#[test]
fn loss_ambiguity_and_cancellation_revoke_evidence_before_reopen() {
    for interruption in ["closed", "ambiguous", "cancelled", "yield", "replaced"] {
        let ingress = Arc::new(PodxtSaveIngress::default());
        let listener = ingress.begin();
        let saved = tone(6, b"Target");
        let mut log = Quiet;
        let mut session = Session::new(
            Wire {
                requests: [identity(), stored(&saved)].into(),
                ..Wire::default()
            },
            &ReadAndRecall,
            &mut log,
        )
        .with_receive_observer(&listener);
        line6_devices::family::podxt::identify_podxt_live(&mut session).unwrap();
        let old = refresh(&mut session, &listener, slot(6)).unwrap();
        match interruption {
            "closed" => {
                session.link.closed = true;
                assert!(session.poll(Duration::ZERO).is_err());
            }
            "ambiguous" => {
                let before = ingress.revision();
                let mut broken = save(1, 8);
                broken.extend([0xf0, 0, 0xf0, 0x01, 0xf7]); // an abandoned SysEx
                session.link.pending.push_back(broken);
                session.poll(Duration::ZERO).unwrap();
                assert!(ingress.saved_since(before));
            }
            "cancelled" => {
                let mut outstanding = false;
                assert!(
                    read_stored_tone_tracking_saves(
                        &mut session,
                        slot(6),
                        || true,
                        &mut outstanding,
                    )
                    .is_err()
                );
                assert!(!outstanding);
            }
            "yield" => session.receive_gap(),
            "replaced" => ingress.interrupt(),
            _ => unreachable!(),
        }
        assert!(ingress.fresh_saved_slot(slot(6), &old).is_none());
        assert!(session.link.requests.is_empty());
        let reopened = ingress.begin();
        let mut log = Quiet;
        let mut new_receiver = Session::new(
            Wire {
                requests: [identity(), stored(&saved)].into(),
                ..Wire::default()
            },
            &ReadAndRecall,
            &mut log,
        )
        .with_receive_observer(&reopened);
        line6_devices::family::podxt::identify_podxt_live(&mut new_receiver).unwrap();
        assert!(refresh(&mut new_receiver, &reopened, slot(6)).is_some());
        assert!(ingress.fresh_saved_slot(slot(6), &old).is_none());
    }
}

#[test]
fn malformed_save_revokes_cached_recall_before_passive_or_reply_filtering() {
    use line6_devices::session::Wait;

    for (waiting, invalid_selector) in [
        (false, &[1, 0xf7][..]),     // truncated address
        (true, &[0, 6, 0xf7][..]),   // unknown bank
        (true, &[2, 127, 0xf7][..]), // out-of-range amp slot
    ] {
        let ingress = Arc::new(PodxtSaveIngress::default());
        let listener = ingress.begin();
        let source = tone(5, b"Playing");
        let target = tone(6, b"Target");
        let mut log = Quiet;
        let mut session = Session::new(
            Wire {
                requests: [identity(), stored(&source), stored(&target)].into(),
                ..Wire::default()
            },
            &ReadAndRecall,
            &mut log,
        )
        .with_receive_observer(&listener);
        line6_devices::family::podxt::identify_podxt_live(&mut session).unwrap();
        let a = refresh(&mut session, &listener, slot(5)).unwrap();
        let b = refresh(&mut session, &listener, slot(6)).unwrap();
        let observed = || {
            ingress.fresh_saved_slot(slot(5), &a).is_some()
                && ingress.fresh_saved_slot(slot(6), &b).is_some()
        };

        // The adjacent clip opcode carries no save evidence.
        let unrelated = [0xf0, 0, 1, 12, 3, 0x0f, 0xf7];
        session.link.pending.push_back(unrelated.to_vec());
        assert!(session.poll(Duration::ZERO).unwrap().is_some());
        assert!(observed());

        let mut packet = if waiting { unrelated.to_vec() } else { vec![] };
        packet.extend([0xf0, 0, 1, 12, 3, 0x24]);
        packet.extend(invalid_selector);
        session.link.pending.push_back(packet);
        if waiting {
            // A matching reply at the front cannot hide the malformed save.
            assert!(matches!(
                session.wait_for(
                    Duration::from_millis(100),
                    |reply| reply == unrelated,
                    false
                ),
                Ok(Wait::Found(_))
            ));
        } else {
            assert!(session.poll(Duration::ZERO).unwrap().is_some());
        }
        assert!(!observed());

        let current = EditorBuffer {
            channel: slot(5),
            tone: a.stored.tone.clone(),
            packs: Packs(0),
        };
        assert!(
            try_cached_recall(
                &mut session,
                slot(6),
                CachedRecall {
                    current: &current,
                    source: &a.stored.tone,
                    destination: &b.stored,
                    still_observed: &observed,
                },
                || false,
                &mut false,
            )
            .unwrap()
            .is_none()
        );
        assert!(session.link.requests.is_empty());
    }
}
