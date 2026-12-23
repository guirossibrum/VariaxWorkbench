//! `rig-check`: the Rig Check app (#243).
//!
//! `rig-check --practice` rehearses every step against simulated devices.
//! `rig-check --real` uses the connected rig under the released step approvals.
//! The person confirms each step.

#![cfg_attr(
    all(windows, feature = "gui", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::io;
use std::path::PathBuf;
use variax_workbench::rig_check::{
    self,
    cli::Terminal,
    port::{RealPort, RigScope},
    practice::Faults,
    redact::Redactor,
    report,
    steps::RunData,
};

const USAGE: &str = "Usage: rig-check [--practice | --real] [--text] [--out DIR] [--evidence] [--engine-folder DIR]
       rig-check --catalogue
       rig-check --compare A.wav B.wav [BASE1.wav BASE2.wav] [--reports A.txt B.txt]
                 (offline: compare two clips; two takes from one computer as the baseline)
       rig-check --mockups DIR   (draw the wizard screens to PNG files, headless)
  Without --text, a build with the gui feature opens the wizard window.
  --practice  rehearse every step with simulated devices (nothing is sent to real hardware)
  --real      use the connected PODxt Live and Variax (device steps need the owner's approval)
  --out DIR   report folder (default: Documents/Rig Check/report)
  --evidence  save raw evidence in practice (always saved for real runs)
  --engine-folder DIR  use local Variax models and reference programs instead of the bundle (models.tsv, NAME.vwm, NAME.packed or NAME.sha256)";

struct Options {
    /// `None`: the person chooses in the window.
    practice: Option<bool>,
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    text: bool,
    out: PathBuf,
    legacy_reports: Option<PathBuf>,
    evidence: bool,
    engine_folder: Option<PathBuf>,
}

fn compare_clips(args: &[String]) -> Result<(), String> {
    use rig_check::compare;
    let (clips, reports) = match args.iter().position(|a| a == "--reports") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &args[args.len()..]),
    };
    let read = |path: &String| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let analyse =
        |path: &String| compare::analyze_wav(&read(path)?).map_err(|e| format!("{path}: {e}"));
    let (a, b) = match clips {
        [a, b] | [a, b, _, _] => (analyse(a)?, analyse(b)?),
        _ => return Err(USAGE.into()),
    };
    let baseline = match clips {
        [_, _, x, y] => Some((analyse(x)?, analyse(y)?)),
        _ => None,
    };
    let engine = |path: Option<&String>| -> Result<Vec<String>, String> {
        path.map_or(Ok(Vec::new()), |p| {
            Ok(compare::engine_lines(&String::from_utf8_lossy(&read(p)?)))
        })
    };
    let result = compare::compare(
        &a,
        &b,
        baseline.as_ref().map(|(x, y)| (x, y)),
        &engine(reports.first())?,
        &engine(reports.get(1))?,
    );
    for line in result.lines {
        println!("{line}");
    }
    println!(
        "{}",
        if result.exceeded.is_empty() {
            "No difference exceeds the tolerance.".to_string()
        } else {
            format!("Exceeds the tolerance: {}.", result.exceeded.join(", "))
        }
    );
    Ok(())
}

fn options() -> Result<Options, String> {
    let mut args = std::env::args()
        .skip(1)
        .filter(|arg| !cfg!(target_os = "macos") || !arg.starts_with("-psn_"));
    let mut practice = None;
    let mut out = None;
    let mut evidence = false;
    let mut text = false;
    let mut engine_folder = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--practice" => practice = Some(true),
            "--real" => practice = Some(false),
            "--evidence" => evidence = true,
            "--text" => text = true,
            #[cfg(feature = "gui")]
            "--mockups" => {
                let dir = PathBuf::from(args.next().ok_or(USAGE)?);
                for path in rig_check::gui::write_mockups(&dir)? {
                    println!("{}", path.display());
                }
                std::process::exit(0);
            }
            "--out" => out = Some(PathBuf::from(args.next().ok_or(USAGE)?)),
            "--engine-folder" => engine_folder = Some(PathBuf::from(args.next().ok_or(USAGE)?)),
            "--compare" => {
                let rest: Vec<String> = args.by_ref().collect();
                std::process::exit(match compare_clips(&rest) {
                    Ok(()) => 0,
                    Err(error) => {
                        eprintln!("{error}");
                        1
                    }
                });
            }
            "--catalogue" => {
                for step in rig_check::catalogue::STEPS {
                    println!("{} {} [{}]", step.id, step.title, step.risk.label());
                }
                std::process::exit(0);
            }
            _ => return Err(USAGE.into()),
        }
    }
    if practice.is_none() && (text || !cfg!(feature = "gui")) {
        return Err(USAGE.into());
    }
    if practice == Some(false) && line6_devices::transport::TEST_DEVICE_ACCESS_DISABLED {
        return Err(line6_devices::transport::TEST_DEVICE_REFUSAL.into());
    }
    let (out, legacy_reports) = report::locations(out);
    Ok(Options {
        practice,
        text,
        out,
        legacy_reports,
        evidence,
        engine_folder,
    })
}

