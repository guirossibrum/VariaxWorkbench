use super::*;
use line6_devices::{
    identity::REQUEST,
    session::{Path, RouteClass},
};
use std::{cell::RefCell, collections::VecDeque};
use variax_workbench::identity_stage::{
    bridge_reply, guitar_reply,
    podxt::{IdentityRead, identify_on_route},
};

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Open(Interface),
    Identity(Interface, Duration),
    Finish(Interface),
    Drop(Interface),
}

#[derive(Default)]
struct Rig {
    pod_route: Option<RouteClass>,
    guitar_route: Option<RouteClass>,
    pod_pre_drain: Vec<Vec<u8>>,
    pod_replies: Option<Vec<Vec<Vec<u8>>>>,
    guitar_replies: Vec<Vec<Vec<u8>>>,
    open_failure: Option<(Interface, &'static str)>,
    fail_finish: Option<Interface>,
    fail_read_as_cancelled: Option<Interface>,
    cancel_pod_at: Option<Duration>,
    cancel_guitar_at: Option<Duration>,
    cancel: AtomicBool,
    events: RefCell<Vec<Event>>,
}

struct FakeLink<'a> {
    rig: &'a Rig,
    side: Interface,
    now: Duration,
    script: VecDeque<Vec<Vec<u8>>>,
    inbox: VecDeque<Vec<u8>>,
}

impl Rig {
    fn run(&self, kind: JobKind) -> Outcome {
        self.run_traced(kind, None)
    }

    fn run_traced(&self, kind: JobKind, guitar: Option<&TraceOperation>) -> Outcome {
        identify_on(
            kind,
            &self.cancel,
            guitar,
            |_| {},
            |side| self.open(side),
            |link| self.finish(link),
        )
    }

    fn open(&self, side: Interface) -> Result<FakeLink<'_>, String> {
        self.events.borrow_mut().push(Event::Open(side));
        if let Some((expected, error)) = self.open_failure
            && side == expected
        {
            return Err(error.into());
        }
        let script = match side {
            Interface::Podxt => self
                .pod_replies
                .clone()
                .unwrap_or_else(|| vec![split_reply(bridge_reply())]),
            Interface::Variax => self.guitar_replies.clone(),
        };
        let inbox = match side {
            Interface::Podxt => self.pod_pre_drain.clone().into(),
            Interface::Variax => VecDeque::new(),
        };
        Ok(FakeLink {
            rig: self,
            side,
            now: Duration::ZERO,
            script: script.into(),
            inbox,
        })
    }

    fn finish(&self, link: &FakeLink<'_>) -> Result<(), String> {
        self.events.borrow_mut().push(Event::Finish(link.side));
        if self.fail_finish == Some(link.side) {
            return Err("release failed".into());
        }
        Ok(())
    }

    fn assert_pod_only(&self, requests_ms: &[u64]) {
        let mut expected = vec![Event::Open(Interface::Podxt)];
        expected.extend(
            requests_ms
                .iter()
                .map(|&ms| Event::Identity(Interface::Podxt, Duration::from_millis(ms))),
        );
        expected.extend([
            Event::Finish(Interface::Podxt),
            Event::Drop(Interface::Podxt),
        ]);
        assert_eq!(*self.events.borrow(), expected);
    }

    fn guitar_requests(&self) -> Vec<Duration> {
        self.events
            .borrow()
            .iter()
            .filter_map(|event| match event {
                Event::Identity(Interface::Variax, time) => Some(*time),
                _ => None,
            })
            .collect()
    }
}

