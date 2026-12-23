use super::*;
use crate::{
    PresetMetadata,
    cli_output::Status,
    device_probe::{BackendCalls, OsMetadataSource, ReadPass, Scenario, SimulatedRig},
    identity_stage::{IdentifyError, IdentifyStop, IdentityFailure, IdentityPair},
    session_log::{Endpoint, SessionLog, Severity},
};
use std::cell::Cell;

struct FakeRig {
    rig: SimulatedRig,
    refuse: Option<Stage>,
    cancelled: Option<Stage>,
    stop: std::rc::Rc<Cell<bool>>,
}

impl ProbeBackend for FakeRig {
    fn mode(&self) -> ProbeMode {
        ProbeMode::ThisComputer
    }

    fn can_run(&self, stage: Stage) -> bool {
        stage != Stage::ChangeCheck
    }

    fn os_metadata(&mut self) -> &dyn OsMetadataSource {
        self.rig.os_metadata()
    }

    fn identify(&mut self) -> Result<IdentityPair, IdentifyError> {
        if self.refuse == Some(Stage::Identification) {
            return Err(IdentifyError::Failed(IdentifyStop {
                failure: IdentityFailure::AccessDenied,
                cleanup: None,
                cleanup_ran: false,
                release_failed: false,
                reattach_failed: false,
                bridge: None,
                guitar: None,
                firmware_notice: None,
            }));
        }
        let result = self.rig.identify();
        // The scripted identity transport has finished release before the
        // CLI sees this interruption and considers asking about step 3.
        self.stop.set(self.cancelled == Some(Stage::Identification));
        result
    }

    fn read_settings(&mut self, pass: ReadPass) -> Result<PresetMetadata, String> {
        if self.refuse == Some(Stage::SettingsRead) {
            return Err("The Variax settings connection refused the open.".into());
        }
        self.rig.read_settings(pass)
    }
}

fn replay(
    answers: &[u8],
    refuse: Option<Stage>,
    cancelled: Option<Stage>,
    trace: &Trace,
) -> (
    Result<(), super::super::CommandError>,
    String,
    ProbeSession<FakeRig>,
) {
    let stopped = std::rc::Rc::new(Cell::new(false));
    let mut session = ProbeSession::new(FakeRig {
        rig: SimulatedRig::new(if refuse == Some(Stage::UsbRecognition) {
            Scenario::NothingConnected
        } else {
            Scenario::Connected
        }),
        refuse,
        cancelled,
        stop: stopped.clone(),
    });
    let mut terminal = Vec::new();
    let mut input = answers;
    let result = guide(
        &mut session,
        trace,
        &mut input,
        &mut terminal,
        || stopped.get(),
        |_, _, _, _| Ok(()),
    );
    (result, String::from_utf8(terminal).unwrap(), session)
}

#[test]
fn each_pass_offers_one_separate_consent_and_logs_the_completed_stage() {
    let root = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().into()), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Workbench);
    let (result, terminal, session) = replay(b"y\nYES\nyes\ny\n", None, None, &trace);
    result.unwrap();
    assert_eq!(terminal.matches("[y/N]").count(), 3);
    for stage in &Stage::LADDER[..3] {
        assert_eq!(session.status(*stage), StageStatus::Passed);
    }
    assert_eq!(session.status(Stage::ChangeCheck), StageStatus::NotRun);
    assert_eq!(
        session.backend().rig.calls(),
        BackendCalls {
            os_reads: 1,
            identity_requests: 1,
            settings_reads: 1,
        }
    );
    assert!(terminal.find("Step 1 passed").unwrap() < terminal.find("Step 2 –").unwrap());
    assert!(terminal.find("Step 2 passed").unwrap() < terminal.find("Step 3 –").unwrap());
    drop(guard);
    let log = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    let results: Vec<_> = log
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|row| row["category"] == "device_check_stage" && row["phase"] == "completed")
        .collect();
    assert_eq!(results.len(), 3, "{log}");
    assert!(results.iter().all(|row| row["status"] == "passed"), "{log}");
    assert!(!log.contains("SIMULATED") && !log.contains("1-2"));
}

#[test]
fn refusal_at_any_step_stops_before_the_next_consent() {
    for stage in &Stage::LADDER[..3] {
        let (result, terminal, session) = replay(
            b"yes\nyes\nyes\n",
            Some(*stage),
            None,
            &Trace::begin(Endpoint::Workbench),
        );
        let error = result.unwrap_err();
        assert_eq!(error.status, Status::Incomplete);
        assert_eq!(
            error.detail,
            format!("Device Check stopped at step {}.", stage.number())
        );
        assert_eq!(
            terminal.matches("[y/N]").count(),
            usize::from(stage.number())
        );
        assert_eq!(session.status(*stage), StageStatus::Stopped);
        assert_eq!(session.status(stage.next().unwrap()), StageStatus::NotRun);
        if *stage == Stage::Identification {
            assert_eq!(session.backend().rig.identity_calls(), 0);
            if cfg!(target_os = "linux") {
                assert!(terminal.contains("not detached") && terminal.contains("not sent"));
            }
        }
    }
}

