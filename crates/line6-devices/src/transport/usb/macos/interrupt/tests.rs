use super::*;
use crate::family::podxt::{Location, save_notification};
use crate::midi::{Assembler, Event};
use std::collections::VecDeque;

const WAIT: Duration = Duration::from_millis(20);
const SAVE: [u8; 9] = [0xf2, 0, 1, 12, 3, 0x24, 1, 5, 0xf7];
const NORMALIZED_SAVE: [u8; 9] = [0xf0, 0, 1, 12, 3, 0x24, 1, 5, 0xf7];

enum Step {
    Submit(u64, Result<(), String>),
    Wait(Result<Option<Completion>, String>),
    Cancel(Result<(), String>),
    Release(Result<(), String>),
    Quarantine,
}

impl Step {
    fn submit(ticket: u64) -> Self {
        Self::Submit(ticket, Ok(()))
    }

    fn deadline() -> Self {
        Self::Wait(Ok(None))
    }

    fn completion(ticket: u64, status: Status, actual: Option<usize>, buffer: &[u8]) -> Self {
        Self::Wait(Ok(Some(Completion {
            ticket,
            status,
            actual,
            buffer: buffer.to_vec(),
        })))
    }

    fn packet(ticket: u64, packet: &[u8]) -> Self {
        Self::completion(ticket, Status::Completed, Some(packet.len()), packet)
    }
}

struct Script {
    steps: VecDeque<Step>,
    active: Option<u64>,
    #[cfg(target_os = "linux")]
    rig: Option<crate::device_lock::DeviceLock>,
}

impl Script {
    fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            steps: steps.into_iter().collect(),
            active: None,
            #[cfg(target_os = "linux")]
            rig: None,
        }
    }

    fn next(&mut self) -> Step {
        self.steps.pop_front().expect("unexpected backend call")
    }
}

impl InterruptBackend for Script {
    fn submit(&mut self, ticket: u64, endpoint: u8, capacity: usize) -> Result<(), String> {
        let Step::Submit(expected, result) = self.next() else {
            panic!("unexpected submission");
        };
        assert_eq!((ticket, endpoint, capacity), (expected, 0x84, 16));
        assert!(self.active.is_none(), "overlapping endpoint reads");
        if result.is_ok() {
            self.active = Some(ticket);
        }
        result
    }

    fn wait(&mut self, wait: Duration) -> Result<Option<Completion>, String> {
        let Step::Wait(result) = self.next() else {
            panic!("unexpected wait");
        };
        assert_eq!(wait, WAIT);
        assert!(self.active.is_some());
        if let Ok(Some(completion)) = &result
            && self.active == Some(completion.ticket)
        {
            self.active = None;
        }
        result
    }

    fn cancel(&mut self) -> Result<(), String> {
        let Step::Cancel(result) = self.next() else {
            panic!("unexpected cancellation");
        };
        assert!(self.active.is_some());
        result
    }

    fn checked_release(&mut self) -> Result<(), String> {
        let Step::Release(result) = self.next() else {
            panic!("unexpected release");
        };
        assert!(
            self.active.is_none(),
            "released with a callback outstanding"
        );
        result
    }
    fn quarantine_pending(&mut self) {
        assert!(matches!(self.next(), Step::Quarantine));
        assert!(self.active.is_some());
        assert!(self.steps.is_empty());
    }
}

fn finish(mut receiver: Receiver<Script>, expected: Result<(), String>) {
    assert_eq!(receiver.finish(), expected);
    assert_eq!(receiver.finish(), expected, "checked result is retained");
    assert_eq!(receiver.poll(WAIT), Ingress::Stopped);
    assert!(receiver.backend.steps.is_empty());
    assert_eq!(receiver.backend.active, None);
}

#[test]
fn checked_finish_drains_before_release_and_reports_cleanup_errors() {
    for fails in [false, true] {
        let mut receiver = Receiver::new(Script::new([
            Step::submit(0),
            Step::Cancel(Ok(())),
            Step::completion(0, Status::Cancelled, Some(0), &[]),
            Step::Release(if fails {
                Err("release failed".into())
            } else {
                Ok(())
            }),
        ]));
        assert_eq!(receiver.arm(), Ok(true));
        let result = receiver.finish_checked();
        assert_eq!(
            result,
            if fails {
                Err("release failed".into())
            } else {
                Ok(())
            }
        );
    }
}

#[test]
fn checked_finish_preserves_cancel_and_release_errors() {
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::Cancel(Err("cancel failed".into())),
        Step::completion(0, Status::Cancelled, Some(0), &[]),
        Step::Release(Err("release failed".into())),
    ]));
    assert_eq!(receiver.arm(), Ok(true));
    assert_eq!(
        receiver.finish_checked(),
        Err("cancel failed release failed".into())
    );
}

