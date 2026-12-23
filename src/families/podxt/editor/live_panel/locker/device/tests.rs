use super::*;
use crate::editor::podxt_panel::live_panel::tests::FakeLock;
use line6_devices::session::{Path as MidiPath, Request, RouteClass};
use std::{cell::Cell, collections::VecDeque};

struct SyncLink<'a> {
    route: RouteClass,
    held: &'a Cell<bool>,
    steps: VecDeque<(Vec<u8>, Option<Vec<u8>>)>,
    reply: Option<Vec<u8>>,
    clock: Duration,
}

impl Link for SyncLink<'_> {
    fn path(&self) -> MidiPath {
        MidiPath::PodxtMidi
    }

    fn route_class(&self) -> RouteClass {
        self.route
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert!(self.held.get());
        let (expected, reply) = self.steps.pop_front().expect("unexpected Sync write");
        assert_eq!(bytes, expected);
        self.reply = reply;
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        assert!(self.held.get());
        self.clock += wait;
        Ok(self.reply.take())
    }

    fn elapsed(&self) -> Duration {
        self.clock
    }

    fn pause(&mut self, wait: Duration) {
        self.clock += wait;
    }
}

#[test]
fn locker_sync_uses_the_same_scoped_transcript_on_linux_and_windows() {
    for route in [RouteClass::LinuxPodxtRawMidi, RouteClass::WindowsPodxtUsb] {
        for replay in [false, true] {
            check_sync_transcript(route, replay);
        }
    }
}

fn check_sync_transcript(route: RouteClass, replay: bool) {
    let held = Cell::new(false);
    let released = Cell::new(false);
    let pending = AtomicBool::new(false);
    let log = TraceOperation::begin(variax_workbench::session_log::Endpoint::Podxt);
    let tone = podxt::TonePayload::from_bytes([0; podxt::EDIT_BUFFER_LEN - 8]).unwrap();
    let slots = [
        Location::new(BankKind::Tones, 1).unwrap(),
        Location::new(BankKind::AmpSetups, 0).unwrap(),
    ];
    let current_slot = if replay {
        Location::new(BankKind::Tones, 0).unwrap()
    } else {
        slots[0]
    };
    let prepared = podxt::prepare_editor_block(
        slots
            .into_iter()
            .map(|slot| (slot, tone.clone(), tone.clone())),
    )
    .unwrap();
    let mut steps = VecDeque::from([(
        podxt::PodxtRequest::Identity.bytes(),
        Some(variax_workbench::identity_stage::bridge_reply()),
    )]);
    for slot in slots {
        let mut send = vec![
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
        send.extend_from_slice(&tone.edit_dump().raw[7..]);
        steps.push_back((send, None));
    }
    steps.push_back((
        vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7],
        Some(vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7]),
    ));
    steps.push_back((
        if replay {
            tone.edit_dump().raw
        } else {
            vec![0xc0, 1]
        },
        None,
    ));
    let current = podxt::EditorSyncCurrent {
        saved: StoredTone {
            location: current_slot,
            tone: tone.edit_dump(),
        },
        draft: replay.then_some(tone),
    };

    let completion = with_session(
        || false,
        &pending,
        || {
            assert!(!held.replace(true));
            Ok(FakeLock(&held))
        },
        |_, run| {
            let (result, release) = run_owned_link(
                SyncLink {
                    route,
                    held: &held,
                    steps,
                    reply: None,
                    clock: Duration::ZERO,
                },
                &pending,
                run,
                |link| {
                    checked_release(Some(&log), || {
                        assert!(held.get());
                        assert!(link.steps.is_empty() && link.reply.is_none());
                        released.set(true);
                        Ok::<_, String>(())
                    })
                },
            );
            release?;
            result
        },
        hardware_gates::PodxtLockerStorePolicy,
        Some(log.clone()),
        |session| sync_on(session, prepared, Some(current), &pending, || false, &log),
    )
    .unwrap();
    assert!(released.get() && !held.get());
    assert!(!pending.load(Ordering::Acquire));
    completion.result.unwrap();
    assert_eq!(
        completion
            .entries
            .iter()
            .map(|entry| entry.location)
            .collect::<Vec<_>>(),
        slots
    );
    let selection = completion.selection.unwrap();
    assert_eq!(selection.saved.location, current_slot);
    assert_eq!(selection.edited.is_some(), replay);
}
