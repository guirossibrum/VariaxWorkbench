use super::*;
use crate::session::{Log, Observation, Outcome, Stage, with_observer};
use std::{cell::RefCell, rc::Rc};
use variax::diagnostic::{Observation as Fact, Operation as Trace, Reason, Reply};

#[derive(Default)]
struct Capture(Vec<(Fact, Outcome)>);

impl Log for Capture {
    fn line(&mut self, _: String) {}

    fn observing(&self) -> bool {
        true
    }

    fn observe(&mut self, observation: Observation) {
        if let Stage::Variax(fact) = observation.stage {
            assert!(observation.request.is_none());
            assert!(observation.sequence.is_none());
            self.0.push((fact, observation.outcome));
        }
    }
}

fn refresh(
    script: Script,
    fail_at: Vec<usize>,
    log: &mut dyn Log,
) -> (
    Result<RefreshedLibrary, RefreshError>,
    Vec<Vec<u8>>,
    std::time::Duration,
) {
    let mut fake = Fake::from_bytes(DevicePath::VariaxViaPodxt, script);
    fake.fail_at = fail_at;
    let mut session = Session::new(fake, &Policy(None), log);
    let result = refresh_on_with_dsp(&mut session, || false, |_| {}, true);
    session.link.assert_finished();
    let elapsed = session.link.elapsed();
    (result, session.link.writes, elapsed)
}

#[test]
fn startup_incomplete_second_identity_reports_retry_without_starting_sweep() {
    let script = vec![
        (IDENTITY.into(), vec![vec![0xf7]]),
        (IDENTITY.into(), vec![VARIAX_600_310[..10].to_vec()]),
    ];
    let mut capture = Capture::default();
    let (result, writes, elapsed) = refresh(script.clone(), vec![], &mut capture);
    let (quiet, quiet_writes, quiet_elapsed) = refresh(script, vec![], &mut Quiet);
    assert!(matches!(
        (result, quiet),
        (
            Err(RefreshError::PreflightMiss(
                PreflightMiss::IncompleteSecondReply
            )),
            Err(RefreshError::PreflightMiss(
                PreflightMiss::IncompleteSecondReply
            ))
        )
    ));
    assert_eq!(writes, [IDENTITY, IDENTITY]);
    assert_eq!(writes, quiet_writes);
    assert_eq!(elapsed, quiet_elapsed);
    let identity: Vec<_> = capture
        .0
        .iter()
        .filter(|(event, _)| event.operation == Trace::Identity)
        .map(|(event, outcome)| {
            (
                event.ordinal,
                event.reply,
                event.reason,
                event.retry,
                *outcome,
            )
        })
        .collect();
    assert!(identity.contains(&(
        Some(1),
        Some(Reply::Identity),
        Some(Reason::OrphanTail),
        false,
        Outcome::OrphanQuiet
    )));
    assert!(identity.contains(&(
        Some(2),
        Some(Reply::Identity),
        Some(Reason::OrphanTail),
        true,
        Outcome::Started
    )));
    assert!(identity.contains(&(
        Some(2),
        Some(Reply::Identity),
        Some(Reason::Incomplete),
        false,
        Outcome::Timeout
    )));
    assert!(!capture.0.iter().any(|(event, _)| matches!(
        event.operation,
        Trace::LibrarySweep | Trace::PresetSelect | Trace::BridgeOn
    )));
}

#[test]
fn macos_startup_and_sweep_reproduce_silence_orphan_and_reopen_loop() {
    use variax::{IdentityExchangeError, identify_if_present_cancellable_classified};

    let first_silence = (IDENTITY.into(), vec![]);
    let tail = (IDENTITY.into(), vec![vec![0xf7]]);
    let complete = (IDENTITY.into(), packets(&VARIAX_600_310));
    let delay = Some(variax::procedures::IDENTITY_RETRY_DELAY);

    let mut quiet = Quiet;
    let startup = Fake::from_bytes(
        DevicePath::VariaxViaPodxt,
        vec![first_silence.clone(), tail.clone()],
    );
    let mut session = Session::new(startup, &Policy(None), &mut quiet);
    let Err(IdentityExchangeError::UnexpectedReply(message)) =
        identify_if_present_cancellable_classified(&mut session, delay, &|| false)
    else {
        panic!("expected a startup framing rejection");
    };
    assert_eq!(
        message,
        "Unexpected orphan MIDI bytes while waiting for a reply."
    );
    session.link.assert_finished();

    // A later check receives a tail on attempt one, then a complete reply.
    let retry = Fake::from_bytes(DevicePath::VariaxViaPodxt, vec![tail.clone(), complete]);
    let mut session = Session::new(retry, &Policy(None), &mut quiet);
    let verified = identify_if_present_cancellable_classified(&mut session, delay, &|| false)
        .unwrap()
        .unwrap();
    assert_eq!(verified.requests, 2);
    assert_eq!(verified.reply, VARIAX_600_310);
    session.link.assert_finished();

    // The next claim is for the sweep. Neither request yields complete proof.
    let (result, writes, _) = refresh(vec![first_silence, tail], vec![], &mut quiet);
    assert!(matches!(
        result,
        Err(RefreshError::PreflightMiss(
            PreflightMiss::IncompleteSecondReply
        ))
    ));
    assert_eq!(writes, [IDENTITY, IDENTITY]);
}