impl Link for FakeLink<'_> {
    fn route_class(&self) -> RouteClass {
        match self.side {
            Interface::Podxt => self.rig.pod_route.unwrap_or(RouteClass::MacUsbInterrupt),
            Interface::Variax => self
                .rig
                .guitar_route
                .unwrap_or(RouteClass::MacVariaxViaPodxtUsb),
        }
    }

    fn path(&self) -> Path {
        match self.side {
            Interface::Podxt => Path::PodxtMidi,
            Interface::Variax => Path::VariaxViaPodxt,
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        assert_eq!(bytes, REQUEST);
        self.rig
            .events
            .borrow_mut()
            .push(Event::Identity(self.side, self.now));
        self.inbox
            .extend(self.script.pop_front().unwrap_or_default());
        Ok(())
    }

    fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        if self.rig.fail_read_as_cancelled == Some(self.side) {
            self.rig.cancel.store(true, Ordering::Relaxed);
            return Err("USB transfer failed.".into());
        }
        let packet = self.inbox.pop_front();
        if packet.is_none() {
            self.pause(wait);
        }
        Ok(packet)
    }

    fn elapsed(&self) -> Duration {
        self.now
    }

    fn pause(&mut self, duration: Duration) {
        self.now += duration;
        let cancel_at = match self.side {
            Interface::Podxt => self.rig.cancel_pod_at,
            Interface::Variax => self.rig.cancel_guitar_at,
        };
        if cancel_at.is_some_and(|limit| self.now >= limit) {
            self.rig.cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for FakeLink<'_> {
    fn drop(&mut self) {
        self.rig.events.borrow_mut().push(Event::Drop(self.side));
    }
}

fn split_reply(reply: Vec<u8>) -> Vec<Vec<u8>> {
    reply.chunks(16).map(<[u8]>::to_vec).collect()
}

#[test]
fn checked_pod_readiness_is_published_before_optional_guitar_open() {
    for fail in [false, true] {
        let rig = Rig {
            fail_finish: fail.then_some(Interface::Podxt),
            ..Default::default()
        };
        let published = RefCell::new(Vec::new());
        let result = identify_on(
            JobKind::Initial,
            &rig.cancel,
            None,
            |firmware| {
                assert_eq!(
                    rig.events.borrow().last(),
                    Some(&Event::Drop(Interface::Podxt))
                );
                published.borrow_mut().push(firmware);
            },
            |side| rig.open(side),
            |link| rig.finish(link),
        );
        if fail {
            assert!(published.borrow().is_empty());
            assert!(matches!(result, Outcome::PodIdentityReleaseFailed));
        } else {
            assert_eq!(*published.borrow(), ["3.01"]);
            assert!(matches!(
                result,
                Outcome::Finished {
                    pod_firmware: Some("3.01"),
                    guitar: Guitar::Silent
                }
            ));
        }
    }
}

#[test]
fn startup_matches_the_successful_rig_check_request_sequence() {
    let rig = Rig {
        guitar_replies: vec![vec![], split_reply(guitar_reply())],
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::Finished {
            pod_firmware: Some("3.01"),
            guitar: Guitar::Verified("3.10"),
        }
    ));
    assert_eq!(
        *rig.events.borrow(),
        [
            Event::Open(Interface::Podxt),
            Event::Identity(Interface::Podxt, Duration::from_millis(200)),
            Event::Finish(Interface::Podxt),
            Event::Drop(Interface::Podxt),
            Event::Open(Interface::Variax),
            Event::Identity(Interface::Variax, Duration::ZERO),
            Event::Identity(Interface::Variax, Duration::from_secs(5)),
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax),
        ]
    );
}

#[test]
fn windows_podxt_startup_verifies_identity_and_requires_checked_release() {
    let rig = Rig {
        pod_route: Some(RouteClass::WindowsPodxtUsb),
        fail_finish: Some(Interface::Podxt),
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::PodIdentityReleaseFailed
    ));
    assert!(
        rig.events
            .borrow()
            .iter()
            .any(|event| matches!(event, Event::Identity(Interface::Podxt, _)))
    );
    assert!(
        !rig.events
            .borrow()
            .contains(&Event::Open(Interface::Variax))
    );
}

#[test]
fn pod_startup_classifies_only_empty_receive_as_silence_after_release() {
    for fail_finish in [None, Some(Interface::Podxt)] {
        let rig = Rig {
            pod_replies: Some(vec![vec![]]),
            fail_finish,
            ..Default::default()
        };
        let outcome = rig.run(JobKind::Initial);
        match fail_finish {
            None => assert!(matches!(outcome, Outcome::MacPodSilent)),
            Some(_) => assert!(matches!(outcome, Outcome::PodIdentityReleaseFailed)),
        }
        rig.assert_pod_only(&[200]);
    }
}

