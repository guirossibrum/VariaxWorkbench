use super::*;
use crate::family::podxt::{EDIT_BUFFER_LEN, PodxtRequest, ReadCommand, read_live};
use crate::identity::{LINE6, REQUEST};
use crate::session::testing::{AllowAll, Fake};
use crate::session::{Path, Quiet, Session};

#[test]
fn profiles_pin_the_three_guitar_xt_products() {
    use SharcLayout as Layout;
    let expected = [
        (0x0003_0002, 0x02, 0x5044, Layout::Desktop),
        (0x0003_0005, 0x05, 0x5050, Layout::Pro),
        (0x0003_000a, 0x0a, 0x4650, Layout::Live),
    ];
    for (row, (id, member, pid, layout)) in SHARC_PROFILES.iter().zip(expected) {
        assert_eq!(row.product.file_id(), id);
        assert_eq!(SharcProfile::for_file_id(id), Some(row));
        assert_eq!(row.identity_member, u16::from(member));
        assert_eq!(row.tone_member, member);
        assert_eq!(row.static_usb_id, Some(SharcUsbId { vid: 0x0e41, pid }));
        assert_eq!(row.layout, layout);
    }
    for unknown in [
        0x0003_0000,
        0x0003_0008,
        0x0003_0009,
        0x0003_000c,
        0x5050,
        0x05,
    ] {
        assert_eq!(SharcProfile::for_file_id(unknown), None);
    }
}

#[test]
fn deferred_products_have_no_operational_profile() {
    for id in [
        0x0000_0200,
        0x0000_0300,
        0x0000_0400, // Flextone II, POD 2.0, POD Pro
        0x0003_0003,
        0x0003_0004, // Flextone III, HD147
        0x0003_0006,
        0x0003_0007,
        0x0003_000b, // Bass PODxt variants
    ] {
        assert_eq!(
            SharcProfile::for_file_id(id),
            None,
            "profile for {id:#010x}"
        );
    }
}

#[test]
fn guitar_xt_profiles_keep_source_floor_banks_and_capabilities() {
    for row in SHARC_PROFILES {
        assert_eq!(row.java_firmware_minimum, 0x0300_0000);
        assert_eq!(
            BankKind::ALL.map(|bank| row.banks.size(bank)),
            [Some(128), Some(107), Some(64)]
        );
        assert_eq!(row.program_change_offset, 0);
        assert_eq!(row.read_completion, SharcReadCompletion::BlockEnd);
        assert_eq!(
            row.capabilities,
            SharcCapabilities {
                get_patch: true,
                send_patch: true,
                tuner: true,
                query_packs: true,
            }
        );
    }
}

fn identity_reply(family: u16, member: u16, version: [u8; 4]) -> Vec<u8> {
    let mut frame = vec![0xf0, 0x7e, 0x7f, 0x06, 0x02];
    frame.extend(LINE6);
    frame.extend(family.to_le_bytes());
    frame.extend(member.to_le_bytes());
    frame.extend(version);
    frame.push(0xf7);
    frame
}

fn empty_dump(member: u8) -> Vec<u8> {
    let mut frame = vec![0xf0, 0, 1, 0x0c, 0x03, 0x74, member];
    frame.extend([b' '; 32]);
    frame.extend([0; 128]);
    frame.push(0xf7);
    assert_eq!(frame.len(), EDIT_BUFFER_LEN);
    frame
}

#[test]
fn identity_and_tone_dumps_match_only_the_selected_member() {
    for member in [0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0a, 0x0b] {
        let reply = identity_reply(3, u16::from(member), [0, 3, 0, 1]);
        let identity = Identity::parse(&reply).unwrap();
        let dump = empty_dump(member);
        for row in SHARC_PROFILES {
            let same_product = row.product.file_id() == 0x0003_0000 + u32::from(member);
            assert_eq!(row.matches_identity(&identity), same_product);
            assert_eq!(row.matches_tone_dump(&dump), same_product);
            assert_eq!(
                row.matches_verified_identity(&identity),
                same_product && member == 0x0a
            );
        }
    }
    let pro = SharcProfile::for_file_id(0x0003_0005).unwrap();
    for (family, member) in [(7, 0x0005), (3, 0x0105)] {
        let reply = identity_reply(family, member, [0, 3, 0, 1]);
        assert!(!pro.matches_identity(&Identity::parse(&reply).unwrap()));
    }
    let mut dump = empty_dump(0x05);
    dump[EDIT_BUFFER_LEN - 1] = 0;
    assert!(!pro.matches_tone_dump(&dump));
    assert!(!pro.matches_tone_dump(&dump[..EDIT_BUFFER_LEN - 1]));
}

#[test]
fn rejected_editor_identities_send_no_follow_up_requests() {
    let live_version = [0, 3, 0, 1];
    let mut wrong_manufacturer = identity_reply(3, 0x0a, live_version);
    wrong_manufacturer[7] = 0x0d;
    let replies = [
        wrong_manufacturer,
        identity_reply(7, 0x0a, live_version),
        identity_reply(3, 0x02, live_version),
        identity_reply(3, 0x05, live_version),
        identity_reply(3, 0x0a, [0, 3, 0, 0]),
        identity_reply(3, 0x0a, [0, 3, 0, 2]),
        identity_reply(3, 0x0a, *b"0301"),
    ];
    for reply in replies {
        for command in [
            ReadCommand::Current,
            ReadCommand::Library,
            ReadCommand::Packs,
        ] {
            let fake = Fake::new(
                Path::PodxtMidi,
                vec![(PodxtRequest::Identity, vec![reply.clone()])],
            );
            let mut log = Quiet;
            let mut session = Session::new(fake, &AllowAll, &mut log);
            assert!(
                read_live(
                    &mut session,
                    command,
                    || false,
                    |_| {
                        panic!("published an update after rejecting identity");
                    }
                )
                .is_err(),
                "{command:?}, reply {reply:?}"
            );
            assert_eq!(session.sent, [REQUEST.to_vec()]);
            session.link.assert_finished();
        }
    }
}