#[test]
fn split_save_and_running_status_keep_order_across_scheduler_deadlines() {
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::deadline(),
        Step::completion(0, Status::Completed, Some(4), &[0xf2, 0, 1, 12, 0xff]),
        Step::submit(1),
        Step::deadline(),
        Step::deadline(),
        Step::packet(1, &[3, 0x24, 1, 5, 0xf7, 0xc2, 0x10, 0x11]),
        Step::submit(2),
        Step::packet(2, &[]),
        Step::Release(Ok(())),
    ]));
    let mut assembler = Assembler::default();
    let mut events = Vec::new();
    for expected_deadline in [true, false, true, true, false, false] {
        let received = receiver.poll(WAIT);
        assert!(!receiver.has_gap());
        if expected_deadline {
            assert_eq!(received, Ingress::Deadline);
            continue;
        }
        let Ingress::Packet(bytes) = received else {
            panic!("expected a terminal packet");
        };
        events.extend(assembler.feed(&bytes).unwrap());
    }
    let [
        Event::Sysex(save),
        Event::Short(first),
        Event::Short(second),
    ] = events.as_slice()
    else {
        panic!("unexpected stream: {events:?}");
    };
    assert_eq!(save, &NORMALIZED_SAVE);
    assert_eq!(save_notification(save), Location::tone_from_label("2B"));
    assert_eq!(first, &[0xc0, 0x10]);
    assert_eq!(second, &[0xc0, 0x11]);
    finish(receiver, Ok(()));
}

#[test]
fn cancellation_racing_success_retires_one_packet_before_release_and_unlock() {
    let script = Script::new([
        Step::submit(0),
        Step::deadline(),
        // Model NOT_FOUND while successful completion is being published.
        Step::Cancel(Ok(())),
        Step::deadline(),
        Step::packet(0, &SAVE),
        Step::Release(Ok(())),
    ]);
    #[cfg(target_os = "linux")]
    let (dir, lock, script) = {
        use crate::device_lock::DeviceLock;
        let dir = std::env::temp_dir().join(format!(
            "macos-podxt-interrupt-release-{}",
            std::process::id()
        ));
        std::fs::create_dir(&dir).unwrap();
        let lock = dir.join("rig.lock");
        let mut script = script;
        script.rig = Some(DeviceLock::acquire_test_lock(&lock).unwrap());
        (dir, lock, script)
    };
    #[cfg(target_os = "linux")]
    let busy = || {
        use crate::device_lock::{DeviceLock, LockError};
        matches!(DeviceLock::acquire_test_lock(&lock), Err(LockError::Busy))
    };
    let mut receiver = Receiver::new(script);
    assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
    assert!(receiver.finish().unwrap_err().contains("still owned"));
    assert_eq!(receiver.request_stop(), Ok(()));
    assert_eq!(receiver.request_stop(), Ok(()));
    assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
    assert!(receiver.finish().unwrap_err().contains("still owned"));
    #[cfg(target_os = "linux")]
    assert!(busy());
    assert_eq!(
        receiver.poll(WAIT),
        Ingress::Packet(NORMALIZED_SAVE.to_vec())
    );
    assert!(!receiver.has_gap());
    assert_eq!(receiver.finish(), Ok(()));
    #[cfg(target_os = "linux")]
    assert!(busy());
    finish(receiver, Ok(()));
    #[cfg(target_os = "linux")]
    {
        assert!(crate::device_lock::DeviceLock::acquire_test_lock(&lock).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn terminal_timeout_delivers_counted_prefix_then_reports_loss() {
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::packet(0, &SAVE[..4]),
        Step::submit(1),
        Step::deadline(),
        Step::completion(1, Status::TimedOut, Some(5), &[3, 0x24, 1, 5, 0xf7, 0x99]),
        Step::Release(Ok(())),
    ]));
    let mut assembler = Assembler::default();
    let Ingress::Packet(bytes) = receiver.poll(WAIT) else {
        panic!("expected first packet");
    };
    assert!(assembler.feed(&bytes).unwrap().is_empty());
    assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
    assert!(!receiver.has_gap());
    let Ingress::Gap { prefix, reason } = receiver.poll(WAIT) else {
        panic!("expected terminal gap");
    };
    assert_eq!(reason, Gap::Interrupted(Status::TimedOut));
    let events = assembler.feed(&prefix).unwrap();
    assert_eq!(events, [Event::Sysex(NORMALIZED_SAVE.to_vec())]);
    assert!(
        receiver.has_gap(),
        "a valid save cannot repair stream coverage"
    );
    assert_eq!(receiver.poll(WAIT), Ingress::Stopped);
    finish(receiver, Ok(()));
}

