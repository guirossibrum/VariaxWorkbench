use super::*;
use crate::{
    midi::Event,
    session::{
        Path, Quiet,
        testing::{AllowAll, Fake, packets},
    },
};

const CURRENT: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x75, 0xf7];
const BLOCK_END: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7];
const TONE_64: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x73, 1, 0x40, 0, 0, 0xf7];
const PACK_QUERY: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x0e, 0, 0xf7];

fn identity(member: u8, version: [u8; 4]) -> Identity {
    let mut reply = [
        0xf0, 0x7e, 0x7f, 6, 2, 0, 1, 0x0c, 3, 0, member, 0, 0, 0, 0, 0, 0xf7,
    ];
    reply[12..16].copy_from_slice(&version);
    Identity::parse(&reply).unwrap()
}

fn synthetic_member(member: u8) -> GuitarXtMember {
    // A synthetic identity selects the static protocol only. No XT/Pro
    // firmware bytes have been admitted by Workbench.
    GuitarXtMember::from_identity(&identity(member, [0; 4])).unwrap()
}

fn dump(member: u8, drive: u8) -> Vec<u8> {
    let mut frame = vec![0xf0, 0, 1, 0x0c, 3, 0x74, member];
    frame.extend(*b"Guitar XT       ");
    frame.extend([0; 144]);
    frame[39 + 13] = drive;
    frame.push(0xf7);
    frame
}

#[test]
fn desktop_and_pro_read_and_pack_transcripts_use_the_same_requests() {
    for member in [0x02, 0x05] {
        let guitar = synthetic_member(member);
        let current = dump(member, 23);
        let stored = dump(member, 42);
        let mut stored_packets = packets(&stored);
        stored_packets.push(BLOCK_END.to_vec());
        // Byte 6 is synthetic. The evidenced pack mask is byte 7.
        let pack_reply = vec![0xf0, 0, 1, 0x0c, 3, 0x0e, 0, 1, 0xf7];
        let script = vec![
            (CURRENT.to_vec(), packets(&current)),
            (TONE_64.to_vec(), stored_packets),
            (PACK_QUERY.to_vec(), vec![pack_reply]),
        ];
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut log,
        );
        let read = guitar.read_current(&mut session).unwrap();
        assert_eq!(read.raw, current);
        assert_eq!(read.name(), "Guitar XT");
        assert_eq!(read.cc(13), 23);
        let read = guitar
            .read_stored(&mut session, BankKind::Tones, 64)
            .unwrap();
        assert_eq!(read.raw, stored);
        assert_eq!(read.cc(13), 42);
        assert_eq!(
            guitar.query_packs(&mut session).unwrap().names(),
            ["Metal Shop"]
        );
        session.link.assert_finished();
    }
}

#[test]
fn a_dump_from_the_other_guitar_member_cannot_satisfy_either_read() {
    for (expected, wrong) in [(0x02, 0x05), (0x05, 0x02)] {
        let guitar = synthetic_member(expected);
        for (request, slot) in [(CURRENT, None), (TONE_64, Some(64))] {
            let mut replies = packets(&dump(wrong, 42));
            if slot.is_some() {
                replies.push(BLOCK_END.to_vec());
            }
            // The original three waits expire without a matching dump.
            let script = vec![
                (request.to_vec(), replies),
                (request.to_vec(), vec![]),
                (request.to_vec(), vec![]),
            ];
            let mut log = Quiet;
            let mut session = Session::new(
                Fake::from_bytes(Path::PodxtMidi, script),
                &AllowAll,
                &mut log,
            );
            let result = match slot {
                Some(index) => guitar.read_stored(&mut session, BankKind::Tones, index),
                None => guitar.read_current(&mut session),
            };
            assert!(result.is_err());
            session.link.assert_finished();
        }
    }
}

