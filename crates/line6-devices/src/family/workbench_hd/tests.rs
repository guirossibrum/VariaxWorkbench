use super::*;
use crate::{
    gate::{AllClosed, GatePolicy},
    identity::tests::{PODXT_LIVE, VARIAX_600},
    session::{
        Log, Observation, Outcome, Quiet, RequestKind, RouteClass, Stage,
        testing::{AllowAll, Fake, packets},
    },
};

// Synthetic 2.23-family fixtures from the checked-in firmware and host notes.
const ID_REQUEST: [u8; 6] = [0xf0, 0x7e, 0x7f, 6, 1, 0xf7];
const HD_IDENTITY: [u8; 17] = [
    0xf0, 0x7e, 0x7f, 6, 2, 0, 1, 0x0c, 7, 0, 5, 0, b'0', b'2', b'2', b'3', 0xf7,
];
const SETUP: [u8; 9] = [0xf0, 0, 1, 0x0c, 7, 5, 0x2a, 1, 0xf7];
const MODEL_QUERY: [u8; 10] = [0xf0, 0, 1, 0x0c, 7, 5, 0x18, 0, 0, 0xf7];
const MODEL_REPLY: [u8; 8] = [0xf0, 0, 1, 0x0c, 7, 5, 6, 0xf7];

fn identified_script() -> Vec<(Vec<u8>, Vec<Vec<u8>>)> {
    vec![
        (ID_REQUEST.to_vec(), packets(&HD_IDENTITY)),
        (SETUP.to_vec(), vec![]),
        (MODEL_QUERY.to_vec(), packets(&MODEL_REPLY)),
    ]
}

fn fake(route: RouteClass, script: Vec<(Vec<u8>, Vec<Vec<u8>>)>) -> Fake {
    let mut link = Fake::from_bytes(PATH, script);
    link.route = route;
    link
}

fn synthetic_reply(request: &[u8]) -> Vec<u8> {
    let length = if request[6] == 0x21 { 963 } else { 0x19a1 };
    let mut reply = vec![0; length];
    reply[..request.len() - 1].copy_from_slice(&request[..request.len() - 1]);
    *reply.last_mut().unwrap() = 0xf7;
    reply
}

fn test_guitar<'session, 'policy, L: Link>(
    session: &'session mut Session<'policy, L>,
) -> Guitar<'session, 'policy, L> {
    let caps = session.link.route_caps().workbench_hd.unwrap();
    Guitar {
        session,
        caps,
        identity: Identity::parse(&HD_IDENTITY).unwrap(),
        model_byte: 6,
        selected: None,
        verified: true,
    }
}

#[test]
fn synthetic_reply_requires_exact_slot_range_and_frame_length() {
    for firmware in [0x0200_0069, 0x0200_006a] {
        let request = preset_requests(firmware, PresetSlot::new(1, 2).unwrap()).remove(0);
        let reply = synthetic_reply(&request);
        assert!(synthetic_reply_matches(&reply, &request));
        let mut wrong_slot = reply.clone();
        wrong_slot[7] += 1;
        assert!(!synthetic_reply_matches(&wrong_slot, &request));
        assert!(!synthetic_reply_matches(
            &reply[..reply.len() - 1],
            &request
        ));
        if firmware >= 0x0200_006a {
            let mut wrong_range = reply.clone();
            wrong_range[8] ^= 1;
            assert!(!synthetic_reply_matches(&wrong_range, &request));
        }
    }
}

#[test]
fn edit_buffer_request_plan_matches_original_firmware_boundary() {
    assert_eq!(
        edit_buffer_requests(0x0200_0069),
        [vec![0xf0, 0, 1, 0x0c, 7, 5, 0x44, 0x7f, 0xf7]]
    );
    assert_eq!(
        edit_buffer_requests(0x0200_006a),
        [
            vec![
                0xf0, 0, 1, 0x0c, 7, 5, 0x21, 0x7f, 0, 0, 0, 0, 0, 0, 2, 3, 3, 0, 0, 0, 0xf7
            ],
            vec![
                0xf0, 0, 1, 0x0c, 7, 5, 0x21, 0x7f, 3, 3, 3, 0, 0, 0, 5, 6, 6, 0, 0, 0, 0xf7
            ],
            vec![
                0xf0, 0, 1, 0x0c, 7, 5, 0x21, 0x7f, 6, 6, 6, 0, 0, 0, 8, 9, 9, 0, 0, 0, 0xf7
            ],
            vec![
                0xf0, 0, 1, 0x0c, 7, 5, 0x21, 0x7f, 9, 9, 9, 0, 0, 0, 11, 12, 12, 0, 0, 0, 0xf7
            ],
        ]
    );
}