#[test]
fn pod_startup_reports_unaccepted_receive_data() {
    let valid = bridge_reply();
    let truncated = valid[..16].to_vec();
    let mut short_identity = valid[..15].to_vec();
    short_identity.push(0xf7);
    for (packets, expected_detail) in [
        (
            vec![truncated],
            "Receive chunks: 1, orphan bytes: 0, malformed identity frames: 0, other messages: 0.",
        ),
        (
            vec![short_identity],
            "Receive chunks: 1, orphan bytes: 0, malformed identity frames: 1, other messages: 0.",
        ),
        (
            vec![vec![0xf0, 0, 1, 0x0c, 3, 0x11, 0xf7], vec![0xb0, 7, 10]],
            "Receive chunks: 2, orphan bytes: 0, malformed identity frames: 0, other messages: 2.",
        ),
    ] {
        let rig = Rig {
            pod_replies: Some(vec![packets]),
            ..Default::default()
        };
        assert!(matches!(
            rig.run(JobKind::Initial),
            Outcome::Finished { pod_firmware: None, guitar: Guitar::Unavailable(reason) }
                if reason.strip_prefix("No PODxt identity answered. ") == Some(expected_detail)
        ));
        rig.assert_pod_only(&[200]);
    }
}

struct PodIdentityOnly;
impl GatePolicy for PodIdentityOnly {
    fn allows(&self, operation: Operation) -> bool {
        operation == Operation::PodxtIdentity
    }
}

#[test]
fn pod_startup_retries_orphan_tail_on_the_open_link_then_verifies_split_reply() {
    let pod_replies = vec![vec![vec![0xf7]], split_reply(bridge_reply())];
    let rig = Rig {
        pod_replies: Some(pod_replies.clone()),
        guitar_replies: vec![split_reply(guitar_reply())],
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::Finished {
            pod_firmware: Some("3.01"),
            guitar: Guitar::Verified("3.10")
        }
    ));
    assert_eq!(
        *rig.events.borrow(),
        [
            Event::Open(Interface::Podxt),
            Event::Identity(Interface::Podxt, Duration::from_millis(200)),
            Event::Identity(Interface::Podxt, Duration::from_millis(500)),
            Event::Finish(Interface::Podxt),
            Event::Drop(Interface::Podxt),
            Event::Open(Interface::Variax),
            Event::Identity(Interface::Variax, Duration::ZERO),
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax),
        ],
    );

    let linux = Rig {
        pod_route: Some(RouteClass::LinuxPodxtRawMidi),
        pod_replies: Some(pod_replies),
        ..Default::default()
    };
    let mut link = linux.open(Interface::Podxt).unwrap();
    let mut quiet = Quiet;
    let mut session = Session::new(&mut link, &PodIdentityOnly, &mut quiet);
    let result = identify_on_route(&mut session, IdentityRead::Startup, || Ok(()));
    assert_eq!(result.unwrap_err(), "No PODxt identity answered.");
    assert_eq!(link.elapsed(), Duration::from_millis(3200));
    linux.finish(&link).unwrap();
    drop(link);
    linux.assert_pod_only(&[200]);
}

#[test]
fn windows_vdi_startup_releases_each_interface_and_retries_the_guitar_identity_once() {
    let rig = Rig {
        pod_route: Some(RouteClass::WindowsPodxtUsb),
        guitar_route: Some(RouteClass::WindowsVariaxViaPodxtUsb),
        guitar_replies: vec![vec![vec![0xf7]], split_reply(guitar_reply())],
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::Finished {
            pod_firmware: Some("3.01"),
            guitar: Guitar::Verified("3.10")
        }
    ));
    let events = rig.events.borrow();
    assert!(matches!(
        events.as_slice(),
        [
            Event::Open(Interface::Podxt),
            Event::Identity(Interface::Podxt, _),
            Event::Finish(Interface::Podxt),
            Event::Drop(Interface::Podxt),
            Event::Open(Interface::Variax),
            Event::Identity(Interface::Variax, _),
            Event::Identity(Interface::Variax, _),
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax),
        ]
    ));
}

