use super::*;
use std::collections::VecDeque;

const REPLY: [u8; 27] = [
    0xf0, 0x00, 0x01, 0x0c, 0x03, 0x0d, 2, 3, 0, 48, 4, 5, 0, 6, 7, 8, 2, 9, 4, 10, 0, 3, 0, 5, 0,
    11, 0xf7,
];

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Send(Vec<u8>),
    Receive(Duration),
    Release,
}

#[derive(Default)]
struct Fake {
    actions: Vec<Action>,
    replies: VecDeque<Result<Option<Vec<u8>>, String>>,
    send_error: Option<&'static str>,
    release_error: Option<&'static str>,
}

impl OfflineTransport for &mut Fake {
    fn send(&mut self, request: &[u8]) -> Result<(), String> {
        self.actions.push(Action::Send(request.to_vec()));
        self.send_error
            .map_or(Ok(()), |message| Err(message.into()))
    }

    fn receive_sysex(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String> {
        self.actions.push(Action::Receive(wait));
        self.replies.pop_front().expect("unexpected wait")
    }

    fn release(self) -> Result<(), String> {
        self.actions.push(Action::Release);
        self.release_error
            .map_or(Ok(()), |message| Err(message.into()))
    }
}

fn query() -> Action {
    Action::Send(vec![0xf0, 0, 1, 0x0c, 3, 0x0c, 0, 0xf7])
}

fn wait() -> Action {
    Action::Receive(Duration::from_millis(1000))
}

#[test]
fn decodes_evidenced_fields_and_keeps_model_and_raw_values() {
    for (id, model) in [(196616, Model::Combo), (196617, Model::Head)] {
        let mut reply = REPLY;
        if model == Model::Head {
            reply[12] = 1;
            reply[16] = 0;
        }
        let mut fake = Fake {
            replies: [Ok(Some(reply.to_vec()))].into(),
            ..Fake::default()
        };
        let globals = read(&mut fake, id).unwrap().unwrap();
        assert_eq!(
            globals,
            Globals {
                model,
                air_active: true,
                air_model: 3,
                wide_mode_enabled: false,
                wide_mode_trim_raw: 48,
                speakers_enabled: true,
                cabinet_mode: 5,
                stereo_enabled: model == Model::Combo,
                digital_out_format: 6,
                digital_out_source: 7,
                digital_out_jack: 8,
                digital_out_gain_raw: [reply[16], 9],
                variax_in_enabled: true,
                digital_in_source: 10,
                analog_in_enabled: false,
                variax_control_enabled: true,
                variax_wl: false,
                loudness: true,
                presence: false,
                favorite_switch_function: 11,
            }
        );
        assert_eq!(globals.wide_mode_trim(), 0.5);
        assert_eq!(
            globals.digital_out_gain(),
            if model == Model::Combo { -7 } else { 9 }
        );
        assert_eq!(fake.actions, [query(), wait(), Action::Release]);
    }
}

#[test]
fn disregards_other_and_malformed_frames_before_valid_reply() {
    let mut fake = Fake::default();
    for (index, byte) in [(0, 0), (3, 0x0d), (4, 7), (5, 0x01), (25, 0x80), (26, 0)] {
        let mut invalid = REPLY;
        invalid[index] = byte;
        fake.replies.push_back(Ok(Some(invalid.to_vec())));
    }
    let mut short = REPLY.to_vec();
    short.remove(6);
    fake.replies.push_back(Ok(Some(short)));
    let mut long = REPLY.to_vec();
    long.insert(6, 0);
    fake.replies.push_back(Ok(Some(long)));
    fake.replies.push_back(Ok(Some(REPLY.to_vec())));
    assert!(read(&mut fake, 196616).unwrap().is_some());
    let mut expected = vec![query()];
    expected.extend((0..9).map(|_| wait()));
    expected.push(Action::Release);
    assert_eq!(fake.actions, expected);
}

#[test]
fn timeout_releases_without_resending() {
    let mut fake = Fake {
        replies: [Ok(Some(vec![0xf0, 0xf7])), Ok(None)].into(),
        ..Fake::default()
    };
    assert_eq!(read(&mut fake, 196617), Ok(None));
    assert_eq!(fake.actions, [query(), wait(), wait(), Action::Release]);
}

#[test]
fn unknown_editor_product_releases_without_traffic() {
    let mut fake = Fake::default();
    assert!(read(&mut fake, 0x0003_0000).is_err());
    assert_eq!(fake.actions, [Action::Release]);
}

#[test]
fn failed_send_releases_without_waiting() {
    let mut fake = Fake {
        send_error: Some("send failed"),
        ..Fake::default()
    };
    assert_eq!(read(&mut fake, 196617), Err("send failed".into()));
    assert_eq!(fake.actions, [query(), Action::Release]);
}

#[test]
fn failed_release_suppresses_a_result_and_preserves_receive_error() {
    for model in [Model::Combo, Model::Head] {
        for (reply, expected) in [
            (
                Ok(Some(REPLY.to_vec())),
                "Checked release failed: release failed",
            ),
            (Ok(None), "Checked release failed: release failed"),
            (
                Err("receive failed".into()),
                "receive failed Checked release also failed: release failed",
            ),
        ] {
            let mut fake = Fake {
                replies: [reply].into(),
                release_error: Some("release failed"),
                ..Fake::default()
            };
            assert_eq!(read(&mut fake, model.editor_id()), Err(expected.into()));
            assert_eq!(fake.actions, [query(), wait(), Action::Release]);
        }
    }
}