#[test]
fn addressed_request_plans_cover_all_sixty_slots() {
    for bank in 0..BANKS_PER_BUNDLE {
        for slot in 0..PRESETS_PER_BANK {
            let program = (bank * PRESETS_PER_BANK + slot) as u8;
            let slot = PresetSlot::new(bank, slot).unwrap();
            for firmware in [0x0200_0069, 0x0200_006a] {
                let actual = preset_requests(firmware, slot);
                let mut expected = edit_buffer_requests(firmware);
                for request in &mut expected {
                    request[7] = program;
                }
                assert_eq!(actual, expected);
            }
        }
    }
}

#[test]
fn fake_download_runs_sixty_slots_and_requires_release() {
    let mut script = identified_script();
    script.extend((0..BANKS_PER_BUNDLE).flat_map(|bank| {
        (0..PRESETS_PER_BANK).flat_map(move |slot| {
            preset_requests(0x0200_006a, PresetSlot::new(bank, slot).unwrap())
                .into_iter()
                .map(|request| {
                    let reply = synthetic_reply(&request);
                    (request, packets(&reply))
                })
        })
    }));
    let mut link = fake(RouteClass::PodHdVdi, script);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let mut guitar = Guitar::identify(&mut session).unwrap();
    let cancel = AtomicBool::new(false);
    let mut counts = Vec::new();
    let result = download_all(
        &mut guitar,
        0x0200_006a,
        &cancel,
        |n| counts.push(n),
        |_| Ok(()),
    );
    assert_eq!(result.unwrap().len(), 60);
    assert_eq!(counts, (1..=60).collect::<Vec<_>>());
    link.assert_finished();
}

#[test]
fn fake_download_cancellation_and_release_failure_do_not_publish() {
    let requests = preset_requests(0x0200_006a, PresetSlot::new(0, 0).unwrap());
    let script = requests
        .into_iter()
        .map(|request| {
            let reply = synthetic_reply(&request);
            (request, packets(&reply))
        })
        .collect();
    let mut link = fake(RouteClass::PodHdVdi, script);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let mut guitar = test_guitar(&mut session);
    let cancel = AtomicBool::new(false);
    let result = download_all(
        &mut guitar,
        0x0200_006a,
        &cancel,
        |_| cancel.store(true, Ordering::Relaxed),
        |_| Ok(()),
    );
    assert!(result.unwrap_err().contains("cancelled"));
    assert!(!guitar.is_verified());
    assert!(guitar.select(PresetSlot::new(0, 0).unwrap()).is_err());
    assert_eq!(link.writes.len(), 4);

    let mut link = fake(RouteClass::PodHdVdi, vec![]);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let mut guitar = test_guitar(&mut session);
    let cancel = AtomicBool::new(true);
    let result = download_all(
        &mut guitar,
        0x0200_006a,
        &cancel,
        |_| {},
        |_| Err("release failure".into()),
    );
    assert!(result.unwrap_err().contains("Checked release failed"));
    assert!(link.writes.is_empty());
}

#[test]
fn download_policy_refusal_releases_without_sending() {
    let mut link = fake(RouteClass::PodHdVdi, vec![]);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllClosed, &mut log);
    let mut guitar = test_guitar(&mut session);
    let mut released = false;
    let result = download_all(
        &mut guitar,
        0x0200_006a,
        &AtomicBool::new(false),
        |_| {},
        |_| {
            released = true;
            Ok(())
        },
    );
    assert!(result.is_err());
    assert!(released);
    assert!(link.writes.is_empty());
}

#[test]
fn completed_fake_download_is_discarded_when_release_fails() {
    let script = (0..BANKS_PER_BUNDLE)
        .flat_map(|bank| {
            (0..PRESETS_PER_BANK).flat_map(move |slot| {
                preset_requests(0x0200_0069, PresetSlot::new(bank, slot).unwrap())
                    .into_iter()
                    .map(|request| {
                        let reply = synthetic_reply(&request);
                        (request, packets(&reply))
                    })
            })
        })
        .collect();
    let mut link = fake(RouteClass::LinuxVariaxUsbInterface, script);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let mut guitar = test_guitar(&mut session);
    let result = download_all(
        &mut guitar,
        0x0200_0069,
        &AtomicBool::new(false),
        |_| {},
        |_| Err("release failed".into()),
    );
    assert!(result.unwrap_err().contains("Checked release failed"));
    link.assert_finished();
}