#[test]
fn terminal_cancel_timeout_and_detachment_are_gaps_even_with_zero_bytes() {
    for (status, reason) in [
        (Status::Cancelled, Gap::Interrupted(Status::Cancelled)),
        (Status::TimedOut, Gap::Interrupted(Status::TimedOut)),
        (Status::Detached, Gap::Detached),
        (Status::Failed, Gap::Failed),
    ] {
        let mut receiver = Receiver::new(Script::new([
            Step::submit(0),
            Step::deadline(),
            Step::Cancel(Ok(())),
            Step::completion(0, status, Some(0), &SAVE),
            Step::Release(Ok(())),
        ]));
        assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
        assert_eq!(receiver.request_stop(), Ok(()));
        assert_eq!(
            receiver.poll(WAIT),
            Ingress::Gap {
                prefix: vec![],
                reason
            }
        );
        assert!(receiver.has_gap());
        finish(receiver, Ok(()));
    }
}

#[test]
fn missing_or_invalid_counts_and_untrusted_detach_discard_buffer_contents() {
    for (status, actual, buffer, reason) in [
        (Status::Completed, None, SAVE.to_vec(), Gap::InvalidCount),
        (Status::Completed, Some(17), vec![0; 17], Gap::InvalidCount),
        (Status::TimedOut, Some(10), SAVE.to_vec(), Gap::InvalidCount),
        (
            Status::Detached,
            Some(SAVE.len()),
            SAVE.to_vec(),
            Gap::Detached,
        ),
    ] {
        let mut receiver = Receiver::new(Script::new([
            Step::submit(0),
            Step::completion(0, status, actual, &buffer),
            Step::Release(Ok(())),
        ]));
        assert_eq!(
            receiver.poll(WAIT),
            Ingress::Gap {
                prefix: vec![],
                reason
            }
        );
        assert!(receiver.has_gap());
        finish(receiver, Ok(()));
    }
}

#[test]
fn stale_completion_marks_gap_without_replaying_bytes_or_retiring_live_read() {
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::packet(0, &SAVE),
        Step::submit(1),
        Step::packet(0, &SAVE),
        Step::Cancel(Ok(())),
        Step::packet(1, &SAVE),
        Step::Release(Ok(())),
    ]));
    assert_eq!(
        receiver.poll(WAIT),
        Ingress::Packet(NORMALIZED_SAVE.to_vec())
    );
    assert_eq!(
        receiver.poll(WAIT),
        Ingress::Gap {
            prefix: vec![],
            reason: Gap::UnexpectedCompletion,
        }
    );
    assert!(receiver.has_gap());
    assert!(receiver.finish().is_err());
    assert_eq!(receiver.request_stop(), Ok(()));
    assert_eq!(receiver.poll(WAIT), Ingress::Stopped);
    finish(receiver, Ok(()));
}

#[test]
fn event_pump_and_cancel_failures_keep_ownership_until_terminal_completion() {
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::Wait(Err("event pump failed".into())),
        Step::Cancel(Err("abort failed".into())),
        Step::deadline(),
        Step::completion(0, Status::Detached, None, &[]),
        Step::Release(Err("interface release failed".into())),
    ]));
    assert_eq!(
        receiver.poll(WAIT),
        Ingress::Gap {
            prefix: vec![],
            reason: Gap::Wait("event pump failed".into()),
        }
    );
    let expected = Err(Gap::Cancel("abort failed".into()));
    assert_eq!(receiver.request_stop(), expected);
    assert_eq!(receiver.request_stop(), expected);
    assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
    assert!(receiver.finish().is_err());
    assert_eq!(
        receiver.poll(WAIT),
        Ingress::Gap {
            prefix: vec![],
            reason: Gap::Detached,
        }
    );
    finish(receiver, Err("interface release failed".into()));
}

#[test]
fn failed_submit_ends_coverage_without_creating_a_pending_transfer() {
    let mut receiver = Receiver::new(Script::new([
        Step::Submit(0, Err("submission failed".into())),
        Step::Release(Ok(())),
    ]));
    assert_eq!(
        receiver.poll(WAIT),
        Ingress::Gap {
            prefix: vec![],
            reason: Gap::Submit("submission failed".into()),
        }
    );
    assert!(receiver.has_gap());
    assert_eq!(receiver.request_stop(), Ok(()));
    finish(receiver, Ok(()));
}

