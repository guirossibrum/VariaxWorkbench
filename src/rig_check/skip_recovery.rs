//! Admission for an explicit retry of a card Skip in the same Rig Check run.

use super::catalogue::{self, RIG_GUARD, RUN_ORDER, Risk, Step, StepId};
use super::procedures::{self, with_podxt, with_variax};
use super::record::{Mode, Outcome, RunRecord, StepRecord};
use super::runner::Ctx;
use super::steps::RunData;
use line6_devices::family::{podxt, variax};
use line6_devices::identity::Identity;

#[derive(Clone, Debug)]
pub struct RecoveryOffer {
    pub id: StepId,
    pub refusal: Option<String>,
}

pub(super) fn earlier_than(id: StepId, current: StepId) -> bool {
    RUN_ORDER
        .iter()
        .take_while(|&&step| step != current)
        .any(|&step| step == id)
}

fn executed(record: &StepRecord) -> bool {
    record.started.is_some()
        || record.attempt.is_some()
        || record.duration_ms.is_some()
        || record.message_count() != 0
        || record.save_phase.is_some()
}

#[derive(Clone, Copy)]
enum Preflight {
    Computer,
    PodxtIdentity,
    PodxtTone,
    VariaxIdentity,
    Attachment,
}

fn preflight(id: StepId) -> Option<Preflight> {
    // A catalogue Read label also covers procedures that select a preset,
    // restore an edit buffer, or run a special notice. Each admitted procedure
    // must have a current-state check appropriate to its actual effects.
    match (id.0, id.1) {
        (0, 1..=3) | (2, 7) | (8, 1) => Some(Preflight::Computer),
        (1, 1) | (2, 1) => Some(Preflight::Attachment),
        (1, 2) | (2, 2 | 3) | (3, 1) | (7, 4) => Some(Preflight::PodxtIdentity),
        (2, 5 | 6) | (4, 8) => Some(Preflight::PodxtTone),
        (3, 2 | 3) | (7, 2) => Some(Preflight::VariaxIdentity),
        _ => None,
    }
}