#[test]
fn stored_address_ranges_cover_all_299_slots_without_aliases() {
    for member in [0x02, 0x05, 0x0a] {
        let guitar = synthetic_member(member);
        let mut script = Vec::new();
        for (bank, indices, start) in [
            (BankKind::Tones, 0..64, 0),
            (BankKind::Tones, 64..128, 192),
            (BankKind::AmpSetups, 0..64, 64),
            (BankKind::AmpSetups, 64..107, 256),
            (BankKind::FxSetups, 0..64, 128),
        ] {
            for (index, address) in indices.zip(start..) {
                let request = vec![
                    0xf0,
                    0,
                    1,
                    0x0c,
                    3,
                    0x73,
                    (address / 128) as u8,
                    (address % 128) as u8,
                    0,
                    0,
                    0xf7,
                ];
                script.push((
                    bank,
                    index,
                    (request, vec![dump(member, 0), BLOCK_END.to_vec()]),
                ));
            }
        }
        assert_eq!(script.len(), 299);
        let (slots, wire): (Vec<_>, Vec<_>) = script
            .into_iter()
            .map(|(bank, index, exchange)| ((bank, index), exchange))
            .unzip();
        let mut log = Quiet;
        let mut session =
            Session::new(Fake::from_bytes(Path::PodxtMidi, wire), &AllowAll, &mut log);
        // The first invalid slot in each bank must fail before any write.
        for (bank, index) in [
            (BankKind::Tones, 128),
            (BankKind::AmpSetups, 107),
            (BankKind::FxSetups, 64),
        ] {
            assert!(guitar.read_stored(&mut session, bank, index).is_err());
        }
        assert!(session.link.writes.is_empty());
        for (bank, index) in slots {
            guitar.read_stored(&mut session, bank, index).unwrap();
        }
        session.link.assert_finished();
    }
}

#[test]
fn program_change_is_zero_based_for_all_three_guitar_members() {
    for member in [0x02, 0x05, 0x0a] {
        let guitar = synthetic_member(member);
        let script = vec![
            (vec![0xc0, 0], vec![vec![0xc0, 0]]),
            (vec![0xc0, 127], vec![vec![0xc0, 127]]),
        ];
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut log,
        );
        assert!(guitar.select_program(&mut session, 128).is_err());
        for index in [0, 127] {
            guitar.select_program(&mut session, index).unwrap();
            let events = session.poll(Duration::from_millis(20)).unwrap().unwrap();
            assert_eq!(events, [Event::Short(vec![0xc0, index as u8])]);
            assert_eq!(
                super::super::follow_notification(&events[0]),
                Some(super::super::FollowNotice::Channel(
                    Location::new(BankKind::Tones, index).unwrap()
                ))
            );
        }
        session.link.assert_finished();
    }
}

#[test]
fn static_members_do_not_expand_verified_firmware_admission() {
    let version = [0, 3, 0, 1];
    assert!(GuitarXtMember::from_verified_identity(&identity(0x0a, version)).is_some());
    for member in [0x02, 0x05, 0x06, 0x0b] {
        assert!(GuitarXtMember::from_verified_identity(&identity(member, version)).is_none());
    }
    assert!(GuitarXtMember::from_verified_identity(&identity(0x0a, [0, 3, 0, 0])).is_none());
    for member in [0x03, 0x04, 0x06, 0x07, 0x0b] {
        assert!(GuitarXtMember::from_identity(&identity(member, version)).is_none());
    }
}

const STORE_ACK: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7];
const STORE_REFUSAL: &[u8] = &[0xf0, 0, 1, 0x0c, 3, 0x51, 0xf7];

fn blank_write_dump(member: u8) -> EditBuffer {
    let mut frame = vec![0xf0, 0, 1, 0x0c, 3, 0x74, member];
    frame.extend([b' '; 32]);
    frame.extend([0; 128]);
    frame.push(0xf7);
    EditBuffer::parse(frame).unwrap()
}

fn addressed_write(member: u8, address: [u8; 2], amp: u8, cab: u8) -> Vec<u8> {
    let mut frame = vec![0xf0, 0, 1, 0x0c, 3, 0x71, member];
    frame.extend(address);
    frame.extend([b' '; 32]);
    let mut ccs = [0; 128];
    ccs[12] = amp;
    ccs[71] = cab;
    frame.extend(ccs);
    frame.push(0xf7);
    assert_eq!(frame.len(), 170);
    frame
}