#[test]
fn a_gap_ends_freshness_and_discards_a_partial_save_before_assembly_resumes() {
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::packet(0, &SAVE[..4]),
        Step::submit(1),
        Step::completion(1, Status::Cancelled, Some(4), &SAVE[4..]),
        Step::Release(Ok(())),
    ]));
    let mut assembler = Assembler::default();
    let Ingress::Packet(bytes) = receiver.poll(WAIT) else {
        panic!("expected initial fragment");
    };
    assert!(assembler.feed(&bytes).unwrap().is_empty());
    let Ingress::Gap { prefix, reason } = receiver.poll(WAIT) else {
        panic!("expected a gap after the counted fragment");
    };
    assert_eq!(reason, Gap::Interrupted(Status::Cancelled));
    assert_eq!(prefix, SAVE[4..8]);
    assert!(assembler.feed(&prefix).unwrap().is_empty());
    assert_eq!(assembler.partial_sysex(), Some(&NORMALIZED_SAVE[..8]));
    assert!(receiver.has_gap());
    // The next receive epoch starts with a fresh assembler. A trailing F7
    // after the gap cannot turn a partly observed save into fresh evidence.
    assembler = Assembler::default();
    assert!(assembler.feed(&SAVE[8..]).unwrap().is_empty());
    finish(receiver, Ok(()));
}

#[test]
fn permanently_failed_pump_quarantines_without_waiting_again_or_releasing() {
    let wait_error = "event pump unavailable".to_string();
    let cancel_error = "native cancellation unavailable".to_string();
    let mut receiver = Receiver::new(Script::new([
        Step::submit(0),
        Step::Wait(Err(wait_error.clone())),
        Step::Cancel(Err(cancel_error.clone())),
        Step::Wait(Err(wait_error.clone())),
        Step::Quarantine,
    ]));
    let gap = Ingress::Gap {
        prefix: vec![],
        reason: Gap::Wait(wait_error),
    };
    assert_eq!(receiver.poll(WAIT), gap);
    assert_eq!(receiver.request_stop(), Err(Gap::Cancel(cancel_error)));
    assert_eq!(receiver.poll(WAIT), gap);
    assert!(receiver.finish().unwrap_err().contains("still owned"));
    assert_eq!(receiver.finish_or_quarantine().unwrap_err(), QUARANTINED);
}

#[test]
fn interrupt_facts_report_rearm_failure_cancel_drain_and_quarantine_without_idle_records() {
    use crate::session::{Observation, with_observer};
    use std::{cell::RefCell, rc::Rc};
    let records = Rc::new(RefCell::new(Vec::<Observation>::new()));
    let sink = Rc::clone(&records);
    with_observer(Rc::new(move |event| sink.borrow_mut().push(event)), || {
        let mut receiver = Receiver::new(Script::new([
            Step::submit(0),
            Step::deadline(),
            Step::packet(0, &[0xc0, 0x42]),
            Step::Submit(1, Err("private submit failure".into())),
            Step::Release(Ok(())),
        ]));
        assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
        assert!(matches!(receiver.poll(WAIT), Ingress::Packet(_)));
        assert!(matches!(receiver.arm(), Err(Gap::Submit(_))));
        finish(receiver, Ok(()));

        let mut receiver = Receiver::new(Script::new([
            Step::submit(0),
            Step::Cancel(Err("private cancellation failure".into())),
            Step::Wait(Err("private wait failure".into())),
            Step::Wait(Err("private repeated wait failure".into())),
            Step::deadline(),
            Step::Quarantine,
        ]));
        assert_eq!(receiver.arm(), Ok(true));
        assert!(receiver.request_stop().is_err());
        for _ in 0..2 {
            assert!(matches!(
                receiver.poll(WAIT),
                Ingress::Gap {
                    reason: Gap::Wait(_),
                    ..
                }
            ));
        }
        assert_eq!(receiver.poll(WAIT), Ingress::Deadline);
        assert_eq!(receiver.finish_or_quarantine().unwrap_err(), QUARANTINED);
    });
    let records = records.borrow();
    assert!(records.iter().all(|event| event.route == ROUTE));
    assert_eq!(
        records
            .iter()
            .map(|event| (event.stage, event.outcome))
            .collect::<Vec<_>>(),
        [
            (
                Stage::Boundary(Boundary::InterruptSubmit),
                Outcome::Succeeded
            ),
            (Stage::Boundary(Boundary::InterruptRearm), Outcome::Failed),
            (Stage::Release, Outcome::Started),
            (Stage::Release, Outcome::Succeeded),
            (
                Stage::Boundary(Boundary::InterruptSubmit),
                Outcome::Succeeded
            ),
            (Stage::Boundary(Boundary::InterruptCancel), Outcome::Started),
            (Stage::Boundary(Boundary::InterruptCancel), Outcome::Failed),
            (Stage::Boundary(Boundary::InterruptDrain), Outcome::Failed),
            (
                Stage::Boundary(Boundary::InterruptQuarantine),
                Outcome::Quarantined
            ),
        ],
    );
}