pub(super) fn eligible(
    run: &RunRecord,
    data: &RunData,
    id: StepId,
    current: StepId,
) -> Result<&'static Step, String> {
    let step = catalogue::step(id).ok_or("This check is outside the catalogue.")?;
    if run.finished || run.stopped_at.is_some() || !earlier_than(id, current) {
        return Err("Recovery requires an earlier check in an active run.".into());
    }
    let original = run.step(id);
    if original.outcome != Outcome::SkippedByPerson || original.reused {
        return Err("Only a check you skipped on its card can be recovered.".into());
    }
    if executed(original)
        || run.prior_attempts.iter().any(|rec| {
            rec.id == id && executed(rec) && (!rec.recovered_skip || rec.started.is_some())
        })
    {
        return Err("This check had already started.".into());
    }
    if !original.skipped_on_card {
        return Err("Only a check you skipped on its card can be recovered.".into());
    }
    if step.risk == Risk::Save {
        return Err("This check writes a stored preset.".into());
    }
    if id == RIG_GUARD {
        return Err("The rig guard runs at the end of the run.".into());
    }

    let history = || run.steps.iter().chain(&run.prior_attempts);
    if data.store_state_unknown
        || history().any(|rec| {
            catalogue::step(rec.id).is_some_and(|s| s.risk == Risk::Save)
                && executed(rec)
                && !rec.outcome.passed()
                && !rec.can_retry_save_preflight()
        })
    {
        return Err("A store outcome is unknown. Further recovery checks are stopped.".into());
    }
    if history().any(|rec| {
        (catalogue::step(rec.id).is_some_and(Step::automated_live)
            || matches!(
                rec.id,
                StepId(1, 2) | StepId(3, 4 | 5) | StepId(6, 1) | StepId(7, 1 | 3)
            ))
            && executed(rec)
            && !rec.outcome.passed()
    }) {
        return Err(
            "An earlier check did not verify return or release. Further recovery checks are stopped.".into(),
        );
    }

    let proof = preflight(id)
        .ok_or("The current prerequisites and safe return cannot be verified for this check.")?;
    if !matches!(proof, Preflight::Computer) && data.podxt_reply_quarantine.is_some() {
        return Err("A reply may still be outstanding on the PODxt Live connection.".into());
    }

    // Recovery must not silently redefine a snapshot used by an executed
    // later check. A live action must still be in its original device order.
    let last_device_step =
        matches!(id, StepId(2, 1 | 2) | StepId(3, 1..=3)) || step.automated_live();
    if !step.allowed_after_failure()
        && (data.read_only || history().any(|rec| matches!(rec.outcome, Outcome::Failed(_))))
    {
        return Err("The run is read-only after a safety failure.".into());
    }
    if last_device_step
        && history().any(|rec| {
            earlier_than(id, rec.id)
                && catalogue::step(rec.id).is_some_and(Step::needs_device_approval)
                && executed(rec)
        })
    {
        return Err("A later device check already ran. The original order or starting state cannot be verified.".into());
    }

    if !matches!(proof, Preflight::Computer) && data.usb.is_none() {
        return Err("Step 0.2 must record the PODxt Live USB attachment.".into());
    }
    if id == StepId(0, 2) || run.mode == Mode::Real && !matches!(proof, Preflight::Computer) {
        crate::hardware_gates::run_if_unlocked(
            crate::hardware_gates::Gate::OsDiscovery,
            || Ok(()),
        )?;
    }
    if !matches!(proof, Preflight::Computer | Preflight::Attachment) {
        if data.podxt_identity.is_none() || data.podxt_verified != Some(true) {
            return Err("Step 2.1 must identify a verified PODxt Live for recovery.".into());
        }
        if run.mode == Mode::Real {
            super::approvals::real_device_check(StepId(2, 1))?;
        }
    }
    if matches!(proof, Preflight::VariaxIdentity) {
        if data.variax_identity.is_none() || data.variax_verified != Some(true) {
            return Err("Step 3.1 must identify a verified Variax for recovery.".into());
        }
        if run.mode == Mode::Real {
            super::approvals::real_device_check(StepId(3, 1))?;
        }
    }
    if matches!(proof, Preflight::PodxtTone) {
        if data.start_tone.is_none() || data.start_channel.is_none() {
            return Err("Step 2.2 must record the starting PODxt Live channel and tone.".into());
        }
        if run.mode == Mode::Real {
            super::approvals::real_device_check(StepId(2, 2))?;
        }
    }
    Ok(step)
}

fn verify_podxt(ctx: &mut Ctx<'_>) -> Result<(), String> {
    let identity = with_podxt(ctx, procedures::PODXT_IDENTITY, |session| {
        podxt::identify_podxt_live(session)
    })?;
    if Identity::parse(&identity).as_ref() != ctx.data.podxt_identity.as_ref() {
        return Err("The PODxt Live identity changed since step 2.1. Start a new run.".into());
    }
    Ok(())
}