#[test]
fn fake_download_cancelled_during_reply_wait_still_releases() {
    struct CancellingLink<'a> {
        fake: Fake,
        cancel: &'a AtomicBool,
    }
    impl Link for CancellingLink<'_> {
        fn path(&self) -> Path {
            PATH
        }
        fn route_class(&self) -> RouteClass {
            RouteClass::PodHdVdi
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.fake.write(bytes)
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            self.cancel.store(true, Ordering::Relaxed);
            self.fake.read(wait)
        }
        fn elapsed(&self) -> Duration {
            self.fake.elapsed()
        }
        fn pause(&mut self, delay: Duration) {
            self.fake.pause(delay);
        }
    }
    let cancel = AtomicBool::new(false);
    let request = preset_requests(0x0200_006a, PresetSlot::new(0, 0).unwrap()).remove(0);
    let mut link = CancellingLink {
        fake: fake(RouteClass::PodHdVdi, vec![(request, vec![])]),
        cancel: &cancel,
    };
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let mut guitar = test_guitar(&mut session);
    let mut released = false;
    let result = download_all(
        &mut guitar,
        0x0200_006a,
        &cancel,
        |_| {},
        |_| {
            released = true;
            Ok(())
        },
    );
    assert!(result.unwrap_err().contains("cancelled"));
    assert!(released);
    assert_eq!(link.fake.writes.len(), 1);
}

#[test]
fn only_pod_hd_route_adds_the_later_firmware_floor() {
    for route in [RouteClass::LinuxVariaxUsbInterface, RouteClass::HelixVdi] {
        let caps = route.capabilities().workbench_hd.unwrap();
        assert!(!caps.accepts_firmware(0x0199_006f));
        assert!(caps.accepts_firmware(0x0199_0070));
    }
    let pod = RouteClass::PodHdVdi.capabilities().workbench_hd.unwrap();
    assert!(!pod.accepts_firmware(0x0200_0069));
    assert!(pod.accepts_firmware(0x0200_006a));
}

#[test]
fn only_the_exact_line6_hd_product_allows_setup_and_model_query() {
    let mut other_manufacturer = HD_IDENTITY;
    other_manufacturer[7] = 0x0d;
    let mut other_family = HD_IDENTITY;
    other_family[8] = 3;
    for reply in [
        &VARIAX_600[..],
        &PODXT_LIVE,
        &other_manufacturer,
        &other_family,
        &HD_IDENTITY[..16],
        &[],
    ] {
        let mut link = fake(
            RouteClass::LinuxVariaxUsbInterface,
            vec![(ID_REQUEST.to_vec(), packets(reply))],
        );
        let mut log = Quiet;
        let mut session = Session::new(&mut link, &AllowAll, &mut log);
        assert!(Guitar::identify(&mut session).is_err());
        assert_eq!(link.writes, [ID_REQUEST]);
        link.assert_finished();
    }
}

#[test]
fn setup_precedes_model_query_and_the_model_is_the_first_payload_byte() {
    #[derive(Default)]
    struct SentRequests(Vec<RequestKind>);

    impl Log for SentRequests {
        fn line(&mut self, _: String) {}

        fn observing(&self) -> bool {
            true
        }

        fn observe(&mut self, observation: Observation) {
            if observation.stage == Stage::Send && observation.outcome == Outcome::Sent {
                self.0.push(observation.request_kind.unwrap());
            }
        }
    }

    let mut script = identified_script();
    script[0].1.splice(0..0, packets(&VARIAX_600));
    script[2]
        .1
        .splice(0..0, packets(&[0xf0, 0, 1, 0x0c, 7, 4, 1, 0xf7]));
    let mut link = fake(RouteClass::LinuxVariaxUsbInterface, script);
    let mut log = SentRequests::default();
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let guitar = Guitar::identify(&mut session).unwrap();
    assert_eq!(guitar.identity().member, 5);
    assert_eq!(guitar.identity().version, *b"0223");
    assert_eq!(guitar.model_byte(), 6);
    assert_eq!(guitar.selected(), None);
    link.assert_finished();
    assert_eq!(
        log.0,
        [
            RequestKind::Identity,
            RequestKind::WorkbenchHdSessionOn,
            RequestKind::WorkbenchHdModelQuery,
        ]
    );
}

#[test]
fn the_original_ignored_setup_result_does_not_skip_the_model_query() {
    let mut link = fake(RouteClass::MacVariaxUsbInterface, identified_script());
    link.fail_at.push(1);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    assert_eq!(Guitar::identify(&mut session).unwrap().model_byte(), 6);
    link.assert_finished();
}

