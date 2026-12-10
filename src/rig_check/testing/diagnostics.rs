use super::Script;
use crate::rig_check::catalogue::{RIG_GUARD, StepId};
use crate::rig_check::port::{PracticePort, RigPort, checked_variax_release};
use crate::rig_check::practice::{Faults, SimRig};
use crate::rig_check::record::{RunRecord, with_test_utc};
use crate::rig_check::report::render_plain;
use crate::rig_check::runner::{Decision, NoReport, Runner};
use crate::rig_check::steps::RunData;
use crate::session_log::{SessionLog, Severity};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc};

mod podxt;

const FIXED_TIME: &str = "2026-11-28 00:00:00 UTC";
const PRIVATE_ANSWER: &str = "scripted";

fn render(mut run: RunRecord) -> String {
    // The fixture fixes UTC before the run, including the backup manifest.
    // The report separately measures real step duration with Instant.
    for step in run.steps.iter_mut().chain(&mut run.prior_attempts) {
        if step.duration_ms.is_some() {
            step.duration_ms = Some(0);
        }
    }
    render_plain(&run, FIXED_TIME)
}

fn read_records(folder: &std::path::Path) -> Vec<Value> {
    let path = std::fs::read_dir(folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains(PRIVATE_ANSWER));
    assert!(!text.contains(folder.to_str().unwrap()));
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn compare(faults: Faults, script: impl Fn() -> Script, direct: bool) -> (Vec<Value>, String) {
    compare_prepared(faults, |rig| {
        let port: Box<dyn RigPort> = if direct {
            Box::new(super::direct_usb::Port::with_rig(rig))
        } else {
            Box::new(PracticePort::new(rig))
        };
        (port, script())
    })
}

fn compare_prepared(
    faults: Faults,
    prepare: impl Fn(Rc<RefCell<SimRig>>) -> (Box<dyn RigPort>, Script),
) -> (Vec<Value>, String) {
    compare_logged(Severity::Trace, faults, prepare)
}

fn compare_logged(
    level: Severity,
    faults: Faults,
    prepare: impl Fn(Rc<RefCell<SimRig>>) -> (Box<dyn RigPort>, Script),
) -> (Vec<Value>, String) {
    let folder = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open_lossless_for_test(Some(folder.path().to_owned()), level);
    let execute = |logging| {
        with_test_utc(FIXED_TIME, || {
            let rig = SimRig::shared(faults.clone());
            let (mut port, mut person) = prepare(rig.clone());
            let mut sink = NoReport;
            let runner = Runner::new(port.as_mut(), &mut person, &mut sink, RunData::default());
            let (run, _) = if logging {
                runner.with_log(&log)
            } else {
                runner
            }
            .run();
            let rig = rig.borrow();
            (
                rig.written.clone(),
                rig.wire_writes.clone(),
                rig.clock,
                person.cards,
                person.saves,
                render(run),
            )
        })
    };
    let (plain_io, plain_writes, plain_clock, plain_cards, plain_saves, plain_report) =
        execute(false);
    let (
        observed_io,
        observed_writes,
        observed_clock,
        observed_cards,
        observed_saves,
        observed_report,
    ) = execute(true);
    assert_eq!(observed_io, plain_io);
    assert_eq!(observed_writes, plain_writes);
    assert_eq!(observed_clock, plain_clock);
    assert_eq!(observed_cards, plain_cards);
    assert_eq!(observed_saves, plain_saves);
    assert_eq!(observed_report, plain_report);
    drop(guard);
    (read_records(folder.path()), plain_report)
}

fn event<'a>(records: &'a [Value], name: &str, step: StepId) -> impl Iterator<Item = &'a Value> {
    records.iter().filter(move |row| {
        row["category"] == "rig_check"
            && row["event"] == name
            && row["step"][0] == step.0
            && row["step"][1] == step.1
    })
}

fn transport(records: &[Value], stage: &str, outcome: &str, operation: &Value) -> bool {
    records.iter().any(|row| {
        row["category"] == "transport"
            && &row["operation"] == operation
            && row["observation"]["stage"] == stage
            && row["observation"]["outcome"] == outcome
    })
}