/// The wizard window. The runner works on its own thread.
#[cfg(feature = "gui")]
fn window(options: Options) -> std::process::ExitCode {
    use eframe::egui;
    use rig_check::gui::{App, ChannelOperator, Prompt};
    use rig_check::record::Mode;
    use rig_check::resume::Plan;
    let report_dir = options.out;
    let legacy_reports = options.legacy_reports;
    let out = report_dir.clone();
    let recovery_dir = legacy_reports.clone();
    let evidence = options.evidence;
    let engine_folder = options.engine_folder.clone();
    let start = move |mode: Mode, plan: Option<Plan>, mut op: ChannelOperator| {
        let mut sink = match report::ReportFile::create(&out, Redactor::from_environment()) {
            Ok(sink) => sink,
            Err(error) => {
                op.send(Prompt::Progress(rig_check::runner::Progress::action(
                    format!("Cannot create the report: {error}"),
                )));
                return;
            }
        };
        let mut data = RunData {
            engine_folder: engine_folder.clone(),
            ..RunData::default()
        };
        if evidence || mode == Mode::Real || plan.is_some() {
            let stem = sink
                .path
                .file_stem()
                .map_or("rig-check".into(), |s| s.to_string_lossy().into_owned());
            data.evidence_dir = Some(out.join(format!("{stem}-evidence")));
        }
        let run = {
            let scope = RigScope::default();
            let state_file = sink.path.with_extension("state");
            let mut practice_port;
            let mut real_port;
            let port: &mut dyn rig_check::port::RigPort = if mode == Mode::Practice {
                practice_port = rig_check::port::PracticePort::new(
                    rig_check::practice::SimRig::shared(Faults::default()),
                );
                &mut practice_port
            } else {
                real_port = RealPort::new(&scope);
                &mut real_port
            };
            match plan {
                Some(plan) => {
                    rig_check::continue_on(
                        port,
                        &mut op,
                        &mut sink,
                        data,
                        state_file,
                        plan,
                        recovery_dir.clone(),
                    )
                    .0
                }
                None => {
                    rig_check::run_with_state(
                        port,
                        &mut op,
                        &mut sink,
                        data,
                        state_file,
                        recovery_dir.clone(),
                    )
                    .0
                }
            }
        };
        op.send(Prompt::Done {
            run: Box::new(run),
            report: sink.last.clone(),
            path: sink.path.display().to_string(),
        });
    };
    let requested_mode = options
        .practice
        .map(|p| if p { Mode::Practice } else { Mode::Real });
    let result = variax_workbench::ui::native::run(
        "Rig Check",
        egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]),
        "auto",
        variax_workbench::session_log::Endpoint::RigCheck,
        Box::new(move |cc| {
            rig_check::gui::apply_theme(&cc.egui_ctx);
            Ok(Box::new(App::new(
                report_dir,
                legacy_reports,
                requested_mode,
                start,
            )))
        }),
    );
    if let Err(error) = result {
        if let Some(log) = variax_workbench::session_log::current() {
            log.record_gui_startup_failure(variax_workbench::session_log::Endpoint::RigCheck);
        }
        #[cfg(windows)]
        {
            let status = variax_workbench::session_log::status();
            variax_workbench::windows_startup::show_failure(
                "Rig Check",
                &error.to_string(),
                status.as_ref().and_then(|status| status.folder.as_deref()),
            );
        }
        eprintln!("Cannot open the window: {error}. Use --text for the terminal version.");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

fn main() -> std::process::ExitCode {
    #[cfg(all(windows, feature = "gui", not(debug_assertions)))]
    if std::env::args().skip(1).any(|arg| {
        matches!(
            arg.as_str(),
            "--text" | "--catalogue" | "--compare" | "--mockups"
        )
    }) {
        variax_workbench::windows_startup::attach_parent_console();
    }
    let options = match options() {
        Ok(options) => options,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    let _session =
        variax_workbench::session_log::start(variax_workbench::output_paths::rig_check_log());
    #[cfg(feature = "gui")]
    if !options.text {
        return window(options);
    }
    let redactor = Redactor::from_environment();
    let mut sink = match report::ReportFile::create(&options.out, redactor) {
        Ok(sink) => sink,
        Err(error) => {
            eprintln!("Cannot create the report: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let mut data = RunData {
        engine_folder: options.engine_folder.clone(),
        ..RunData::default()
    };
    if options.evidence || options.practice != Some(true) {
        let stem = sink
            .path
            .file_stem()
            .map_or("rig-check".into(), |s| s.to_string_lossy().into_owned());
        data.evidence_dir = Some(options.out.join(format!("{stem}-evidence")));
    }
    let mut person = Terminal::from_stdin(io::stdout());
    let scope = RigScope::default();
    let run = if options.practice == Some(true) {
        rig_check::run_practice(Faults::default(), &mut person, &mut sink, data).0
    } else if variax_workbench::offline_device_notice().is_some() {
        rig_check::run_on(&mut RealPort::new(&scope), &mut person, &mut sink, data).0
    } else {
        let mut port = RealPort::new(&scope);
        let state_file = sink.path.with_extension("state");
        rig_check::run_with_state(
            &mut port,
            &mut person,
            &mut sink,
            data,
            state_file,
            options.legacy_reports,
        )
        .0
    };
    println!("{}", run.rig_description);
    for difference in run.report_differences() {
        println!("{difference}");
    }
    for mismatch in run.look_mismatches() {
        println!("{mismatch}");
    }
    println!(
        "\nRig Check finished: {} passed, {} failed, {} skipped. {}\nWorking report: {}",
        run.count("passed"),
        run.count("failed"),
        run.count("skipped")
            + run.count("skipped_verified_firmware")
            + run.count("skipped_not_applicable")
            + run.count("skipped_needs"),
        rig_check::record::plain_result(&run.rig_state),
        sink.path.display()
    );
    person.save_report_copy(&sink.last);
    std::process::ExitCode::SUCCESS
}