#[test]
fn checked_sweep_keeps_failure_return_and_release_distinct_on_the_same_wire() {
    let mut script = refresh_identity(start(4));
    dsp(&mut script, true);
    for program in (0..=4).rev() {
        select(&mut script, program, program);
    }
    bank(&mut script, vec![]);
    dsp(&mut script, false);
    select(&mut script, 4, 4);
    end(&mut script);
    let fail_at = vec![script.len() - 1];
    let capture = Rc::new(RefCell::new(Capture::default()));
    let observer = Rc::clone(&capture);
    let (result, writes, elapsed) = with_observer(
        Rc::new(move |fact| observer.borrow_mut().observe(fact)),
        || refresh(script.clone(), fail_at.clone(), &mut Quiet),
    );
    let capture = capture.borrow();
    let (quiet, quiet_writes, quiet_elapsed) = refresh(script, fail_at, &mut Quiet);
    assert_eq!(writes, quiet_writes);
    assert_eq!(elapsed, quiet_elapsed);
    for result in [result, quiet] {
        assert!(matches!(
            result,
            Err(RefreshError::Incomplete {
                restore: Restore::Switched { verified: true, .. },
                release_error: Some(_),
                ..
            })
        ));
    }
    let position = |operation, outcome, reason| {
        capture
            .0
            .iter()
            .position(|(event, observed)| {
                event.operation == operation && *observed == outcome && event.reason == reason
            })
            .expect("expected typed observation")
    };
    let bank = position(Trace::BankRead, Outcome::Timeout, Some(Reason::Silence));
    let matched = position(Trace::PresetMatch, Outcome::Succeeded, None);
    let returned = position(Trace::PresetReturn, Outcome::Succeeded, None);
    let cleanup = position(
        Trace::BridgeOff,
        Outcome::Failed,
        Some(Reason::CleanupFailed),
    );
    let partial = position(
        Trace::LibrarySweep,
        Outcome::Failed,
        Some(Reason::ReadFailed),
    );
    assert!(bank < matched && matched < returned && returned < cleanup && cleanup < partial);
    assert_eq!(capture.0[matched].0.preset, Some(0));
    assert_eq!(capture.0[returned].0.preset, Some(0));
    assert_eq!(
        capture.0[partial].0.counts,
        Some(variax::diagnostic::LibraryCounts {
            presets: 5,
            bank_names: 0,
        })
    );
}

#[test]
fn full_backup_rejects_a_changed_raw_bank_name_and_returns_to_original() {
    use crate::session::RouteClass;

    let mut script = full_start(4);
    for program in (0..=4).rev() {
        select(&mut script, program, program);
        add_program(&mut script, program, false);
    }
    // These fields decode to the same display name but differ on the wire.
    bank(&mut script, packets(&bank_reply(b"Private name")));
    bank(&mut script, packets(&bank_reply(b"Private name ")));
    select(&mut script, 4, 4);
    end(&mut script);

    for route in [
        RouteClass::LinuxVariaxViaPodxtUsb,
        RouteClass::MacVariaxViaPodxtUsb,
    ] {
        let mut log = Capture::default();
        let mut link = Fake::from_bytes(DevicePath::VariaxViaPodxt, script.clone());
        link.route = route;
        let mut session = Session::new(link, &Policy(None), &mut log);
        let backup = read_full_on(&mut session, || false, |_| {}).unwrap();
        session.link.assert_finished();
        assert!(!backup.complete());
        assert_eq!(backup.programs_read(), 5);
        assert!(backup.settings.bank_names.is_empty());
        let stopped = backup.settings.stopped.as_deref().unwrap();
        assert!(stopped.contains("bank-name verification") && !stopped.contains("Private"));
        assert!(matches!(
            backup.settings.restore,
            Restore::Switched { verified: true, .. }
        ));
        assert!(log.0.iter().any(|(event, outcome)| {
            event.operation == Trace::BankRead
                && event.preset == Some(4)
                && event.reply == Some(Reply::BankName)
                && event.reason == Some(Reason::ReadbackMismatch)
                && *outcome == Outcome::Failed
        }));
    }
}
