//! Terminal front end. Every answer defaults to "do not run".

use super::catalogue::{RIG_GUARD, SaveNotice, Step, StepId, accepted_start_notice};
use super::diagnostics::{self, Active, Choice, Control, Prompt, PromptInterruption};
use super::history::{self, Review};
use super::record::{Mode, StepRecord, plain_result};
use super::resume::BlockedResume;
use super::runner::{
    Answer, Decision, Operator, Progress, PromptChoice, Question, ResultDecision, Retry,
};
use super::skip_recovery::RecoveryOffer;
use super::{port::RigPort, redact::Redactor, report::ReportFile, resume, steps::RunData};
use crate::session_log::Disposition;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub struct Terminal<R, W> {
    input: R,
    output: W,
    output_error: Option<io::Error>,
    results: Vec<StepRecord>,
    mode: Mode,
    recovery_offers: Vec<RecoveryOffer>,
    start_accepted: Option<&'static str>,
    keyboard: Option<Rc<Receiver<io::Result<String>>>>,
    active_stop: bool,
    pending_lines: Rc<RefCell<VecDeque<String>>>,
    prompt_interrupted: bool,
    stop: Rc<Cell<bool>>,
}

impl<R: BufRead, W: Write> Terminal<R, W> {
    pub fn new(input: R, output: W) -> Self {
        Self {
            input,
            output,
            output_error: None,
            results: Vec::new(),
            mode: Mode::Practice,
            recovery_offers: Vec::new(),
            start_accepted: None,
            keyboard: None,
            active_stop: false,
            pending_lines: Rc::default(),
            prompt_interrupted: false,
            stop: Rc::new(Cell::new(false)),
        }
    }

    fn say(&mut self, text: &str) {
        if self.output_error.is_none() {
            self.output_error = writeln!(self.output, "{text}")
                .and_then(|()| self.output.flush())
                .err();
        }
    }

    pub fn take_output_error(&mut self) -> Option<io::Error> {
        self.output_error.take()
    }

    fn response(&mut self, prompt: Prompt) -> Option<String> {
        self.prompt_response(prompt)
            .map(|text| text.trim().to_owned())
    }

    fn prompt_response(&mut self, prompt: Prompt) -> Option<String> {
        self.prompt_interrupted = false;
        match self.raw_response() {
            Ok(text) => Some(text),
            Err(reason) => {
                self.prompt_interrupted = true;
                diagnostics::interrupted(prompt, reason);
                None
            }
        }
    }

    pub fn save_report_copy(&mut self, report: &str) {
        self.copy_report(report, Active::local_operation().as_ref());
    }

    fn copy_report(&mut self, report: &str, log: Option<&Active>) {
        let log = log.map(Active::child);
        if let Some(log) = &log {
            log.control(Control::SaveReport, Disposition::Accepted);
        }
        let target = match self.read_report_copy_path() {
            Ok(target) => target,
            Err(reason) => {
                if let Some(log) = &log {
                    log.interrupted(Prompt::ReportCopy, reason);
                }
                return;
            }
        };
        let disposition = if target.is_empty() {
            Disposition::Cancelled
        } else {
            match super::report::save_copy(report, std::path::Path::new(&target)) {
                Ok(()) => {
                    self.say(&format!("Saved {target}."));
                    Disposition::Applied
                }
                Err(error) => {
                    self.say(&format!("Not saved: {error}"));
                    Disposition::Failed
                }
            }
        };
        if let Some(log) = &log {
            log.control(Control::SaveReport, disposition);
        }
    }

    pub fn prompt_for_report_copy(&mut self) -> String {
        self.read_report_copy_path().unwrap_or_default()
    }

    fn read_report_copy_path(&mut self) -> Result<String, PromptInterruption> {
        self.say("Save a copy of the report to (file path, Enter to skip):");
        self.raw_response().map(|text| text.trim().to_owned())
    }

    fn raw_response(&mut self) -> Result<String, PromptInterruption> {
        if self.output_error.is_some() {
            return Err(PromptInterruption::TerminalEof);
        }
        if let Some(line) = self.pending_lines.borrow_mut().pop_front() {
            return Ok(line);
        }
        if let Some(keyboard) = &self.keyboard {
            return keyboard
                .recv()
                .map_err(|_| PromptInterruption::TerminalEof)?
                .map_err(|_| PromptInterruption::TerminalInputError);
        }
        let mut text = String::new();
        if self
            .input
            .read_line(&mut text)
            .map_err(|_| PromptInterruption::TerminalInputError)?
            == 0
        {
            return Err(PromptInterruption::TerminalEof);
        }
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        Ok(text)
    }