#[test]
fn checked_cli_identity_pins_the_same_orphan_tail_on_both_routes() {
    let replies = vec![vec![vec![0xf7]], split_reply(bridge_reply())];
    for (route, requests, elapsed) in [
        (RouteClass::LinuxPodxtRawMidi, &[200][..], 3200),
        (RouteClass::MacUsbInterrupt, &[200, 500][..], 3500),
    ] {
        let rig = Rig {
            pod_route: Some(route),
            pod_replies: Some(replies.clone()),
            ..Default::default()
        };
        let mut link = rig.open(Interface::Podxt).unwrap();
        let mut quiet = Quiet;
        let mut session = Session::new(&mut link, &PodIdentityOnly, &mut quiet);
        let result = identify_on_route(&mut session, IdentityRead::Survey, || Ok(()));
        if route == RouteClass::LinuxPodxtRawMidi {
            assert_eq!(result.unwrap_err(), "No PODxt identity answered.");
        } else {
            assert!(result.unwrap().is_some());
        }
        assert_eq!(link.elapsed(), Duration::from_millis(elapsed));
        rig.finish(&link).unwrap();
        drop(link);
        rig.assert_pod_only(requests);
    }
}

#[test]
fn pod_startup_stops_after_one_retry() {
    let rig = Rig {
        pod_replies: Some(vec![
            vec![vec![0xf7]],
            vec![vec![0xf7]],
            split_reply(bridge_reply()),
        ]),
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::Finished { pod_firmware: None, guitar: Guitar::Unavailable(reason) }
            if reason == "No PODxt identity answered. Receive chunks: 2, orphan bytes: 2, malformed identity frames: 0, other messages: 0."
    ));
    rig.assert_pod_only(&[200, 500]);
}

#[test]
fn pod_startup_cancellation_at_retry_boundary_or_during_retry_releases_link() {
    for (cancel_ms, requests) in [(500, &[200][..]), (600, &[200, 500][..])] {
        let rig = Rig {
            pod_replies: Some(vec![vec![vec![0xf7]], split_reply(bridge_reply())]),
            cancel_pod_at: Some(Duration::from_millis(cancel_ms)),
            ..Default::default()
        };
        assert!(matches!(
            rig.run(JobKind::Initial),
            Outcome::MacCancelled { pod_firmware: None }
        ));
        rig.assert_pod_only(requests);
    }
}

#[test]
fn pod_startup_does_not_retry_a_pre_drain_orphan() {
    let rig = Rig {
        pod_pre_drain: vec![vec![0xf7]],
        pod_replies: Some(vec![vec![], split_reply(bridge_reply())]),
        ..Default::default()
    };
    assert!(matches!(rig.run(JobKind::Initial), Outcome::MacPodSilent));
    rig.assert_pod_only(&[200]);
}

#[test]
fn pod_startup_cancellation_during_passive_drain_sends_nothing() {
    let rig = Rig {
        cancel_pod_at: Some(Duration::from_millis(100)),
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::MacCancelled { pod_firmware: None }
    ));
    rig.assert_pod_only(&[]);
}

#[test]
fn pod_startup_rejects_duplicate_replies_after_retry() {
    let mut duplicates = split_reply(bridge_reply());
    duplicates.extend(split_reply(bridge_reply()));
    let rig = Rig {
        pod_replies: Some(vec![vec![vec![0xf7]], duplicates]),
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::Finished { pod_firmware: None, guitar: Guitar::Unavailable(reason) }
            if reason == "More than one PODxt identity answered."
    ));
    rig.assert_pod_only(&[200, 500]);
}

#[test]
fn no_answer_is_bounded_by_the_selected_silence_policy() {
    for (kind, expected) in [
        (
            JobKind::Initial,
            vec![Duration::ZERO, Duration::from_secs(5)],
        ),
        (JobKind::RefreshGuitar, vec![Duration::ZERO]),
        (
            JobKind::PollLinuxGuitar,
            vec![Duration::ZERO, Duration::from_secs(3)],
        ),
    ] {
        let rig = Rig {
            guitar_replies: vec![vec![], vec![], split_reply(guitar_reply())],
            ..Default::default()
        };
        assert!(matches!(
            rig.run(kind),
            Outcome::Finished {
                guitar: Guitar::Silent,
                ..
            }
        ));
        assert_eq!(rig.guitar_requests(), expected);
        assert!(rig.events.borrow().ends_with(&[
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax),
        ]));
    }
}

