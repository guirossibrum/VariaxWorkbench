use super::*;
use crate::gate::AllClosed;
use crate::session::{
    Quiet,
    testing::{AllowAll, Fake, packets},
};

const IDENTITY_REQUEST: &[u8] = &[0xf0, 0x7e, 0x7f, 6, 1, 0xf7];
const CHANNEL_REQUEST: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x57, 17, 0xf7];
const EDITED_REQUEST: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x57, 28, 0xf7];

fn identity() -> Vec<u8> {
    let mut reply = crate::identity::tests::PODXT_LIVE;
    reply[12..16].copy_from_slice(&PODXT_LIVE_VERSION);
    reply.to_vec()
}

fn global(id: u8, value: u8) -> Vec<u8> {
    vec![
        0xf0,
        0,
        1,
        0x0c,
        3,
        0x56,
        id,
        0,
        0,
        value >> 4,
        value & 15,
        0xf7,
    ]
}

fn run(script: Vec<(Vec<u8>, Vec<Vec<u8>>)>) -> (Fake, Vec<Evidence>, Result<(), String>) {
    let mut quiet = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, script),
        &AllowAll,
        &mut quiet,
    );
    let mut evidence = Vec::new();
    let result = observe(&mut session, |item| evidence.push(item));
    session.link.assert_finished();
    (session.link, evidence, result)
}

fn outcomes(evidence: &[Evidence]) -> Vec<(Window, Outcome)> {
    evidence
        .iter()
        .filter_map(|item| match item {
            Evidence::End {
                window, outcome, ..
            } => Some((*window, *outcome)),
            _ => None,
        })
        .collect()
}

#[test]
fn exact_order_and_full_clocked_windows_with_split_replies() {
    let (link, evidence, result) = run(vec![
        (IDENTITY_REQUEST.to_vec(), packets(&identity())),
        (CHANNEL_REQUEST.to_vec(), vec![global(17, 4)]),
        (EDITED_REQUEST.to_vec(), vec![global(28, 0)]),
        (
            CHANNEL_REQUEST.to_vec(),
            packets(&[&[0xc0, 5][..], &global(17, 5)].concat()),
        ),
        (EDITED_REQUEST.to_vec(), vec![global(28, 1)]),
    ]);
    assert!(result.is_ok());
    assert_eq!(
        link.writes,
        [
            IDENTITY_REQUEST,
            CHANNEL_REQUEST,
            EDITED_REQUEST,
            CHANNEL_REQUEST,
            EDITED_REQUEST
        ]
    );
    assert_eq!(
        outcomes(&evidence),
        [
            (Window::Baseline, Outcome::ObservationComplete),
            (Window::Identity, Outcome::Identity301),
            (
                Window::Before(Global::CurrentChannel),
                Outcome::GlobalValue(4)
            ),
            (Window::Before(Global::Edited), Outcome::GlobalValue(0)),
            (Window::OwnerObservation, Outcome::ObservationComplete),
            (
                Window::After(Global::CurrentChannel),
                Outcome::GlobalValue(5)
            ),
            (Window::After(Global::Edited), Outcome::GlobalValue(1)),
        ]
    );
    assert_eq!(
        link.elapsed(),
        BASELINE + WINDOW + ACTION_WINDOW + GLOBAL_WINDOW * 4
    );
    assert!(evidence.contains(&Evidence::Received {
        window: Window::After(Global::CurrentChannel),
        at: BASELINE + WINDOW + ACTION_WINDOW + GLOBAL_WINDOW * 2 + Duration::from_millis(4),
        frame: Frame::Program {
            status: 0xc0,
            program: 5
        },
    }));
}

#[test]
fn does_not_query_globals_after_wrong_firmware_or_ambiguous_identity() {
    for (replies, expected) in [
        (
            vec![crate::identity::tests::PODXT_LIVE.to_vec()],
            Outcome::WrongIdentity,
        ),
        (vec![identity(), identity()], Outcome::AmbiguousReply),
        (vec![], Outcome::MissingReply),
    ] {
        let (link, evidence, result) = run(vec![(IDENTITY_REQUEST.to_vec(), replies)]);
        assert!(result.is_err());
        assert_eq!(link.writes, [IDENTITY_REQUEST]);
        assert_eq!(
            outcomes(&evidence).last(),
            Some(&(Window::Identity, expected))
        );
    }
}

