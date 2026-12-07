//! Synthetic 500/700 reads from Luca's #549 USB Interface report.
//! The fake models the observed bare messages, not an admitted native route.

use super::*;
use crate::{
    family::variax::{
        procedures::{self, PROGRAM_BYTES},
        span_read::read_active_spans,
    },
    identity::Identity,
    session::{Link, testing::AllowAll},
};

const FACTORY_WORDS: usize = 873;

#[derive(Debug, PartialEq, Eq)]
enum Captured {
    Factory(Vec<u32>),
    Editable(Box<[u8; PROGRAM_BYTES]>),
}

fn program_number(preset: Preset, factory: bool) -> u8 {
    let editable = preset.program_number();
    if factory && (1..=10).contains(&preset.bank()) {
        editable - 55
    } else {
        editable
    }
}

// The report describes one Variax 500. Its shared identity cannot tell it
// apart from a 700 and the reported store stamp is not a firmware identity.
fn capture(
    session: &mut Session<Fake>,
    reply: &Identity,
    preset: Preset,
    factory: bool,
    release: impl FnOnce() -> Result<(), String>,
) -> Result<Captured, String> {
    let read = (|| {
        if !reply.is_line6() || (reply.family, reply.member) != (7, 0) {
            return Err("wrong electric Variax family".to_owned());
        }
        session.send(variax::VariaxRequest::SessionOn)?;
        let read = (|| {
            session
                .link
                .write(&[0xc0, program_number(preset, factory)])?;
            let mut words = [0; 1092];
            let spans: Vec<_> = procedures::chunks().into_iter().collect();
            read_active_spans(
                session,
                &spans,
                || false,
                |reply| {
                    let start = usize::from(reply.span.start());
                    words[start..start + reply.words.len()].copy_from_slice(&reply.words);
                    Ok(())
                },
            )?;
            if factory {
                Ok(Captured::Factory(words[..FACTORY_WORDS].to_vec()))
            } else {
                let packed = procedures::pack(&words);
                check_program_checksum(&packed)?;
                Ok(Captured::Editable(Box::new(packed)))
            }
        })();
        let off = session.send(variax::VariaxRequest::SessionOff);
        match (read, off) {
            (Ok(result), Ok(())) => Ok(result),
            (Err(error), _) | (Ok(_), Err(error)) => Err(error),
        }
    })();
    let closed = release();
    match (read, closed) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), _) | (Ok(_), Err(error)) => Err(error),
    }
}

fn identity(member: u8) -> Identity {
    let mut reply = VARIAX_600;
    reply[10] = member;
    Identity::parse(&reply).unwrap()
}

fn script(preset: Preset, factory: bool, words: &[u32; 1092]) -> Script {
    let mut script = vec![
        (SESSION_ON.to_vec(), vec![]),
        (vec![0xc0, program_number(preset, factory)], vec![]),
    ];
    script.extend(
        words
            .chunks(32)
            .enumerate()
            .map(|(index, chunk)| program_exchange((index * 32) as u16, chunk.iter().copied())),
    );
    script.push((SESSION_OFF.to_vec(), vec![]));
    script
}

fn fixture_words() -> [u32; 1092] {
    let mut words = std::array::from_fn(|i| (i as u32 * 17 + 3) & 0x00ff_ffff);
    let mut bytes = procedures::pack(&words);
    procedures::set_firmware_checksum(&mut bytes);
    words[1091] = u32::from_be_bytes([0, bytes[3273], bytes[3274], bytes[3275]]);
    words
}

#[test]
fn electric_500_factory_and_editable_pc_boundaries() {
    for (bank, slot, factory, editable) in [
        (0, 0, 4, 4),
        (0, 4, 0, 0),
        (1, 0, 9, 64),
        (1, 4, 5, 60),
        (10, 0, 54, 109),
        (10, 4, 50, 105),
        (11, 0, 59, 59),
        (11, 4, 55, 55),
    ] {
        let preset = Preset::new(bank, slot).unwrap();
        assert_eq!(program_number(preset, true), factory);
        assert_eq!(program_number(preset, false), editable);
    }
}

#[test]
fn electric_500_fake_read_keeps_factory_tail_out_and_validates_complete_editable() {
    let preset = Preset::new(1, 0).unwrap();
    let original = fixture_words();
    let mut stale = original;
    for (i, word) in stale[FACTORY_WORDS..].iter_mut().enumerate() {
        *word = (i as u32 + 42) & 0x00ff_ffff;
    }
    assert!(check_program_checksum(&procedures::pack(&stale)).is_err());
    let first = program_exchange(0, stale[..32].iter().copied());
    assert_eq!(first.0.len(), 20);
    assert_eq!(first.1.concat().len(), 200);

    let mut quiet = Quiet;
    let fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, script(preset, true, &stale));
    let mut session = Session::new(fake, &AllowAll, &mut quiet);
    let result = capture(&mut session, &identity(0), preset, true, || Ok(())).unwrap();
    assert_eq!(
        result,
        Captured::Factory(original[..FACTORY_WORDS].to_vec())
    );
    session.link.assert_finished();

    let fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, script(preset, false, &original));
    let mut session = Session::new(fake, &AllowAll, &mut quiet);
    let result = capture(&mut session, &identity(0), preset, false, || Ok(())).unwrap();
    assert_eq!(
        result,
        Captured::Editable(Box::new(procedures::pack(&original)))
    );
    session.link.assert_finished();

    let host_sum = original[..1089]
        .iter()
        .copied()
        .fold(0u32, u32::wrapping_add)
        & 0xff_ffff;
    assert_ne!(host_sum, original[1091]);
    assert_ne!(original[1089], 0);
    assert_ne!(original[1090], 0);
}

#[test]
fn electric_500_fake_read_refuses_wrong_family_and_failed_read_or_release() {
    let preset = Preset::new(1, 0).unwrap();
    let words = fixture_words();
    let mut quiet = Quiet;
    let fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, vec![]);
    let mut session = Session::new(fake, &AllowAll, &mut quiet);
    for member in [1, 2, 4, 5] {
        assert!(capture(&mut session, &identity(member), preset, false, || Ok(())).is_err());
    }
    session.link.assert_finished();

    let mut failed = script(preset, false, &words);
    failed.truncate(3);
    failed[2].1.clear();
    failed.push((SESSION_OFF.to_vec(), vec![]));
    let fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, failed);
    let mut session = Session::new(fake, &AllowAll, &mut quiet);
    let closed = Cell::new(false);
    assert!(
        capture(&mut session, &identity(0), preset, false, || {
            closed.set(true);
            Ok(())
        })
        .is_err()
    );
    assert!(closed.get());
    session.link.assert_finished();

    let fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, script(preset, false, &words));
    let mut session = Session::new(fake, &AllowAll, &mut quiet);
    assert_eq!(
        capture(&mut session, &identity(0), preset, false, || Err(
            "checked release failed".into()
        ))
        .unwrap_err(),
        "checked release failed"
    );
    session.link.assert_finished();
}