pub(super) fn verify(ctx: &mut Ctx<'_>) -> Result<(), String> {
    let proof = preflight(ctx.step()).expect("admitted recovery check has a preflight");
    if ctx.op.stop_requested() {
        return Err("You stopped the recovery before running the check.".into());
    }
    if !matches!(proof, Preflight::Computer) {
        ctx.port
            .verify_recovery_attachment(ctx.data.usb.as_ref().expect("admitted attachment"))?;
    }
    match proof {
        Preflight::Computer | Preflight::Attachment => {}
        Preflight::PodxtIdentity => verify_podxt(ctx)?,
        Preflight::PodxtTone => {
            let tuner = ctx.step() == StepId(4, 8);
            let (tone, channel) = super::podxt_reads::with_current_tone(
                ctx,
                procedures::PODXT_CHANNEL,
                |session, tone| {
                    if tuner && podxt::read_global(session, podxt::Global::TunerMode)? != Some(0) {
                        return Err("The PODxt Live tuner could not be verified off.".into());
                    }
                    Ok((tone, podxt::playing_channel(session)?))
                },
            )?;
            let start = ctx
                .data
                .start_tone
                .as_ref()
                .expect("admitted starting tone");
            if Some(channel) != ctx.data.start_channel
                || !ctx.data.same_starting_pod_tone(start, &tone)
            {
                return Err(
                    "The PODxt Live channel or playing tone changed since step 2.2.".into(),
                );
            }
        }
        Preflight::VariaxIdentity => {
            verify_podxt(ctx)?;
            let identity = with_variax(ctx, procedures::VARIAX_IDENTITY, |session, _| {
                Ok(variax::procedures::identify_reported(session)?.identity)
            })?;
            procedures::check_variax_identity(&identity, ctx.mode)?;
            if Some(&identity) != ctx.data.variax_identity.as_ref() {
                return Err("The Variax identity changed since step 3.1. Start a new run.".into());
            }
        }
    }
    if ctx.op.stop_requested() {
        return Err("You stopped the recovery before running the check.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig_check::{
        cli::Terminal,
        port::PracticePort,
        practice::{Faults, SimRig},
        redact::Redactor,
        report::{ReportFile, json_block},
        runner::{ReportSink, Runner},
    };
    use crate::session_log::{SessionLog, Severity};
    use line6_devices::family::podxt::{BankKind, Location, PodxtRequest};
    use line6_devices::session::Request;
    use serde_json::{Value, json};
    use std::{
        cell::RefCell,
        io::{self, BufRead, Read},
        rc::Rc,
    };

    const STORED: StepId = StepId(2, 3);
    const BACKUP: StepId = StepId(2, 5);
    const BEFORE_SKIP: &str = "a\nrun\nc\nrun\nc\n\nrun\nc\nrun\nc\nrun\nc\nrun\nc\n";
    const RECOVER: &str = "b\nrun skipped\no\nr\n";

    struct Input<'a> {
        bytes: &'a [u8],
        before_run: Option<Box<dyn FnOnce() + 'a>>,
    }

    impl Read for Input<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.bytes.read(buf)
        }
    }

    impl BufRead for Input<'_> {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            self.bytes.fill_buf()
        }
        fn consume(&mut self, amount: usize) {
            self.bytes.consume(amount);
        }
        fn read_line(&mut self, line: &mut String) -> io::Result<usize> {
            let read = self.bytes.read_line(line)?;
            if line.trim() == "r"
                && let Some(hook) = self.before_run.take()
            {
                hook();
            }
            Ok(read)
        }
    }

    struct Sink<'a> {
        file: ReportFile,
        rig: &'a Rc<RefCell<SimRig>>,
        fail_checkpoint: bool,
        before_attempt: Option<usize>,
    }

    impl ReportSink for Sink<'_> {
        fn update(&mut self, run: &RunRecord) -> Result<(), String> {
            if run.current == Some(STORED) {
                self.before_attempt = Some(self.rig.borrow().wire_writes.len());
                if self.fail_checkpoint {
                    return Err("injected checkpoint error".into());
                }
            }
            self.file.update(run)
        }
    }

    struct PracticeRun {
        run: RunRecord,
        output: String,
        report: String,
        wire: Vec<Vec<u8>>,
        before_attempt: Option<usize>,
        log: Vec<Value>,
    }

    fn practice(
        suffix: &str,
        mutate: impl FnOnce(&mut SimRig),
        fail_checkpoint: bool,
    ) -> PracticeRun {
        let folder = tempfile::tempdir().unwrap();
        let (log, log_guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().join("logs")), Severity::Info);
        let rig = SimRig::shared(Faults::default());
        let input = format!("{BEFORE_SKIP}\n{suffix}");
        let mut terminal = Terminal::new(
            Input {
                bytes: input.as_bytes(),
                before_run: Some(Box::new(|| mutate(&mut rig.borrow_mut()))),
            },
            Vec::new(),
        );
        let mut sink = Sink {
            file: ReportFile::create(folder.path(), Redactor::default()).unwrap(),
            rig: &rig,
            fail_checkpoint,
            before_attempt: None,
        };
        let (run, _) = Runner::new(
            &mut PracticePort::new(rig.clone()),
            &mut terminal,
            &mut sink,
            RunData::default(),
        )
        .with_log(&log)
        .run();
        let output = String::from_utf8(terminal.into_output()).unwrap();
        let report = std::fs::read_to_string(&sink.file.path).unwrap();
        let wire = rig
            .borrow()
            .wire_writes
            .iter()
            .map(|(_, _, msg)| msg.clone())
            .collect();
        drop(log_guard);
        let log = std::fs::read_to_string(log.status().path.unwrap())
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        PracticeRun {
            run,
            output,
            report,
            wire,
            before_attempt: sink.before_attempt,
            log,
        }
    }

    #[test]
    fn back_return_and_default_choices_do_not_reach_the_simulated_rig() {
        let plain = practice("q\n\n", |_| {}, false);
        let review = practice(
            "b\nc\nb\nrun skipped\n\nc\nb\nrun skipped\no\n\nq\n\n",
            |_| {},
            false,
        );
        assert_eq!(plain.wire, review.wire);
        assert_eq!(review.run.step(STORED).outcome, Outcome::SkippedByPerson);
        assert!(review.run.prior_attempts.is_empty());
        assert!(review.before_attempt.is_none());
        assert!(
            review
                .output
                .contains("Reviewing step 2.3 · current step 2.5")
        );
        assert!(
            review
                .log
                .iter()
                .filter(|r| r["control"] == "run_skipped_check")
                .count()
                == 0
        );
    }

    #[test]
    fn explicit_recovery_keeps_skip_and_result_and_returns_to_the_same_backup_card() {
        let plain = practice("q\n\n", |_| {}, false);
        let recovered = practice(&format!("{RECOVER}c\nq\n\n"), |_| {}, false);
        assert_eq!(recovered.before_attempt, Some(plain.wire.len()));
        let location = Location::new(BankKind::Tones, 0).unwrap();
        assert_eq!(
            &recovered.wire[plain.wire.len()..],
            &[
                vec![0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7],
                PodxtRequest::Stored(location).bytes()
            ],
        );
        assert!(recovered.run.step(STORED).outcome.passed());
        assert!(recovered.run.step(BACKUP).started.is_none());
        assert_eq!(recovered.run.stopped_at, Some(BACKUP));
        let report: Value = serde_json::from_str(json_block(&recovered.report).unwrap()).unwrap();
        assert_eq!(report["prior_attempts"][0]["id"], "2.3");
        assert_eq!(report["prior_attempts"][0]["outcome"], "skipped");
        assert_eq!(report["prior_attempts"][0]["started"], Value::Null);
        assert!(recovered.report.contains("You skipped this check earlier."));
        let result = recovered
            .output
            .find("You skipped this check earlier.")
            .unwrap();
        assert!(recovered.output[result..].contains("PODxt Live full library backup"));
        let actions: Vec<_> = recovered
            .log
            .iter()
            .filter(|r| r["control"] == "run_skipped_check")
            .collect();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0]["disposition"], "accepted");
        assert_eq!(actions[1]["disposition"], "applied");
        assert_eq!(actions[0]["operation"], actions[1]["operation"]);
        assert_eq!(actions[1]["step"], json!([2, 3]));
        assert_eq!(actions[1]["phase"], "skip_recovery");

        let then_backup = practice(&format!("{RECOVER}c\nrun\nc\nq\n\n"), |_| {}, false);
        assert!(then_backup.run.step(BACKUP).outcome.passed());
        assert!(
            then_backup
                .run
                .step(BACKUP)
                .evidence
                .iter()
                .any(|line| line.contains("matches the backup byte for byte"))
        );
    }

    #[test]
    fn recovery_from_a_pending_result_returns_without_replaying_that_result() {
        let plain = practice("run\nc\nq\n\n", |_| {}, false);
        let recovered = practice(&format!("run\n{RECOVER}c\nc\nq\n\n"), |_| {}, false);
        assert_eq!(recovered.before_attempt, Some(plain.wire.len()));
        assert_eq!(recovered.wire.len(), plain.wire.len() + 2);
        assert_eq!(recovered.run.step(BACKUP).attempt, Some(1));
        assert!(
            recovered
                .run
                .step(STORED)
                .evidence
                .iter()
                .any(|line| line.contains("matches the backup byte for byte"))
        );
        let outcome = recovered
            .output
            .find("You skipped this check earlier.")
            .unwrap();
        assert!(
            recovered.output[outcome..].contains("--- 2.5 PODxt Live full library backup — PASSED")
        );
        assert_eq!(recovered.run.stopped_at, Some(StepId(2, 6)));
    }

    #[test]
    fn changed_attachment_or_checkpoint_failure_refuses_before_execution() {
        let plain = practice("q\n\n", |_| {}, false);
        for fail_checkpoint in [false, true] {
            let refused = practice(
                &format!("{RECOVER}q\n\n"),
                |rig| rig.faults.podxt_absent = !fail_checkpoint,
                fail_checkpoint,
            );
            assert_eq!(refused.wire, plain.wire);
            assert_eq!(refused.run.step(STORED).outcome, Outcome::SkippedByPerson);
            let refusal = refused.run.prior_attempts.last().unwrap();
            assert!(refusal.started.is_none());
            let expected = if fail_checkpoint {
                "checkpoint could not be saved"
            } else {
                "USB attachment changed"
            };
            assert!(refusal.outcome.reason().unwrap().contains(expected));
            assert!(refused.output.contains(expected));
            assert!(refused.report.contains(expected));
            let control = refused
                .log
                .iter()
                .find(|r| r["control"] == "run_skipped_check" && r["disposition"] == "blocked")
                .unwrap();
            assert_eq!(control["step"], json!([2, 3]));
            assert!(
                !refused
                    .log
                    .iter()
                    .any(|r| r["phase"] == "skip_recovery" && r["event"] == "admitted")
            );
        }
    }

    #[test]
    fn changed_firmware_only_sends_the_identity_preflight() {
        let plain = practice("q\n\n", |_| {}, false);
        let refused = practice(
            &format!("{RECOVER}q\n\n"),
            |rig| rig.podxt.firmware = [0, 2, 0, 7],
            false,
        );
        assert_eq!(
            &refused.wire[plain.wire.len()..],
            &[vec![0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7]]
        );
        assert_eq!(refused.run.step(STORED).outcome, Outcome::SkippedByPerson);
        assert!(refused.run.prior_attempts[0].started.is_none());
        assert!(refused.output.contains("firmware") || refused.output.contains("identity changed"));
    }

    #[test]
    fn failed_recovered_read_preserves_both_outcomes() {
        let recovered = practice(
            &format!("{RECOVER}c\n\n\nq\n\n"),
            |rig| rig.drop_next_stored_tone = true,
            false,
        );
        assert!(matches!(
            recovered.run.step(STORED).outcome,
            Outcome::Failed(_)
        ));
        assert!(recovered.run.step(STORED).started.is_some());
        assert_eq!(
            recovered.run.prior_attempts[0].outcome,
            Outcome::SkippedByPerson
        );
        assert!(
            recovered
                .log
                .iter()
                .any(|r| r["control"] == "run_skipped_check" && r["disposition"] == "failed")
        );
    }
}