#[test]
fn identity_retry_cancel_and_release_preserve_the_transcript_clock_and_report() {
    let guitar_id = StepId(3, 1);
    let next = StepId(3, 2);
    let (records, _) = compare(
        Faults {
            drop_first_variax_identity_packet: true,
            ..Faults::default()
        },
        || {
            let mut person = Script::run_all();
            // Keep the unrelated PODxt sweep from filling the TRACE queue.
            person.overrides.push((StepId(2, 5), Decision::Skip));
            person.overrides.push((next, Decision::Stop));
            person
        },
        false,
    );
    let stage = event(&records, "admitted", guitar_id).next().unwrap();
    let claim = event(&records, "boundary", guitar_id)
        .find(|row| row["procedure"] == "claim" || row["procedure"] == "reuse_claim")
        .unwrap();
    assert_eq!(claim["parent_operation"], stage["operation"]);
    assert_eq!(claim["route"], "relayed_usb");
    let operations = event(&records, "boundary", guitar_id)
        .filter(|row| row["procedure"] == "variax")
        .collect::<Vec<_>>();
    assert!(
        operations
            .iter()
            .all(|row| row["parent_operation"] == stage["operation"])
    );
    assert!(
        operations
            .iter()
            .any(|row| transport(&records, "Send", "Sent", &row["operation"]))
    );
    assert!(operations.iter().any(|row| transport(
        &records,
        "WaitForReply",
        "Reply",
        &row["operation"]
    )));
    assert!(records.iter().any(|row| {
        row["observation"]["variax"]["retry"] == true
            && operations
                .iter()
                .any(|operation| operation["operation"] == row["operation"])
    }));
    assert!(
        records
            .iter()
            .any(|row| row["observation"]["variax"].is_object())
    );
    let cancel = event(&records, "cancelled", next).next().unwrap();
    let choice = event(&records, "decision", next).next().unwrap();
    assert_eq!(cancel["operation"], choice["operation"]);
    assert_eq!(choice["choice"], "stop");

    let guard = event(&records, "admitted", RIG_GUARD).next().unwrap();
    let release = event(&records, "boundary", RIG_GUARD)
        .find(|row| row["procedure"] == "release")
        .unwrap();
    assert_eq!(release["parent_operation"], guard["operation"]);
    assert!(transport(
        &records,
        "Release",
        "Succeeded",
        &release["operation"]
    ));
}

#[test]
fn direct_usb_silence_records_timeout_and_preserves_the_run() {
    let guitar_id = StepId(3, 1);
    let (records, _) = compare(
        Faults {
            variax_silent: true,
            ..Faults::default()
        },
        || {
            let mut person = Script::run_all();
            person.overrides.push((StepId(2, 5), Decision::Skip));
            person
        },
        true,
    );
    let claim = event(&records, "boundary", guitar_id)
        .find(|row| row["procedure"] == "claim")
        .unwrap();
    assert_eq!(claim["route"], "direct_usb");
    assert!(transport(
        &records,
        "Open",
        "Succeeded",
        &claim["operation"]
    ));
    assert!(
        event(&records, "boundary", guitar_id)
            .filter(|row| row["procedure"] == "variax")
            .any(|row| transport(&records, "WaitForReply", "Timeout", &row["operation"]))
    );
}

#[test]
fn full_run_with_listening_and_saves_has_the_same_report_and_device_actions() {
    let (records, report) = compare(Faults::default(), Script::run_all, false);
    assert!(
        report.contains(PRIVATE_ANSWER),
        "fixture must include a listening note"
    );
    assert!(
        report.contains("Type STORE VARIAX"),
        "fixture must include a typed save answer"
    );
    for (prompt, choice) in [
        ("start", "accept"),
        ("stage", "run"),
        ("result", "continue"),
        ("listen", "yes"),
        ("save", "accept"),
        ("guided_ready", "run"),
    ] {
        assert!(
            records.iter().any(|row| {
                row["event"] == "decision"
                    && row["prompt"] == prompt
                    && row["choice"] == choice
                    && row["severity"] == "INFO"
            }),
            "{prompt}/{choice}"
        );
    }
}