#[test]
fn timed_check_after_sweep_release_retries_once_on_same_open() {
    let rig = Rig {
        guitar_replies: vec![vec![], split_reply(guitar_reply())],
        ..Default::default()
    };
    assert!(matches!(
        rig.run(JobKind::PollLinuxGuitar),
        Outcome::Finished {
            guitar: Guitar::Verified("3.10"),
            ..
        }
    ));
    assert_eq!(
        *rig.events.borrow(),
        [
            Event::Open(Interface::Variax),
            Event::Identity(Interface::Variax, Duration::ZERO),
            Event::Identity(Interface::Variax, Duration::from_secs(3)),
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax)
        ]
    );
}

#[test]
fn existing_orphan_tail_resend_is_still_available() {
    for kind in [JobKind::RefreshGuitar, JobKind::PollLinuxGuitar] {
        let rig = Rig {
            guitar_replies: vec![vec![vec![0xf7]], split_reply(guitar_reply())],
            ..Default::default()
        };
        assert!(matches!(
            rig.run(kind),
            Outcome::Finished {
                guitar: Guitar::Verified("3.10"),
                ..
            }
        ));
        assert_eq!(
            rig.guitar_requests(),
            [Duration::ZERO, Duration::from_millis(300)]
        );
    }
}

#[test]
fn malformed_or_incomplete_reply_does_not_trigger_a_silence_resend() {
    for (reply, incomplete) in [
        (vec![0xf0, 0x7e, 0xf7], false),
        (guitar_reply()[..16].to_vec(), true),
    ] {
        let rig = Rig {
            guitar_replies: vec![vec![reply], split_reply(guitar_reply())],
            ..Default::default()
        };
        let Outcome::Finished { guitar, .. } = rig.run(JobKind::Initial) else {
            panic!("expected checked identification result");
        };
        let _ = incomplete;
        assert!(matches!(guitar, Guitar::Incomplete));
        assert_eq!(rig.guitar_requests(), [Duration::ZERO]);
        assert!(rig.events.borrow().ends_with(&[
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax)
        ]));
    }
}

#[test]
fn unverified_identity_is_reported_without_a_resend() {
    let mut old_guitar = guitar_reply();
    old_guitar[14..16].copy_from_slice(b"06");
    for (reply, is_variax) in [(old_guitar, true), (bridge_reply(), false)] {
        let rig = Rig {
            guitar_replies: vec![split_reply(reply)],
            ..Default::default()
        };
        assert!(matches!(
            rig.run(JobKind::RefreshGuitar),
            Outcome::Finished { guitar: Guitar::Unverified(reply), .. } if reply.is_variax == is_variax
        ));
        assert_eq!(rig.guitar_requests(), [Duration::ZERO]);
    }
}

#[test]
fn cancellation_before_open_reads_nothing() {
    let rig = Rig::default();
    rig.cancel.store(true, Ordering::Relaxed);
    assert!(matches!(
        rig.run(JobKind::Initial),
        Outcome::MacCancelled { pod_firmware: None }
    ));
    assert!(rig.events.borrow().is_empty());
}

#[test]
fn cancellation_during_wait_or_backoff_releases_without_resending() {
    for time in [100, 3100, 5000] {
        let rig = Rig {
            cancel_guitar_at: Some(Duration::from_millis(time)),
            ..Default::default()
        };
        assert!(matches!(
            rig.run(JobKind::Initial),
            Outcome::MacCancelled {
                pod_firmware: Some("3.01")
            }
        ));
        assert_eq!(rig.guitar_requests(), [Duration::ZERO]);
        assert!(rig.events.borrow().ends_with(&[
            Event::Finish(Interface::Variax),
            Event::Drop(Interface::Variax),
        ]));
    }
}

#[test]
fn stale_attachment_is_rejected_before_sending_on_interface_one() {
    for kind in [JobKind::Initial, JobKind::RefreshGuitar] {
        let rig = Rig {
            open_failure: Some((Interface::Variax, "The PODxt Live USB attachment changed.")),
            ..Default::default()
        };
        assert!(matches!(
            rig.run(kind),
            Outcome::Finished { guitar: Guitar::Unavailable(reason), .. }
                if reason.contains("attachment changed")
        ));
        assert!(rig.guitar_requests().is_empty());
    }
}