#[test]
fn missing_wrong_id_echo_malformed_and_duplicate_globals_stop_before_next_request() {
    let mut bad_digit = global(17, 0);
    bad_digit[7] = 16;
    let mut partial = global(17, 0);
    partial.pop();
    for (replies, expected) in [
        (vec![], Outcome::MissingReply),
        (vec![global(28, 0), global(17, 4)], Outcome::UnexpectedReply),
        (vec![CHANNEL_REQUEST.to_vec()], Outcome::UnexpectedReply),
        (vec![bad_digit], Outcome::UnexpectedReply),
        (vec![partial], Outcome::IncompleteFraming),
        (vec![global(17, 4), global(17, 4)], Outcome::AmbiguousReply),
    ] {
        let (link, evidence, result) = run(vec![
            (IDENTITY_REQUEST.to_vec(), vec![identity()]),
            (CHANNEL_REQUEST.to_vec(), replies),
        ]);
        assert!(result.is_err());
        assert_eq!(link.writes, [IDENTITY_REQUEST, CHANNEL_REQUEST]);
        assert_eq!(
            outcomes(&evidence).last(),
            Some(&(Window::Before(Global::CurrentChannel), expected))
        );
    }
}

#[test]
fn reply_after_deadline_cannot_finish_the_sample() {
    struct DelayedReply(Fake);
    impl Link for DelayedReply {
        fn path(&self) -> Path {
            self.0.path()
        }
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.0.write(bytes)
        }
        fn read(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
            let packet = self.0.read(wait)?;
            if self.0.writes.len() == 2 && packet.is_some() {
                self.0.pause(GLOBAL_WINDOW);
            }
            Ok(packet)
        }
        fn elapsed(&self) -> Duration {
            self.0.elapsed()
        }
        fn pause(&mut self, duration: Duration) {
            self.0.pause(duration);
        }
    }

    let fake = Fake::from_bytes(
        Path::PodxtMidi,
        vec![
            (IDENTITY_REQUEST.to_vec(), vec![identity()]),
            (CHANNEL_REQUEST.to_vec(), vec![global(17, 4)]),
        ],
    );
    let mut quiet = Quiet;
    let mut session = Session::new(DelayedReply(fake), &AllowAll, &mut quiet);
    let mut evidence = Vec::new();
    assert!(observe(&mut session, |item| evidence.push(item)).is_err());
    assert_eq!(session.sent, [IDENTITY_REQUEST, CHANNEL_REQUEST]);
    assert_eq!(
        outcomes(&evidence).last(),
        Some(&(Window::Before(Global::CurrentChannel), Outcome::LateReply))
    );
}

#[test]
fn same_packet_notices_keep_wire_order_with_reply() {
    let addressed_save = [0xf0, 0, 1, 0x0c, 3, 0x24, 1, 4, 0xf7];
    let (_, evidence, result) = run(vec![
        (IDENTITY_REQUEST.to_vec(), vec![identity()]),
        (
            CHANNEL_REQUEST.to_vec(),
            vec![[&addressed_save[..], &global(17, 4), &[0xb0, 13, 42]].concat()],
        ),
        (EDITED_REQUEST.to_vec(), vec![]),
    ]);
    assert!(result.is_err());
    let frames: Vec<_> = evidence
        .into_iter()
        .filter_map(|item| match item {
            Evidence::Received {
                window: Window::Before(Global::CurrentChannel),
                frame,
                ..
            } => Some(frame),
            _ => None,
        })
        .collect();
    assert_eq!(
        frames,
        [
            Frame::Save {
                bytes: addressed_save.to_vec(),
                location: Location::tone_from_label("2A")
            },
            Frame::Global {
                bytes: global(17, 4),
                value_for_query: Some(4)
            },
            Frame::Controller {
                number: 13,
                value: 42
            },
        ]
    );
}

#[test]
fn a_queued_global_before_any_query_is_never_used_as_a_reply() {
    let mut link = Fake::from_bytes(Path::PodxtMidi, vec![(vec![1], vec![global(17, 4)])]);
    link.write(&[1]).unwrap(); // prime the fake inbox, before opening the diagnostic session
    let mut quiet = Quiet;
    let mut session = Session::new(link, &AllowAll, &mut quiet);
    let mut evidence = Vec::new();
    assert!(observe(&mut session, |item| evidence.push(item)).is_err());
    assert!(session.sent.is_empty());
    assert_eq!(
        outcomes(&evidence),
        [(Window::Baseline, Outcome::UnexpectedReply)]
    );
}

#[test]
fn wrong_route_or_closed_gate_stops_before_any_poll_or_send() {
    let mut quiet = Quiet;
    let mut wrong_route = Session::new(
        Fake::from_bytes(Path::VariaxViaPodxt, vec![]),
        &AllowAll,
        &mut quiet,
    );
    assert!(observe(&mut wrong_route, |_| panic!("recorded before preflight")).is_err());
    assert_eq!(wrong_route.link.elapsed(), Duration::ZERO);
    let mut locked = Session::new(
        Fake::from_bytes(Path::PodxtMidi, vec![]),
        &AllClosed,
        &mut quiet,
    );
    assert!(observe(&mut locked, |_| panic!("recorded before preflight")).is_err());
    assert_eq!(locked.link.elapsed(), Duration::ZERO);
}