    /// One trimmed line, with the same safe fallback after an input interruption.
    fn line(&mut self, prompt: Prompt) -> String {
        self.response(prompt).unwrap_or_default()
    }

    fn show_result(&mut self, record: &StepRecord) {
        self.say(&format!(
            "--- {} {} — {}",
            record.id,
            record.title,
            record.outcome.label()
        ));
        for line in record.result_lines() {
            self.say(&format!("    {line}"));
        }
    }

    fn review(&mut self, mut view: Review, current: StepId, mode: Mode) -> Option<StepId> {
        loop {
            let previous = match view {
                Review::Start => {
                    self.say("Start notice (accepted)");
                    if let Some(notice) = self.start_accepted {
                        self.say(notice);
                    }
                    None
                }
                Review::Result(id) => {
                    let Some(record) = self.results.iter().find(|record| record.id == id).cloned()
                    else {
                        break;
                    };
                    self.show_result(&record);
                    history::back(&self.results, Some(id), self.start_accepted.is_some())
                }
            };
            if previous.is_some() {
                self.say("[b] Back   [c] Continue / Return to current step.   Enter = Return");
            } else {
                self.say("[c] Continue / Return to current step.   Enter = Return");
            }
            let eligible = match view {
                Review::Result(id) => self
                    .recovery_offers
                    .iter()
                    .find(|offer| offer.id == id)
                    .map(|offer| (id, offer.refusal.clone())),
                Review::Start => None,
            };
            match &eligible {
                Some((_, Some(reason))) => {
                    self.say(&format!("Run skipped check unavailable. {reason}"))
                }
                Some((id, None)) => {
                    self.say(&format!("Reviewing step {id} · current step {current}"));
                    self.say("[run skipped] Run skipped check");
                }
                None => {}
            }
            let Some(response) = self.response(Prompt::History) else {
                break;
            };
            match response.to_ascii_lowercase().as_str() {
                "b" | "back" => {
                    if let Some(previous) = previous {
                        diagnostics::decision(Prompt::History, Choice::Back);
                        view = previous;
                    }
                }
                "" | "c" | "continue" | "return" => {
                    diagnostics::control(Control::ReturnToCurrentStep, Disposition::Applied);
                    break;
                }
                "run skipped" => {
                    if let Some((id, None)) = eligible {
                        Self::log_open_skipped(id, Disposition::Accepted);
                        self.say(&format!(
                            "Recover step {id}? After the result, Continue returns to step {current}."
                        ));
                        self.say("[o] Open check card   Enter = Keep it skipped");
                        match self
                            .line(Prompt::RecoverSkipped)
                            .to_ascii_lowercase()
                            .as_str()
                        {
                            "o" | "open check card" => {}
                            _ => {
                                Self::log_open_skipped(id, Disposition::Cancelled);
                                continue;
                            }
                        }
                        Self::log_open_skipped(id, Disposition::Applied);
                        let step = super::catalogue::step(id)
                            .expect("recovery offer names a catalogue step");
                        self.say(&card_text(step, mode));
                        let label = if super::catalogue::asks_for_action(id) {
                            "Start"
                        } else {
                            "Run"
                        };
                        self.say(&format!("[r] {label}   Enter = Keep it skipped and return"));
                        if matches!(
                            self.line(Prompt::RecoverSkipped)
                                .to_ascii_lowercase()
                                .as_str(),
                            "r" | "run" | "start"
                        ) {
                            return Some(id);
                        }
                        Self::log_open_skipped(id, Disposition::Cancelled);
                        break;
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn log_open_skipped(id: StepId, disposition: Disposition) {
        if let Some(log) = diagnostics::active() {
            log.control_value(Control::OpenSkippedCheck, disposition, None, None, Some(id));
        }
    }

    pub fn run_checkpointed(
        &mut self,
        port: &mut dyn RigPort,
        out: &Path,
        legacy: Option<PathBuf>,
        plan: Option<resume::Plan>,
    ) -> Result<(), String> {
        let run = self.run_checkpointed_record(port, out, legacy, plan)?;
        if run.start_notice_accepted && run.continuation_pending {
            return Err(plain_result(&run.rig_state));
        }
        Ok(())
    }

    /// Run through the same report, checkpoint and readiness flow as the wizard.
    pub fn run_checkpointed_record(
        &mut self,
        port: &mut dyn RigPort,
        out: &Path,
        legacy: Option<PathBuf>,
        plan: Option<resume::Plan>,
    ) -> Result<super::record::RunRecord, String> {
        if let Some(plan) = &plan {
            self.say(&format!("Source report: {}", plan.source.display()));
            self.say(&format!("Continue at {} · {}", plan.target, plan.rig));
            for note in &plan.notes {
                self.say(note);
            }
        }
        let mut sink = ReportFile::create(out, Redactor::from_environment())?;
        let state = sink.path.with_extension("state");
        let evidence_dir = out.join(format!(
            "{}-evidence",
            sink.path
                .file_stem()
                .expect("generated report name")
                .to_string_lossy()
        ));
        let data = RunData {
            evidence_dir: Some(evidence_dir),
            ..RunData::default()
        };
        let (run, _) = match plan {
            Some(plan) => super::continue_on(port, self, &mut sink, data, state, plan, legacy),
            None => super::run_with_state(port, self, &mut sink, data, state, legacy),
        };
        self.say(&plain_result(&run.rig_state));
        if run.start_notice_accepted && !run.continuation_pending {
            self.say(&format!(
                "Rig Check finished: {} passed, {} failed, {} skipped.",
                run.count("passed"),
                run.count("failed"),
                run.count("skipped")
                    + run.count("skipped_verified_firmware")
                    + run.count("skipped_not_applicable")
                    + run.count("skipped_needs"),
            ));
        }
        if !sink.last.is_empty() {
            self.say(&format!("Working report: {}", sink.path.display()));
        }
        if sink.last.is_empty() {
            return Err(plain_result(&run.rig_state));
        }
        Ok(run)
    }

    pub fn into_output(self) -> W {
        self.output
    }
}

impl<W: Write> Terminal<io::Empty, W> {
    pub fn from_real_stdin(output: W) -> Self {
        let mut terminal = Self::from_stdin(output);
        terminal.active_stop = io::stdin().is_terminal();
        terminal
    }

    /// Read standard input while the main thread waits for device activity.
    pub fn from_stdin(output: W) -> Self {
        let (send, keys) = mpsc::channel();
        std::thread::spawn(move || {
            for input in io::stdin().lock().lines() {
                let failed = input.is_err();
                if send.send(input).is_err() || failed {
                    break;
                }
            }
        });
        let mut term = Self::new(io::empty(), output);
        term.keyboard = Some(Rc::new(keys));
        term
    }
}

pub fn open_real_report(path: &Path) -> Result<resume::Plan, String> {
    let plan = resume::open(path)?;
    if plan.mode != Mode::Real {
        return Err("This command continues Real Rig Check reports only.".into());
    }
    Ok(plan)
}

pub fn card_text(step: &Step, mode: Mode) -> String {
    let needs = if step.needs.is_empty() {
        "nothing".to_string()
    } else {
        step.needs
            .iter()
            .map(StepId::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "\n=== Step {id}: {title} ===\nWhat it does: {does}\nYou do: {you}{starting_buffer}\nSEE:  {see}\nHEAR: {hear}\nRisk: {risk} · Gate: {gates} · Needs: {needs} · Mode: {mode}\nRecords: {evidence}\nEvidence source: {proof}\nFailure rule: {failure}",
        id = step.id,
        title = step.title,
        does = step.does,
        you = step.you_do,
        starting_buffer = step
            .starting_buffer_note()
            .map_or(String::new(), |note| format!("\n{note}")),
        see = step.see.to_uppercase(),
        hear = step.hear.to_uppercase(),
        risk = step.risk.label(),
        gates = step.gate_labels(),
        evidence = step.evidence,
        proof = step.proof,
        failure = step.failure_rule.description(),
        mode = mode.label(),
    )
}

impl<R: BufRead, W: Write> Operator for Terminal<R, W> {
    fn take_prompt_interruption(&mut self) -> bool {
        std::mem::take(&mut self.prompt_interrupted)
    }

    fn accept_start(&mut self, notice: &str) -> bool {
        self.say(notice);
        self.say("\nType accept to start. Anything else quits. [Quit]");
        let prompt = diagnostics::active().map_or(Prompt::Start, |active| active.notice_prompt());
        let accepted = matches!(
            self.line(prompt).to_ascii_lowercase().as_str(),
            "accept" | "a"
        );
        if accepted && let Some(notice) = accepted_start_notice(notice) {
            self.start_accepted = Some(notice);
        }
        accepted
    }

    fn confirm(&mut self, step: &Step, mode: Mode, note: Option<String>) -> Decision {
        match self.card_choice(step, mode, note) {
            PromptChoice::Answer(decision) => decision,
            PromptChoice::RecoverSkipped(_) => Decision::Skip,
        }
    }

    fn recovery_offers(&mut self, offers: Vec<RecoveryOffer>) {
        self.recovery_offers = offers;
    }

    fn recovery_refused(&mut self, id: StepId, reason: &str) {
        self.say(&format!("Step {id} remains skipped. {reason}"));
    }

    fn card_choice(
        &mut self,
        step: &Step,
        mode: Mode,
        note: Option<String>,
    ) -> PromptChoice<Decision> {
        self.stop.set(false);
        self.mode = mode;
        let card = card_text(step, mode);
        let back = history::back(&self.results, None, self.start_accepted.is_some());
        loop {
            self.say(&card);
            if let Some(note) = &note {
                self.say(note);
            }
            let label = if back.is_some() { "[b] Back   " } else { "" };
            let start = if super::catalogue::asks_for_action(step.id) {
                "Start"
            } else {
                "Run"
            };
            self.say(&format!(
                "{label}[r] {start}   [s] Skip   [q] Stop the run.   Enter = Skip (do not run)"
            ));
            match self.line(Prompt::Stage).to_ascii_lowercase().as_str() {
                "r" | "run" | "start" => return PromptChoice::Answer(Decision::Run),
                "q" | "stop" => return PromptChoice::Answer(Decision::Stop),
                "b" | "back" => {
                    if let Some(back) = back {
                        diagnostics::decision(Prompt::History, Choice::Back);
                        if let Some(id) = self.review(back, step.id, mode) {
                            return PromptChoice::RecoverSkipped(id);
                        }
                    }
                }
                _ if mode == Mode::Real && step.id != RIG_GUARD && self.prompt_interrupted => {
                    return PromptChoice::Answer(Decision::Stop);
                }
                _ => return PromptChoice::Answer(Decision::Skip),
            }
        }
    }

    fn confirm_save(&mut self, notice: &SaveNotice) -> Option<String> {
        self.say(&format!("\n!!! {}", notice.text()));
        self.say("Type the confirmation exactly, or press Enter to skip.");
        self.prompt_response(Prompt::Save)
            .filter(|typed| !typed.is_empty())
    }

    fn instruct(&mut self, step: StepId, see: &str, hear: &str) {
        self.say(&format!(
            "\n>>> Step {step}\n>>> SEE:  {}\n>>> HEAR: {}",
            see.to_uppercase(),
            hear.to_uppercase()
        ));
    }

    fn prepare_action(&mut self, step: StepId, see: &str, hear: &str) -> Decision {
        self.say(&format!(
            "Step {step}: get ready.\nSEE: {see}\nHEAR: {hear}"
        ));
        self.say("Enter = OK when ready. [s] Skip   [q] Stop");
        match self.response(Prompt::GuidedReady).as_deref() {
            None | Some("q" | "stop") => Decision::Stop,
            Some("" | "ok") => Decision::Run,
            _ => Decision::Skip,
        }
    }

    fn watch_action(
        &mut self,
        _: StepId,
        what: &str,
        clock: std::sync::Arc<super::guided::ActionClock>,
    ) -> Box<dyn Fn() -> bool> {
        if clock.elapsed() < clock.ready_duration() {
            self.say(&format!(
                "Get ready. Start in {} s. Watching for {what}. Enter = Continue   [+10] More time   [q] Stop",
                super::guided::READY_DELAY.as_secs()
            ));
        }
        let keyboard = self.keyboard.clone();
        let stop = self.stop.clone();
        let pending = self.pending_lines.clone();
        let advanced = Cell::new(false);
        Box::new(move || {
            if advanced.get() || stop.get() {
                return true;
            }
            let Some(keys) = &keyboard else { return false };
            let line = pending.borrow_mut().pop_front();
            match line.map_or_else(|| keys.try_recv(), |line| Ok(Ok(line))) {
                Ok(Ok(line)) => match line.trim().to_ascii_lowercase().as_str() {
                    "" | "c" | "continue" => {
                        advanced.set(true);
                        diagnostics::decision(Prompt::GuidedAdvance, Choice::Continue);
                    }
                    "q" | "stop" => {
                        pending.borrow_mut().clear();
                        stop.set(true);
                        diagnostics::decision(Prompt::Stop, Choice::Stop);
                    }
                    "+10" => {
                        clock.add_ten_seconds();
                        diagnostics::decision(Prompt::GuidedAdvance, Choice::Extend);
                    }
                    _ => {}
                },
                Ok(Err(_)) => {
                    stop.set(true);
                    diagnostics::interrupted(
                        Prompt::GuidedAdvance,
                        PromptInterruption::TerminalInputError,
                    );
                }
                Err(TryRecvError::Disconnected) => {
                    stop.set(true);
                    diagnostics::interrupted(
                        Prompt::GuidedAdvance,
                        PromptInterruption::TerminalEof,
                    );
                }
                Err(TryRecvError::Empty) => {}
            }
            advanced.get() || stop.get()
        })
    }

    fn variax_connected(&mut self) -> bool {
        self.say("No guitar answered. Is a Variax connected by its VDI cable?");
        self.say("[n] No Variax   [t] Try again");
        matches!(
            self.line(Prompt::CableConnected)
                .to_ascii_lowercase()
                .as_str(),
            "t" | "try again"
        )
    }

    fn not_seen(&mut self, step: StepId, what: &str) -> Retry {
        self.say(&format!(
            "Step {step}: {what} [t] Try again  [s] Skip  [q] Stop. Enter = Skip"
        ));
        match self
            .response(Prompt::GuidedRetry)
            .map(|answer| answer.to_ascii_lowercase())
            .as_deref()
        {
            Some("t" | "try" | "try again") => Retry::TryAgain,
            None | Some("q" | "stop") => Retry::Stop,
            _ => Retry::Skip,
        }
    }

    fn ask(&mut self, question: &Question) -> (Answer, String) {
        self.say(&format!("\nStep {}: {}", question.step, question.text));
        for line in &question.verified_by_bytes {
            self.say(&format!("  (verified by byte check: {line})"));
        }
        self.say("[y] Yes  [n] No  [?] Not sure.  Enter = Not sure");
        let answer = match self.line(Prompt::Listen).to_ascii_lowercase().as_str() {
            "y" | "yes" => Answer::Yes,
            "n" | "no" => Answer::No,
            _ => Answer::NotSure,
        };
        self.say("Note (optional, Enter for none):");
        let note = if self.prompt_interrupted {
            String::new()
        } else {
            match self.raw_response() {
                Ok(note) => note.trim().to_owned(),
                Err(reason) => {
                    diagnostics::interrupted(Prompt::ListeningNote, reason);
                    String::new()
                }
            }
        };
        (answer, note)
    }

    fn progress(&mut self, progress: Progress) {
        let action = plain_result(&progress.action);
        if let Some((completed, total, units)) = progress.count {
            self.say(&format!("{completed} of {total} {units} · {action}"));
        } else {
            self.say(&action);
        }
    }

    fn blocked_resume(&mut self, blocked: &BlockedResume, cleanup_error: Option<&str>) {
        self.say(BlockedResume::TITLE);
        for line in blocked.lines() {
            self.say(&line);
        }
        if let Some(error) = cleanup_error {
            self.say(&format!("USB cleanup failed: {error}"));
            self.say(super::resume::VERIFY_USB_CLEANUP);
        }
    }

    fn finished(&mut self, record: &StepRecord) -> ResultDecision {
        match self.result_choice(record) {
            PromptChoice::Answer(decision) => decision,
            PromptChoice::RecoverSkipped(_) => ResultDecision::Continue,
        }
    }

    fn result_choice(&mut self, record: &StepRecord) -> PromptChoice<ResultDecision> {
        self.show_result(record);
        history::record(&mut self.results, record.clone());
        if self.mode == Mode::Real && self.stop.get() {
            return PromptChoice::Answer(ResultDecision::Stop);
        }
        if record.started.is_none() {
            return PromptChoice::Answer(ResultDecision::Continue);
        }
        let look = record.outcome.passed() && record.look.is_some();
        let back = history::back(
            &self.results,
            Some(record.id),
            self.start_accepted.is_some(),
        );
        loop {
            let label = if back.is_some() { "[b] Back   " } else { "" };
            let different = if look { "[d] Different…   " } else { "" };
            let repeat = if record.can_repeat() {
                "[r] Repeat this step   "
            } else {
                ""
            };
            self.say(&format!(
                "{label}[c] Continue   {different}{repeat}[q] Stop.   Enter = Continue"
            ));
            let Some(response) = self.response(Prompt::Result) else {
                return PromptChoice::Answer(ResultDecision::Stop);
            };
            match response.to_ascii_lowercase().as_str() {
                "" | "c" | "continue" => return PromptChoice::Answer(ResultDecision::Continue),
                "q" | "stop" => return PromptChoice::Answer(ResultDecision::Stop),
                "r" | "repeat" | "try again" if record.can_repeat() => {
                    return PromptChoice::Answer(ResultDecision::Repeat);
                }
                "d" | "different" if look => {
                    diagnostics::control(Control::ReportDifference, Disposition::Accepted);
                    self.say("Type exactly what the device shows. Enter alone goes back.");
                    match self.prompt_response(Prompt::Result) {
                        Some(text) if !text.is_empty() => {
                            return PromptChoice::Answer(ResultDecision::Different(text));
                        }
                        response => {
                            if response.is_none() {
                                return PromptChoice::Answer(ResultDecision::Stop);
                            }
                            diagnostics::control(Control::ReportDifference, Disposition::Cancelled);
                        }
                    }
                }
                "b" | "back" => {
                    if let Some(back) = back {
                        diagnostics::decision(Prompt::History, Choice::Back);
                        if let Some(id) = self.review(back, record.id, self.mode) {
                            return PromptChoice::RecoverSkipped(id);
                        }
                        self.show_result(record);
                    }
                }
                _ => {}
            }
        }
    }

    fn reused(&mut self, record: &StepRecord) {
        history::record(&mut self.results, record.clone());
    }

    fn stop_requested(&self) -> bool {
        if self.output_error.is_some() {
            return true;
        }
        if let Some(keys) = &self.keyboard
            && self.active_stop
            && !self.stop.get()
        {
            match keys.try_recv() {
                Ok(Ok(line))
                    if matches!(line.trim().to_ascii_lowercase().as_str(), "q" | "stop") =>
                {
                    self.pending_lines.borrow_mut().clear();
                    self.stop.set(true);
                    diagnostics::decision(Prompt::Stop, Choice::Stop);
                }
                Ok(Ok(line)) => self.pending_lines.borrow_mut().push_back(line),
                Ok(Err(_)) => {
                    self.pending_lines.borrow_mut().clear();
                    self.stop.set(true);
                    diagnostics::interrupted(Prompt::Stop, PromptInterruption::TerminalInputError);
                }
                Err(TryRecvError::Disconnected) => {
                    self.pending_lines.borrow_mut().clear();
                    self.stop.set(true);
                    diagnostics::interrupted(Prompt::Stop, PromptInterruption::TerminalEof);
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        self.stop.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig_check::record::Outcome;

    #[test]
    fn active_stop_discards_buffered_input_before_the_final_guard() {
        let (send, receive) = mpsc::channel();
        let mut terminal = Terminal::new(io::empty(), Vec::new());
        terminal.keyboard = Some(Rc::new(receive));
        terminal.active_stop = true;
        assert!(!terminal.stop_requested());

        send.send(Ok("continue".into())).unwrap();
        assert!(!terminal.stop_requested());
        assert_eq!(terminal.raw_response().ok().as_deref(), Some("continue"));
        send.send(Ok("run".into())).unwrap();
        assert!(!terminal.stop_requested());
        send.send(Ok("stop".into())).unwrap();
        assert!(terminal.stop_requested());
        assert!(terminal.stop_requested());
        assert!(terminal.pending_lines.borrow().is_empty());
    }

    #[test]
    fn report_copy_records_cancel_and_success_without_path_or_contents() {
        use crate::session_log::{SessionLog, Severity};
        use serde_json::Value;

        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
        let active = Active::local(&log);
        let target = folder.path().join("private-copy.txt");
        let input = format!("\n{}\n", target.display());
        let mut terminal = Terminal::new(input.as_bytes(), Vec::new());
        terminal.copy_report("private contents", Some(&active));
        terminal.copy_report("private contents", Some(&active));
        assert_eq!(std::fs::read_to_string(target).unwrap(), "private contents");

        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(!text.contains("private"));
        let rows: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .filter(|row: &Value| row["control"] == "save_report")
            .collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0]["operation"], rows[1]["operation"]);
        assert_eq!(rows[2]["operation"], rows[3]["operation"]);
        assert_eq!(rows[1]["disposition"], "cancelled");
        assert_eq!(rows[3]["disposition"], "applied");
    }

    #[test]
    fn terminal_eof_records_interruption_without_claiming_a_safe_fallback_was_chosen() {
        use crate::rig_check::{
            catalogue::RUN_ORDER,
            port::PracticePort,
            practice::{Faults, SimRig},
            runner::{NoReport, Runner},
            steps::RunData,
        };
        use crate::session_log::{SessionLog, Severity};
        use serde_json::Value;

        for (input, prompt, fallback, expected_decision) in [
            ("", "start", "decline", false),
            ("quit\n", "start", "decline", true),
            ("accept\n", "stage", "skip", false),
            ("accept\n\n", "stage", "skip", true),
            ("accept\nrun\n", "result", "stop", false),
            ("accept\nrun\nstop\n", "result", "stop", true),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let (log, guard) =
                SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Info);
            let rig = SimRig::shared(Faults::default());
            let (run, _) = Runner::new(
                &mut PracticePort::new(rig.clone()),
                &mut Terminal::new(input.as_bytes(), Vec::new()),
                &mut NoReport,
                RunData::default(),
            )
            .with_log(&log)
            .run();
            assert!(rig.borrow().wire_writes.is_empty());
            if prompt == "result" {
                assert_eq!(run.stopped_at, Some(RUN_ORDER[0]));
            } else if prompt == "stage" {
                assert_eq!(run.step(RUN_ORDER[0]).outcome, Outcome::SkippedByPerson);
            } else {
                assert!(!run.start_notice_accepted);
            }
            drop(guard);
            let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
            let first_step = RUN_ORDER[0];
            let rows: Vec<Value> = text
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            let applies = |row: &&Value| {
                row["prompt"] == prompt
                    && (prompt == "start"
                        || row["step"] == serde_json::json!([first_step.0, first_step.1]))
            };
            assert_eq!(
                rows.iter()
                    .filter(applies)
                    .any(|row| row["event"] == "decision" && row["choice"] == fallback),
                expected_decision,
                "{input:?}: {text}",
            );
            assert_eq!(
                rows.iter()
                    .filter(applies)
                    .any(|row| row["event"] == "prompt_interrupted"
                        && row["reason"] == "terminal_eof"),
                !expected_decision,
                "{input:?}: {text}",
            );
        }
    }

    #[test]
    fn different_accepts_exact_display_text_after_d() {
        let mut record = StepRecord::new(StepId(2, 2));
        record.started = Some("practice".into());
        record.outcome = Outcome::Passed;
        record.look_at("Compare the display.", "Practice 5B");
        let mut terminal = Terminal::new(&b"d\n  Other name  \r\n"[..], Vec::new());
        assert_eq!(
            terminal.finished(&record),
            ResultDecision::Different("  Other name  ".into())
        );
        let output = String::from_utf8(terminal.into_output()).unwrap();
        assert!(output.contains("[d] Different…"));
        assert!(output.contains("Type exactly what the device shows."));
    }

    #[test]
    fn repeat_is_available_for_a_read_but_absent_for_a_save() {
        for (id, expected) in [
            (StepId(3, 3), ResultDecision::Repeat),
            (StepId(5, 1), ResultDecision::Continue),
        ] {
            let mut record = StepRecord::new(id);
            record.started = Some("practice".into());
            record.attempt = Some(1);
            record.outcome = Outcome::Passed;
            let repeatable = expected == ResultDecision::Repeat;
            let mut terminal = Terminal::new(&b"r\nc\n"[..], Vec::new());
            assert_eq!(terminal.finished(&record), expected);
            let transcript = String::from_utf8(terminal.into_output()).unwrap();
            assert_eq!(transcript.contains("Repeat this step"), repeatable);
        }
    }

    #[test]
    fn terminal_result_waits_for_continue_and_keeps_raw_failure_evidence_in_the_report() {
        let mut record = StepRecord::new(StepId(2, 3));
        record.started = Some("practice".into());
        record.outcome = Outcome::Failed("No reply to 0x3C ending in F7.".into());
        record.show("Channel 1A: Practice 1A");
        record.note("Identity reply: f0 00 01 0c 03 f7");
        record.hints.push("Check the cable.".into());

        let mut terminal = Terminal::new(&b"x\nc\n"[..], Vec::new());
        assert_eq!(terminal.finished(&record), ResultDecision::Continue);
        assert_eq!(
            terminal.finished(&record),
            ResultDecision::Stop,
            "end of input stops"
        );
        let text = String::from_utf8(terminal.into_output()).unwrap();
        for line in record.result_lines() {
            assert!(text.contains(&line));
        }
        assert!(text.contains("FAILED") && text.contains("Hint: Check the cable."));
        assert!(!text.contains("0x3C") && !text.contains("f0 00 01") && !text.contains("F7"));
        assert_eq!(text.matches("[c] Continue").count(), 3);
    }

    #[test]
    fn terminal_practice_channel_no_reply_and_repeat_use_the_shared_result_and_report() {
        use crate::rig_check::{
            port::PracticePort,
            practice::{Faults, SimRig},
            report::{JSON_BEGIN, JSON_END, render_plain},
            run_on,
            runner::NoReport,
            steps::RunData,
        };

        let channel = StepId(2, 3);
        let hint = "You may repeat this read. After a failure, later sound-changing checks and saves stay blocked for this run.";
        let reason = "Lost reply: no 168-byte dump for channel 1A.";
        let rig = SimRig::shared(Faults::default());
        rig.borrow_mut().drop_next_stored_tone = true;

        let mut input = String::from("accept\n");
        // Steps 0.1, 0.2, 0.3, 1.1, 2.1, 1.2 and 2.2.
        input.push_str(&"r\nc\n".repeat(7));
        // Run 2.3, repeat from the result, run it again, continue, stop at 2.5.
        input.push_str("r\nr\nr\nc\nq\n");
        let mut terminal = Terminal::new(input.as_bytes(), Vec::new());
        let (run, _) = run_on(
            &mut PracticePort::new(rig),
            &mut terminal,
            &mut NoReport,
            RunData::default(),
        );
        let transcript = String::from_utf8(terminal.into_output()).unwrap();
        let results: Vec<_> = transcript.split("--- 2.3 ").collect();
        assert_eq!(results.len(), 3, "{transcript}");
        let failed = results[1];
        assert!(failed.contains("— FAILED"));
        assert!(failed.contains("The PODxt Live did not reply when asked to read channel 1A."));
        assert!(failed.contains(&format!("Hint: {hint}")));
        assert!(failed.contains("[r] Repeat this step"));
        assert!(!failed.contains("Stops the test") && !failed.contains(reason));
        let passed = results[2];
        assert!(passed.contains("— PASSED") && passed.contains("Channel 1A: Practice 1A"));
        assert!(!passed.contains("Hint:"));

        assert_eq!(run.stopped_at, Some(StepId(2, 5)));
        assert_eq!(run.step(channel).attempt, Some(2));
        assert!(run.step(channel).outcome.passed());
        assert!(run.step(channel).hints.is_empty());
        let report = render_plain(&run, "practice");
        let (_, earlier) = report.split_once("EARLIER ATTEMPTS").unwrap();
        let (history, json) = earlier.split_once(JSON_BEGIN).unwrap();
        assert!(history.contains(&format!("Reason: {reason}")));
        assert!(history.contains(&format!("Hint: {hint}")));
        let (json, _) = json.split_once(JSON_END).unwrap();
        let data: serde_json::Value = serde_json::from_str(json.trim()).unwrap();
        let attempt = &data["prior_attempts"][0];
        assert_eq!(attempt["id"], "2.3");
        assert_eq!(attempt["attempt"], 1);
        assert_eq!(attempt["reason"], reason);
        assert_eq!(attempt["hints"], serde_json::json!([hint]));
    }
    #[test]
    fn terminal_back_replays_history_without_sending_messages_and_resumes_the_same_prompt() {
        use crate::rig_check::{
            port::PracticePort,
            practice::{Faults, SimRig},
            run_on,
            runner::NoReport,
            steps::RunData,
        };
        use std::{
            cell::RefCell,
            io::{Cursor, Read},
            rc::Rc,
        };

        struct CountedInput<'a> {
            input: Cursor<Vec<u8>>,
            rig: Rc<RefCell<SimRig>>,
            counts: &'a mut Vec<usize>,
        }
        impl Read for CountedInput<'_> {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                self.input.read(out)
            }
        }
        impl BufRead for CountedInput<'_> {
            fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
                self.input.fill_buf()
            }
            fn consume(&mut self, amount: usize) {
                self.input.consume(amount);
            }
            fn read_line(&mut self, line: &mut String) -> std::io::Result<usize> {
                self.counts.push(self.rig.borrow().written.len());
                self.input.read_line(line)
            }
        }

        let mut commands = vec!["accept", "b", "c"];
        for _ in 0..4 {
            commands.extend(["r", "c"]);
        }
        commands.push("r"); // 2.1 actually sends an identity request.
        let start_history = commands.len();
        commands.extend(["b", "b", "c", "c", "b", "c", "q", "s"]);
        let rig = SimRig::shared(Faults::default());
        let mut counts = Vec::new();
        let mut port = PracticePort::new(rig.clone());
        let mut terminal = Terminal::new(
            CountedInput {
                input: Cursor::new((commands.join("\n") + "\n").into_bytes()),
                rig,
                counts: &mut counts,
            },
            Vec::new(),
        );
        let (run, _) = run_on(&mut port, &mut terminal, &mut NoReport, RunData::default());
        let output = String::from_utf8(terminal.into_output()).unwrap();
        assert!(output.contains("Start notice (accepted)") && output.contains("[b] Back"));
        assert!(output.contains("Return to current step"));
        assert_eq!(output.matches("=== Step 1.2:").count(), 2);
        assert_eq!(run.stopped_at, Some(StepId(1, 2)));
        assert!(run.step(StepId(2, 1)).outcome.passed());
        assert_eq!(counts.len(), commands.len());
        assert!(counts[start_history] > 0);
        assert!(
            counts[start_history..]
                .iter()
                .all(|&count| count == counts[start_history])
        );
    }
}
