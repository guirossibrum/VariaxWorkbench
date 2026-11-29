use std::{
    io::{self, Write},
    path::Path,
};

use variax_workbench::rig_check::{
    self, cli::Terminal, practice::Faults, record::utc_now, redact::Redactor, report, resume,
    runner::NoReport, steps::RunData,
};

pub(super) fn print_practice_help() {
    println!(
        "\nPractice uses simulated devices. Type accept at the start notice.\n\
         Use Back from a step or result to review history. At an eligible\n\
         result, choose 'run skipped', then 'open check card' and 'run'.\n\
         Continue returns to the pending step. Stop keeps a partial report.\n\
         Declining the start notice leaves the output path untouched.\n\
         Reports can be read and copied offline. Continuation is unavailable in this CLI."
    );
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
