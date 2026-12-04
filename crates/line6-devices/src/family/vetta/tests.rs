use super::*;

fn stored(bank: u8, index: u8) -> Read {
    Read::Stored(Slot::new(bank, index).unwrap())
}

fn dump_frame(stored_address: Option<u8>) -> (Vec<u8>, [u8; 512]) {
    let mut bytes = std::array::from_fn(|index| index as u8);
    bytes[18..34].copy_from_slice(b"Synthetic patch ");
    let mut frame = vec![0xf0, 0, 1, 0x0c, 3];
    if let Some(address) = stored_address {
        frame.extend([3, address]);
    } else {
        frame.push(1);
    }
    for byte in bytes {
        frame.extend([byte >> 4, byte & 0x0f]);
    }
    frame.push(0xf7);
    (frame, bytes)
}

#[test]
fn admits_only_the_two_static_editor_ids() {
    for (id, model) in [(196616, Model::Combo), (196617, Model::Head)] {
        assert_eq!(Model::from_editor_id(id), Some(model));
        assert_eq!(model.editor_id(), id);
    }
    for id in [0, 0x0003_0000, 0x0003_000a, 0x0007_0008] {
        assert_eq!(Model::from_editor_id(id), None);
    }
}

#[test]
fn addresses_both_banks_without_wrapping() {
    let current = Read::Current;
    assert_eq!(current.request(), [0xf0, 0, 1, 0x0c, 3, 0x0c, 1, 0xf7]);
    for (bank, slot, address) in [(0, 0, 0), (0, 63, 63), (1, 0, 64), (1, 63, 127)] {
        assert_eq!(
            stored(bank, slot).request(),
            [0xf0, 0, 1, 0x0c, 3, 0, address, 0xf7]
        );
    }
    for (bank, index) in [(0, 64), (1, 64), (2, 0), (255, 255)] {
        assert_eq!(Slot::new(bank, index), None);
    }
    assert_eq!(Read::REPLY_WAIT.as_millis(), 3000);
}

#[test]
fn decodes_full_current_and_addressed_dumps_for_each_model() {
    for (read, address, size) in [
        (Read::Current, None, 1031),
        (stored(0, 0), Some(0), 1032),
        (stored(1, 63), Some(127), 1032),
    ] {
        let (frame, expected) = dump_frame(address);
        assert_eq!(frame.len(), size);
        for model in [Model::Combo, Model::Head] {
            let decoded = read.decode_reply(model, &frame).unwrap();
            assert_eq!(decoded.model, model);
            assert_eq!(decoded.bytes, expected);
            assert_eq!(decoded.name_bytes(), b"Synthetic patch ");
        }
    }
}

#[test]
fn refuses_crossed_dump_forms_and_mismatched_stored_address() {
    let (current, _) = dump_frame(None);
    let (stored_reply, _) = dump_frame(Some(64));
    assert_eq!(
        Read::Current.decode_reply(Model::Combo, &stored_reply),
        None
    );
    assert_eq!(stored(1, 0).decode_reply(Model::Combo, &current), None);
    assert_eq!(stored(0, 0).decode_reply(Model::Combo, &stored_reply), None);
}

#[test]
fn refuses_bad_framing_lengths_and_non_nibble_data() {
    let (frame, _) = dump_frame(None);
    for (offset, byte) in [
        (0, 0),
        (3, 0x0d),
        (4, 7),
        (5, 0x74),
        (6, 0x10),
        (7, 0x7f),
        (1030, 0),
    ] {
        let mut bad = frame.clone();
        bad[offset] = byte;
        assert_eq!(Read::Current.decode_reply(Model::Head, &bad), None);
    }

    let mut short = frame.clone();
    short.remove(6);
    let mut long = frame;
    long.insert(6, 0);
    let mut live = vec![0; 168];
    live[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    live[167] = 0xf7;
    for bad in [short, long, live, vec![]] {
        assert_eq!(Read::Current.decode_reply(Model::Head, &bad), None);
    }
}

/// Drive the existing request and decoder over synthetic MIDI packets.
/// This is a fixture for offline matching, separate from the original
/// editor's native filtering and dispatch loop.
fn replay_dump(
    read: Read,
    model: Model,
    expected_request: [u8; 8],
    replies: impl IntoIterator<Item = Vec<u8>>,
) -> Option<Dump> {
    use crate::midi::{Assembler, Event};
    use crate::session::{
        Link, Path,
        testing::{Fake, packets},
    };

    let packets = replies
        .into_iter()
        .flat_map(|frame| packets(&frame))
        .collect();
    let mut link = Fake::from_bytes(
        Path::new("offline Vetta II fixture"),
        vec![(expected_request.to_vec(), packets)],
    );
    let mut assembler = Assembler::default();
    link.write(&read.request()).unwrap();
    let deadline = link.elapsed() + Read::REPLY_WAIT;
    while let Some(packet) = link.read(deadline.saturating_sub(link.elapsed())).unwrap() {
        for event in assembler.feed(&packet).unwrap() {
            if let Event::Sysex(frame) = event
                && let Some(dump) = read.decode_reply(model, &frame)
            {
                link.assert_finished();
                assert_eq!(link.writes.len(), 1);
                return Some(dump);
            }
        }
        if link.elapsed() >= deadline {
            break;
        }
    }
    link.assert_finished();
    assert_eq!(link.elapsed(), Duration::from_secs(3));
    assert_eq!(link.writes.len(), 1);
    None
}

#[test]
fn packetized_current_and_stored_replies_keep_model_and_address() {
    for model in [Model::Combo, Model::Head] {
        let (edit, edit_bytes) = dump_frame(None);
        let (factory, _) = dump_frame(Some(64));
        let current = replay_dump(
            Read::Current,
            model,
            [0xf0, 0, 1, 0x0c, 3, 0x0c, 1, 0xf7],
            [factory, edit.clone()],
        );
        assert_eq!(
            current,
            Some(Dump {
                model,
                bytes: edit_bytes
            })
        );

        for (bank, index, address, wrong_address) in [
            (0, 0, 0, 1),
            (0, 63, 63, 64),
            (1, 0, 64, 63),
            (1, 63, 127, 126),
        ] {
            let (mut right, mut expected) = dump_frame(Some(address));
            // Distinguish the wanted payload from both unrelated dump forms.
            right[7..9].copy_from_slice(&[0x0a, 0x05]);
            expected[0] = 0xa5;
            let (wrong, _) = dump_frame(Some(wrong_address));
            let mut malformed = right.clone();
            malformed[3] = 0x0d;
            let result = replay_dump(
                stored(bank, index),
                model,
                [0xf0, 0, 1, 0x0c, 3, 0, address, 0xf7],
                [edit.clone(), wrong, malformed, right],
            );
            assert_eq!(
                result,
                Some(Dump {
                    model,
                    bytes: expected
                })
            );
        }
    }
}

#[test]
fn packetized_stored_read_with_only_invalid_replies_yields_no_dump() {
    let (mut malformed, _) = dump_frame(Some(64));
    malformed[7] = 0x10;
    let (wrong, _) = dump_frame(Some(63));
    for model in [Model::Combo, Model::Head] {
        assert_eq!(
            replay_dump(
                stored(1, 0),
                model,
                [0xf0, 0, 1, 0x0c, 3, 0, 64, 0xf7],
                [malformed.clone(), wrong.clone()],
            ),
            None
        );
    }
}