#[test]
fn a_silent_model_query_waits_five_seconds_without_resending() {
    let mut script = identified_script();
    script[2].1.clear();
    let mut link = fake(RouteClass::MacVariaxUsbInterface, script);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    assert!(Guitar::identify(&mut session).is_err());
    // Two synthetic identity packets at 4 ms each, then the model wait.
    assert_eq!(link.elapsed(), Duration::from_millis(5008));
    link.assert_finished();
}

#[test]
fn selection_sends_one_route_specific_program_change_then_settles() {
    for (route, status) in [
        (RouteClass::LinuxVariaxUsbInterface, 0xc0),
        (RouteClass::MacVariaxUsbInterface, 0xc0),
        (RouteClass::PodHdVdi, 0xc0),
        (RouteClass::HelixVdi, 0xcf),
    ] {
        let mut script = identified_script();
        script.extend([(vec![status, 19], vec![]), (vec![status, 59], vec![])]);
        let mut link = fake(route, script);
        let mut log = Quiet;
        let mut session = Session::new(&mut link, &AllowAll, &mut log);
        let mut guitar = Guitar::identify(&mut session).unwrap();
        let start = guitar.session.link.elapsed();
        let middle = PresetSlot::new(3, 4).unwrap();
        let last = PresetSlot::new(11, 4).unwrap();
        guitar.select(middle).unwrap();
        assert_eq!(guitar.selected(), Some(middle));
        assert_eq!(
            guitar.session.link.elapsed() - start,
            Duration::from_millis(500)
        );
        guitar.select(last).unwrap();
        assert_eq!(guitar.selected(), Some(last));
        assert_eq!(link.elapsed() - start, Duration::from_secs(1));
        link.assert_finished();
    }
}

#[test]
fn a_failed_send_keeps_the_previous_selection_without_settling() {
    let mut script = identified_script();
    script.extend([(vec![0xcf, 0], vec![]), (vec![0xcf, 5], vec![])]);
    let mut link = fake(RouteClass::HelixVdi, script);
    link.fail_at.push(4);
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &AllowAll, &mut log);
    let mut guitar = Guitar::identify(&mut session).unwrap();
    let first = PresetSlot::new(0, 0).unwrap();
    guitar.select(first).unwrap();
    let start = guitar.session.link.elapsed();
    assert!(guitar.select(PresetSlot::new(1, 0).unwrap()).is_err());
    assert_eq!(guitar.selected(), Some(first));
    assert_eq!(link.elapsed(), start);
    link.assert_finished();
}

#[test]
fn bank_and_slot_bounds_do_not_wrap_to_another_program() {
    for (bank, slot) in [(12, 0), (0, 5), (usize::MAX, 0), (0, usize::MAX)] {
        assert!(PresetSlot::new(bank, slot).is_err());
    }
}

#[test]
fn rejected_path_route_and_gate_each_prevent_the_identity_send() {
    let mut legacy_path = Fake::from_bytes(Path::VariaxViaPodxt, vec![]);
    legacy_path.route = RouteClass::MacVariaxUsbInterface;
    let unsupported_route = fake(RouteClass::MacVariaxViaPodxtUsb, vec![]);
    let closed_gate = fake(RouteClass::MacVariaxUsbInterface, vec![]);
    for (mut link, policy) in [
        (legacy_path, &AllowAll as &dyn GatePolicy),
        (unsupported_route, &AllowAll),
        (closed_gate, &AllClosed),
    ] {
        let mut log = Quiet;
        let mut session = Session::new(&mut link, policy, &mut log);
        assert!(Guitar::identify(&mut session).is_err());
        assert!(link.writes.is_empty());
    }
}

#[test]
fn an_identity_only_policy_cannot_send_or_publish_a_program_change() {
    struct IdentityOnly;

    impl GatePolicy for IdentityOnly {
        fn allows(&self, operation: Operation) -> bool {
            operation == Operation::WorkbenchHdIdentity
        }
    }

    let mut link = fake(RouteClass::PodHdVdi, identified_script());
    let mut log = Quiet;
    let mut session = Session::new(&mut link, &IdentityOnly, &mut log);
    let mut guitar = Guitar::identify(&mut session).unwrap();
    assert!(guitar.select(PresetSlot::new(0, 0).unwrap()).is_err());
    assert_eq!(guitar.selected(), None);
    assert_eq!(link.writes.len(), 3);
    link.assert_finished();
}
