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