#[test]
fn guitar_open_refusals_name_the_stage_without_sending_identity() {
    for (kind, pod_firmware) in [
        (JobKind::Initial, Some("3.01")),
        (JobKind::RefreshGuitar, None),
    ] {
        for error in [
            "PODxt Live USB configuration descriptor: Entity not found",
            "Claim interface 1: Access denied (insufficient permissions)",
        ] {
            let rig = Rig {
                open_failure: Some((Interface::Variax, error)),
                ..Default::default()
            };
            let outcome = rig.run(kind);
            assert!(matches!(
                outcome,
                Outcome::Finished { pod_firmware: actual, guitar: Guitar::Unavailable(reason) }
                    if actual == pod_firmware
                        && reason.strip_prefix("Variax via PODxt Live interface 1 preparation failed: ") == Some(error)
            ));
            assert!(rig.guitar_requests().is_empty());
            assert_eq!(
                rig.events.borrow().last(),
                Some(&Event::Open(Interface::Variax))
            );
        }
    }
}

#[test]
fn failed_release_prevents_the_next_open_or_a_verified_result() {
    for side in [Interface::Podxt, Interface::Variax] {
        let rig = Rig {
            pod_replies: Some(vec![vec![vec![0xf7]], split_reply(bridge_reply())]),
            guitar_replies: vec![split_reply(guitar_reply())],
            fail_finish: Some(side),
            ..Default::default()
        };
        let outcome = rig.run(JobKind::Initial);
        match side {
            Interface::Podxt => assert!(matches!(outcome, Outcome::PodIdentityReleaseFailed)),
            Interface::Variax => assert!(matches!(
                outcome,
                Outcome::Finished {
                    guitar: Guitar::CleanupFailed,
                    ..
                }
            )),
        }
        assert_eq!(
            rig.events
                .borrow()
                .contains(&Event::Open(Interface::Variax)),
            side == Interface::Variax
        );
        assert!(
            rig.events
                .borrow()
                .ends_with(&[Event::Finish(side), Event::Drop(side)])
        );
    }
}

#[test]
fn a_hard_read_failure_is_preserved_if_cancellation_arrives_during_the_read() {
    for side in [Interface::Podxt, Interface::Variax] {
        let rig = Rig {
            fail_read_as_cancelled: Some(side),
            ..Default::default()
        };
        assert!(matches!(
            rig.run(JobKind::Initial),
            Outcome::Finished { guitar: Guitar::Unavailable(reason), .. }
                if reason.ends_with("USB transfer failed.")
        ));
        assert!(
            rig.events
                .borrow()
                .ends_with(&[Event::Finish(side), Event::Drop(side)])
        );
    }
}

#[test]
fn initial_variax_wire_and_publication_share_one_child_without_changing_traffic() {
    use variax_workbench::session_log::{Endpoint, SessionLog, Severity};
    let make_rig = || Rig {
        guitar_replies: vec![split_reply(guitar_reply())],
        ..Default::default()
    };
    let baseline = make_rig();
    baseline.run(JobKind::Initial);
    let rig = make_rig();
    let folder = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
    let pod = TraceOperation::with_log(&log, Endpoint::Podxt);
    let guitar = pod.child(Endpoint::Variax);
    let outcome = pod.observe_device(|| rig.run_traced(JobKind::Initial, Some(&guitar)));
    let job = Job {
        kind: JobKind::Initial,
        attachment: AttachmentKey {
            path: "private-location".into(),
            address: Some(7),
            generation: 1,
            standalone_variax: false,
            routes: line6_devices::attachment_key::AttachmentRoutes::MAC_PODXT,
            registry_id: Some(42),
        },
    };
    diagnostics::result(&pod, &job, &outcome, Some(&guitar));
    assert_eq!(*baseline.events.borrow(), *rig.events.borrow());
    drop(guard);

    let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    let rows: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for (endpoint, request) in [("variax", "VariaxIdentity"), ("podxt", "PodxtIdentity")] {
        let verification = rows
            .iter()
            .find(|row| row["endpoint"] == endpoint && row["outcome"] == "verified")
            .unwrap();
        assert!(
            rows.iter().any(|row| {
                row["category"] == "transport"
                    && row["observation"]["request"] == request
                    && row["observation"]["outcome"] == "Sent"
                    && row["operation"] == verification["operation"]
                    && row["endpoint"] == endpoint
            }),
            "{text}"
        );
    }
    assert!(!text.contains("private-location"));
}