#[test]
fn enter_explicit_no_and_end_of_input_all_decline_the_pending_step() {
    for answers in [b"yes\n\n".as_slice(), b"yes\nno\nyes\n", b"yes\n"] {
        let (result, terminal, session) =
            replay(answers, None, None, &Trace::begin(Endpoint::Workbench));
        let error = result.unwrap_err();
        assert_eq!(error.status, Status::Refused);
        assert_eq!(error.detail, "Device Check stopped at step 2.");
        assert_eq!(terminal.matches("[y/N]").count(), 2);
        assert!(terminal.contains("You chose No."));
        assert_eq!(session.backend().rig.identity_calls(), 0);
        assert_eq!(session.backend().rig.calls().settings_reads, 0);
    }
}

#[test]
fn cancellation_after_the_identity_exchange_does_not_offer_or_read_settings() {
    let (result, terminal, session) = replay(
        b"yes\nyes\nyes\n",
        None,
        Some(Stage::Identification),
        &Trace::begin(Endpoint::Workbench),
    );
    let error = result.unwrap_err();
    assert_eq!(error.status, Status::Cancelled);
    assert_eq!(error.detail, "Device Check cancelled.");
    assert_eq!(terminal.matches("[y/N]").count(), 2);
    assert_eq!(session.status(Stage::Identification), StageStatus::Passed);
    assert_eq!(session.backend().rig.calls().settings_reads, 0);
}

#[test]
fn simulated_change_check_compares_the_second_read_after_separate_consent() {
    let trace = Trace::begin(Endpoint::Workbench);
    for (scenario, fourth_answer, expected, reads) in [
        (Scenario::Connected, "yes", "changed from", 2),
        (Scenario::NoChange, "yes", "stayed", 2),
        (Scenario::Connected, "no", "You chose No", 1),
    ] {
        let mut session = ProbeSession::new(SimulatedRig::new(scenario));
        let input = format!("yes\nyes\nyes\n{fourth_answer}\n");
        let mut terminal = Vec::new();
        let result = guide(
            &mut session,
            &trace,
            &mut input.as_bytes(),
            &mut terminal,
            || false,
            |_, _, _, _| Ok(()),
        );
        if reads == 2 {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err().status, Status::Refused);
        }
        assert_eq!(session.backend().calls().settings_reads, reads);
        let terminal = String::from_utf8(terminal).unwrap();
        assert_eq!(terminal.matches("[y/N]").count(), 4);
        assert!(terminal.contains(expected), "{terminal}");
        assert!(
            terminal.contains("Read the later synthetic settings"),
            "{terminal}"
        );
        assert!(session.sanitized_report().contains("mode=simulation"));
    }
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
))]
#[test]
fn guided_check_offers_each_family_only_after_its_verified_stage() {
    for (refuse, expected) in [
        (
            None,
            vec![
                super::super::DeviceFamily::VariaxWorkbench,
                super::super::DeviceFamily::PodXt,
            ],
        ),
        (Some(Stage::Identification), vec![]),
        (
            Some(Stage::SettingsRead),
            vec![super::super::DeviceFamily::VariaxWorkbench],
        ),
    ] {
        let mut session = ProbeSession::new(FakeRig {
            rig: SimulatedRig::new(Scenario::Connected),
            refuse,
            cancelled: None,
            stop: Default::default(),
        });
        let trace = Trace::begin(Endpoint::Workbench);
        let mut offered = Vec::new();
        let result = guide(
            &mut session,
            &trace,
            &mut b"yes\nyes\nyes\n".as_slice(),
            &mut Vec::new(),
            || false,
            |rig, stage, _, _| {
                if let Some(family) = verified_family(stage, false, false) {
                    assert_eq!(rig.rig.calls().identity_requests, 1);
                    offered.push(family);
                }
                Ok(())
            },
        );
        assert_eq!(result.is_ok(), refuse.is_none());
        assert_eq!(offered, expected);
    }
    assert!(verified_family(Stage::SettingsRead, true, false).is_none());
    assert!(verified_family(Stage::Identification, false, true).is_none());
    assert_eq!(
        verified_family(Stage::SettingsRead, false, true),
        Some(super::super::DeviceFamily::PodXt)
    );
}