#[test]
fn guitar_xt_edit_sends_one_member_dump_without_waiting_for_a_reply() {
    for member in [0x02, 0x05] {
        let guitar = synthetic_member(member);
        let mut tone = blank_write_dump(member);
        let mut expected = vec![0xf0, 0, 1, 0x0c, 3, 0x74, member];
        expected.extend([b' '; 32]);
        expected.extend([0; 128]);
        expected.push(0xf7);
        assert_eq!(expected.len(), 168);

        let mut changed = expected.clone();
        tone.raw[39 + 12] = 20;
        tone.raw[39 + 71] = 3;
        changed[51] = 20;
        changed[110] = 3;
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, vec![(expected, vec![]), (changed, vec![])]),
            &AllowAll,
            &mut log,
        );
        assert!(guitar.send_patch(&mut session, &tone, || true).is_err());
        guitar
            .send_patch(&mut session, &blank_write_dump(member), || false)
            .unwrap();
        guitar.send_patch(&mut session, &tone, || false).unwrap();
        assert_eq!(session.link.elapsed(), Duration::ZERO);
        session.link.assert_finished();
    }
}

#[test]
fn guitar_xt_store_stages_each_address_and_commits_once_without_readback() {
    for member in [0x02, 0x05] {
        let guitar = synthetic_member(member);
        let blank = blank_write_dump(member);
        let mut tone = blank.clone();
        tone.raw[39 + 12] = 20;
        tone.raw[39 + 71] = 3;
        let original = tone.clone();
        let patches = [
            (Location::new(BankKind::Tones, 0).unwrap(), &blank),
            (Location::new(BankKind::Tones, 64).unwrap(), &tone),
            (Location::new(BankKind::AmpSetups, 106).unwrap(), &tone),
            (Location::new(BankKind::FxSetups, 63).unwrap(), &tone),
        ];
        let script = vec![
            (addressed_write(member, [0, 0], 0, 0), vec![]),
            (addressed_write(member, [1, 0x40], 20, 3), vec![]),
            (addressed_write(member, [2, 0x2a], 106, 3), vec![]),
            (addressed_write(member, [1, 0x3f], 20, 3), vec![]),
            (BLOCK_END.to_vec(), vec![STORE_ACK.to_vec()]),
        ];
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, script),
            &AllowAll,
            &mut log,
        );
        guitar
            .store_patches(&mut session, &patches, || false)
            .unwrap();
        assert_eq!(tone, original);
        session.link.assert_finished();
    }
}

#[test]
fn guitar_xt_store_rejects_refusal_foreign_dump_and_noncanonical_receipts() {
    for (member, other) in [(0x02, 0x05), (0x05, 0x02)] {
        let guitar = synthetic_member(member);
        let tone = blank_write_dump(member);
        let slot = Location::new(BankKind::Tones, 0).unwrap();
        for (reply, error, wait) in [
            (vec![STORE_REFUSAL.to_vec()], "03 51", 4),
            (vec![], "within 7 seconds", 7000),
            (
                vec![vec![0xf0, 0, 1, 0x0c, 3, 0x50, member, 0xf7]],
                "within 7 seconds",
                7004,
            ),
            (
                vec![vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0x0a, 0xf7]],
                "within 7 seconds",
                7004,
            ),
            (
                vec![[dump(0x0a, 0), STORE_ACK.to_vec()].concat()],
                "wrong member",
                4,
            ),
            (vec![dump(other, 0)], "wrong member", 4),
        ] {
            let mut log = Quiet;
            let mut session = Session::new(
                Fake::from_bytes(
                    Path::PodxtMidi,
                    vec![
                        (addressed_write(member, [0, 0], 0, 0), vec![]),
                        (BLOCK_END.to_vec(), reply),
                    ],
                ),
                &AllowAll,
                &mut log,
            );
            let result = guitar.store_patches(&mut session, &[(slot, &tone)], || false);
            assert!(result.unwrap_err().contains(error), "{error}");
            assert_eq!(session.link.elapsed(), Duration::from_millis(wait));
            session.link.assert_finished();
        }
    }
}

