use std::{
    io::{self, Write},
    path::Path,
};

use variax_workbench::rig_check::{
    self,
    cli::{self, Terminal},
    port::{RealPort, RigScope},
    practice::Faults,
    record::utc_now,
    redact::Redactor,
    report, resume,
    runner::NoReport,
    steps::RunData,
};

pub(super) fn print_practice_help() {
    println!(
        "\nPractice uses simulated devices. Type accept at the start notice.\n\
         Use Back from a step or result to review history. At an eligible\n\
         result, choose 'run skipped', then 'open check card' and 'run'.\n\
         Continue returns to the pending step. Stop keeps a partial report.\n\
         Declining the start notice leaves the output path untouched.\n\
         Reports can be read and copied offline."
    );
}

pub(super) fn print_real_help() {
    println!(
        "\nReal Rig Check uses the connected rig. Type accept at the start notice.\n\
         Each step requires your Run choice. Saves require every applicable earlier step\n\
         to pass and the exact typed confirmation shown in the save notice.\n\
         Type stop at a step or result to keep a partial report. In an interactive\n\
         terminal, type stop and press Enter during cancellable device activity.\n\
         To continue, use the original Real report with its checkpoint and evidence."
    );
}

pub(super) fn real(source: Option<&Path>) -> Result<(), String> {
    let plan = source.map(cli::open_real_report).transpose()?;
    let (out, legacy) = report::locations(None);
    let _session = variax_workbench::session_log::start(
        variax_workbench::session_log::default_data_root().map(|root| root.join("rig-check")),
    );
    let scope = RigScope::default();
    let mut terminal = Terminal::from_real_stdin(io::stdout());
    terminal.run_checkpointed(&mut RealPort::new(&scope), &out, legacy, plan)
}

pub(super) fn practice(out: &Path) -> Result<(), String> {
    match out.symlink_metadata() {
        Ok(_) => return Err(format!("{} already exists.", out.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("{}: {error}", out.display())),
    }

    let mut terminal = Terminal::from_stdin(io::stdout());
    let (run, _, _) = rig_check::run_practice(
        Faults::default(),
        &mut terminal,
        &mut NoReport,
        RunData::default(),
    );
    if !run.start_notice_accepted {
        println!("{}", run.rig_state);
        return Ok(());
    }

    let text = report::render(&run, &Redactor::from_environment(), &utc_now());
    report::save_copy(&text, out)?;
    println!("Saved Practice report to {}", out.display());
    Ok(())
}

pub(super) fn show(path: &Path) -> Result<(), String> {
    print_report(&resume::review_report(path)?)
}

pub(super) fn show_latest(dir: &Path) -> Result<(), String> {
    print_report(&resume::review_latest(dir)?)
}

pub(super) fn copy(path: &Path, out: Option<&Path>) -> Result<(), String> {
    let text = resume::review_report(path)?;
    if let Some(out) = out {
        return report::save_copy(&text, out);
    }

    let mut terminal = Terminal::new(io::stdin().lock(), io::stdout());
    let out = terminal.prompt_for_report_copy();
    if out.is_empty() {
        return Ok(());
    }
    report::save_copy(&text, Path::new(&out))
}

fn print_report(text: &str) -> Result<(), String> {
    io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(|error| format!("Cannot display the report: {error}"))
}