#[test]
fn warn_profile_keeps_failed_checked_release_and_filters_ui_choices() {
    let folder = tempfile::tempdir().unwrap();
    let (log, guard) = SessionLog::open(Some(folder.path().to_owned()), Severity::Warn);
    let op = crate::session_log::Operation::with_log(&log, crate::session_log::Endpoint::RigCheck);
    {
        use crate::rig_check::diagnostics::{self, Choice, Phase, Prompt};
        let _scope = diagnostics::enter(op, Phase::Cleanup, Some(RIG_GUARD));
        diagnostics::decision(Prompt::Stage, Choice::Run);
        let rig = SimRig::shared(Faults {
            driver_not_returned: true,
            ..Faults::default()
        });
        let mut port = PracticePort::new(rig);
        port.variax(RIG_GUARD).unwrap();
        assert!(checked_variax_release(&mut port).is_err());
    }
    drop(guard);
    let records = read_records(folder.path());
    let failure = records
        .iter()
        .find(|row| row["observation"]["stage"] == "Release")
        .unwrap();
    assert_eq!(failure["observation"]["outcome"], "Failed");
    assert!(records.iter().all(|row| row["event"] != "decision"));
}

#[test]
fn trace_saturation_keeps_scripted_rig_check_milestones() {
    use crate::rig_check::diagnostics::{self, Choice, Phase, Prompt};
    use crate::session_log::{Endpoint, Operation};
    use line6_devices::session::{Observation, Outcome, RouteClass, Stage};

    let folder = tempfile::tempdir().unwrap();
    let identity = StepId(3, 1);
    let sweep = StepId(3, 4);
    let skipped = StepId(3, 5);
    let stop = StepId(6, 1);
    let additional_choices = [
        (Prompt::Start, Choice::Accept, "start", "accept"),
        (Prompt::Evidence, Choice::Decline, "evidence", "decline"),
        (Prompt::Resume, Choice::Accept, "resume", "accept"),
        (Prompt::Save, Choice::Mismatch, "save", "mismatch"),
        (Prompt::Listen, Choice::NotSure, "listen", "not_sure"),
        (Prompt::GuidedReady, Choice::Run, "guided_ready", "run"),
        (
            Prompt::GuidedAdvance,
            Choice::Extend,
            "guided_advance",
            "extend",
        ),
        (
            Prompt::GuidedRetry,
            Choice::Repeat,
            "guided_retry",
            "repeat",
        ),
        (
            Prompt::CableConnected,
            Choice::Decline,
            "cable_connected",
            "decline",
        ),
    ];
    SessionLog::capture_with_paused_writer(folder.path(), |log| {
        let filler = Operation::with_log(log, Endpoint::RigCheck);
        let mut person = Script::run_all();
        person.on_card = Some(Box::new(move |step| {
            if step == identity {
                for _ in 0..1024 {
                    filler.transport(Observation {
                        stage: Stage::Poll,
                        request: None,
                        outcome: Outcome::NoPacket,
                        duration: None,
                        route: RouteClass::Unspecified,
                        request_kind: None,
                        send_size: None,
                        received_bytes: None,
                        reply_kind: None,
                        sequence: None,
                    });
                }
            }
        }));
        person
            .overrides
            .extend([(skipped, Decision::Skip), (stop, Decision::Stop)]);
        let rig = SimRig::shared(Faults {
            drop_first_variax_identity_packet: true,
            ..Faults::default()
        });
        let mut port = PracticePort::new(rig);
        let (run, _) = Runner::new(&mut port, &mut person, &mut NoReport, RunData::default())
            .with_log(log)
            .run();
        assert!(run.step(sweep).outcome.passed());
        assert_eq!(run.stopped_at, Some(stop));
        assert!(run.step(RIG_GUARD).outcome.passed());

        // The real run reaches only the early cards. Exercise the other
        // prompt records while the same queue still has no room for TRACE.
        let scope = Operation::with_log(log, Endpoint::RigCheck);
        let _scope = diagnostics::enter(scope, Phase::Run, None);
        for (prompt, choice, _, _) in additional_choices {
            diagnostics::decision(prompt, choice);
        }
        diagnostics::decision(Prompt::History, Choice::Back);
    });

    let records = read_records(folder.path());
    let counts = &records
        .iter()
        .find(|row| row["category"] == "queue_overflow")
        .expect("the paused writer must cause a real queue overflow")["dropped_by_severity"];
    assert!(counts["trace"].as_u64().unwrap() > 0);
    for severity in ["info", "warn", "error", "critical"] {
        assert_eq!(counts[severity], 0);
    }

    for (_, _, prompt, choice) in additional_choices {
        assert!(
            records.iter().any(|row| {
                row["event"] == "decision"
                    && row["prompt"] == prompt
                    && row["choice"] == choice
                    && row["severity"] == "INFO"
                    && row["step"].is_null()
            }),
            "missing protected {prompt}/{choice}"
        );
    }
    assert!(
        !records
            .iter()
            .any(|row| row["event"] == "decision" && row["prompt"] == "history")
    );

    let milestone = |name, step| {
        let row = event(&records, name, step).next().unwrap();
        assert!(matches!(
            row["severity"].as_str(),
            Some("INFO" | "WARN" | "ERROR")
        ));
        row
    };
    for (step, prompt, choice) in [
        (identity, "stage", "run"),
        (identity, "result", "continue"),
        (skipped, "stage", "skip"),
        (stop, "stage", "stop"),
        (RIG_GUARD, "stage", "run"),
    ] {
        let decision = event(&records, "decision", step)
            .find(|row| row["prompt"] == prompt && row["choice"] == choice)
            .unwrap_or_else(|| panic!("missing protected {step} {prompt}/{choice}"));
        assert_eq!(decision["severity"], "INFO");
    }
    let identity_stage = milestone("admitted", identity);
    let claim = event(&records, "boundary", identity)
        .find(|row| row["procedure"] == "claim")
        .unwrap();
    assert_eq!(claim["severity"], "INFO");
    assert_eq!(claim["parent_operation"], identity_stage["operation"]);
    assert!(transport(
        &records,
        "Open",
        "Succeeded",
        &claim["operation"]
    ));
    assert_eq!(milestone("completed", identity)["status"], "passed");

    let family = |step, operation, outcome, retry| {
        let stage = milestone("admitted", step);
        assert!(
            records.iter().any(|row| {
                row["category"] == "transport"
                    && row["observation"]["variax"]["operation"] == operation
                    && row["observation"]["outcome"] == outcome
                    && row["observation"]["variax"]["retry"] == retry
                    && row["parent_operation"] == stage["operation"]
                    && row["severity"] == "INFO"
            }),
            "missing protected {operation} / {outcome}"
        );
    };
    family(identity, "Identity", "Started", true);
    family(sweep, "Preflight", "Succeeded", false);
    family(sweep, "LibrarySweep", "Succeeded", false);
    family(sweep, "PresetReturn", "Succeeded", false);
    assert_eq!(milestone("completed", sweep)["status"], "passed");

    let cancel = milestone("cancelled", stop);
    assert_eq!(
        cancel["operation"],
        milestone("completed", stop)["operation"]
    );
    let guard_stage = milestone("admitted", RIG_GUARD);
    let release = event(&records, "boundary", RIG_GUARD)
        .find(|row| row["procedure"] == "release")
        .unwrap();
    assert_eq!(release["severity"], "INFO");
    assert_eq!(release["parent_operation"], guard_stage["operation"]);
    assert!(transport(
        &records,
        "Release",
        "Succeeded",
        &release["operation"]
    ));
}

#[test]
fn direct_usb_inventory_records_route_without_claiming_or_sending() {
    let (records, _) = compare(
        Faults::default(),
        || {
            let mut person = Script::run_all();
            person.overrides.push((StepId(0, 3), Decision::Stop));
            person
        },
        true,
    );
    let stage = event(&records, "admitted", StepId(0, 2)).next().unwrap();
    let inventory = event(&records, "boundary", StepId(0, 2))
        .find(|row| row["procedure"] == "inventory")
        .unwrap();
    assert_eq!(inventory["route"], "direct_usb");
    assert_eq!(inventory["parent_operation"], stage["operation"]);
    assert!(!records.iter().any(|row| row["category"] == "transport"
        && row["observation"]["stage"].as_str() == Some("Send")));
}