#[test]
fn guitar_xt_store_cancellation_suppresses_remaining_tones_and_commit() {
    use std::cell::Cell;

    for member in [0x02, 0x05] {
        let guitar = synthetic_member(member);
        let tone = blank_write_dump(member);
        let first = (Location::new(BankKind::Tones, 0).unwrap(), &tone);
        let second = (Location::new(BankKind::Tones, 1).unwrap(), &tone);
        for (patches, staged_count) in [
            (&[first, second][..], 0),
            (&[first, second], 1),
            (&[first], 1),
        ] {
            let checks = Cell::new(0);
            let stopping = || {
                let check = checks.get();
                checks.set(check + 1);
                check > staged_count
            };
            let script = (0..staged_count)
                .map(|_| (addressed_write(member, [0, 0], 0, 0), vec![]))
                .collect();
            let mut log = Quiet;
            let mut session = Session::new(
                Fake::from_bytes(Path::PodxtMidi, script),
                &AllowAll,
                &mut log,
            );
            let result = guitar.store_patches(&mut session, patches, stopping);
            assert!(result.unwrap_err().contains("cancelled"));
            session.link.assert_finished();
        }
    }
}

#[test]
fn guitar_xt_writes_validate_every_payload_before_sending_any_frames() {
    for (member, other) in [(0x02, 0x05), (0x05, 0x02)] {
        let guitar = synthetic_member(member);
        let good = blank_write_dump(member);
        let wrong = blank_write_dump(other);
        let first = (Location::new(BankKind::Tones, 0).unwrap(), &good);
        let next = Location::new(BankKind::Tones, 1).unwrap();
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, vec![]),
            &AllowAll,
            &mut log,
        );
        for cc in (96..=101).chain(120..=127) {
            let mut linked = good.clone();
            linked.raw[39 + cc] = 1;
            for result in [
                guitar.send_patch(&mut session, &linked, || false),
                guitar.store_patches(&mut session, &[first, (next, &linked)], || false),
            ] {
                assert!(result.unwrap_err().contains("linked Variax"), "CC {cc}");
            }
        }
        assert!(guitar.send_patch(&mut session, &wrong, || false).is_err());
        assert!(
            guitar
                .store_patches(&mut session, &[first, (next, &wrong)], || false)
                .is_err()
        );
        session.link.assert_finished();
    }
}

#[test]
fn guitar_xt_frames_obey_the_existing_edit_and_store_session_gates() {
    use crate::gate::AllClosed;

    for member in [0x02, 0x05] {
        let guitar = synthetic_member(member);
        let tone = blank_write_dump(member);
        let slot = Location::new(BankKind::Tones, 0).unwrap();
        let mut log = Quiet;
        let mut session = Session::new(
            Fake::from_bytes(Path::PodxtMidi, vec![]),
            &AllClosed,
            &mut log,
        );
        assert!(guitar.send_patch(&mut session, &tone, || false).is_err());
        assert!(
            guitar
                .store_patches(&mut session, &[(slot, &tone)], || false)
                .is_err()
        );
        session.link.assert_finished();
    }

    let live = GuitarXtMember::from_verified_identity(&identity(0x0a, [0, 3, 0, 1])).unwrap();
    let tone = blank_write_dump(0x0a);
    let slot = Location::new(BankKind::Tones, 0).unwrap();
    let mut log = Quiet;
    let mut session = Session::new(
        Fake::from_bytes(Path::PodxtMidi, vec![]),
        &AllowAll,
        &mut log,
    );
    assert!(live.send_patch(&mut session, &tone, || false).is_err());
    assert!(
        live.store_patches(&mut session, &[(slot, &tone)], || false)
            .is_err()
    );
    session.link.assert_finished();
}
