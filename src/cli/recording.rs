use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use variax_workbench::cli_output::{CommandError, Status};

use variax_workbench::cli_actions::WorkbenchCommand;
use variax_workbench::pod_audio::{RecordRoute, behavior};
use variax_workbench::recording::{self, ClockSelection, InputSelection, Panel};

pub(super) fn print_help() {
    println!(
        "\n{}\n{}\n\nEnter one command per line in a recording session:",
        recording::OFFLINE_BANNER,
        recording::NO_AUTO_START,
    );
    println!("  route MODE (see modes below)");
    println!("  clock 44100|48000|podxt (podxt selects the exact test clock)");
    println!("  input synthetic|simulated-callback|static-podxt-synthetic");
    println!("  load WAV_PATH (selects WAV file input)");
    println!("  plan | check-external | status");
    println!("  start | feed | stop");
    println!("  save wav|aiff NEW_PATH (writes audio and a sidecar)");
    println!("  cancel --confirm-discard");
    println!("  close | open (hide or reopen the recorder, retaining the take)");
    println!("  quit [--confirm-discard] | help");
    println!("\nRoute modes:");
    for (route, label) in recording::ROUTE_CHOICES {
        println!("  {}  {label}", behavior(route).mode_number);
    }
    println!(
        "\nUse WAV with an integer clock or AIFF with the exact PODxt test clock.\n\
         Static PODxt synthetic input is Linux-only. Both callback and static\n\
         PODxt test inputs use generated data. Paths may contain spaces.\n\
         Quit refuses an unsaved take. Save or explicitly discard it before EOF.\n\
         Rejected commands leave the session open and cause a nonzero exit status."
    );
}

pub(super) fn run(args: &[std::ffi::OsString]) -> Result<(), CommandError> {
    if !args.is_empty() {
        return Err(CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::RecordingSession.spec().usage()
        )));
    }

    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    let mut lines = stdin.lock().lines();
    let mut panel = Panel::new();
    let mut open = true;
    let mut had_error = false;
    println!("{}", recording::OFFLINE_BANNER);
    println!("{}", recording::DEVICE_CAPTURE_LOCKED);
    if interactive {
        println!("Enter help for commands.");
    }
    loop {
        if interactive {
            print!("recording> ");
            io::stdout().flush().map_err(|error| error.to_string())?;
        }
        let Some(line) = lines.next() else {
            if panel.has_unsaved_take() {
                return Err(CommandError::new(
                    Status::Incomplete,
                    "End of input with an unsaved offline take. The take was in memory and was not saved.",
                ));
            }
            break;
        };
        let line = match line {
            Ok(line) => line,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                eprintln!("Recording commands must be valid UTF-8.");
                had_error = true;
                continue;
            }
            Err(error) => return Err(format!("Could not read recording command: {error}").into()),
        };
        let (command, arguments) = split_command(&line);
        let result = match (command, arguments) {
            ("", _) => continue,
            ("help", "") => {
                print_help();
                continue;
            }
            ("quit", "") if panel.has_unsaved_take() => {
                Err("Unsaved offline take. Reopen if closed, then stop and save, or explicitly discard it with 'quit --confirm-discard'.".into())
            }
            ("quit", "") => break,
            ("quit", "--confirm-discard") if !panel.has_unsaved_take() => break,
            ("quit", "--confirm-discard") => match panel.cancel() {
                Ok(()) => {
                    println!("{}", panel.message());
                    break;
                }
                Err(error) => Err(error.to_string()),
            },
            ("open", "") | ("close", "") => {
                open = command == "open";
                continue;
            }
            _ if !open => Err("Recording is closed. Enter 'open' to resume.".into()),
            _ => apply(&mut panel, command, arguments),
        };
        if let Err(error) = result {
            eprintln!("Recording: {error}");
            had_error = true;
        }
    }
    if had_error {
        return Err("One or more recording commands were refused.".into());
    }
    Ok(())
}

fn split_command(line: &str) -> (&str, &str) {
    let line = line.trim();
    let (command, arguments) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    (command, arguments.trim_start())
}

fn apply(panel: &mut Panel, command: &str, arguments: &str) -> Result<(), String> {
    let result = match (command, arguments) {
        ("route", mode) => panel.select_route(parse_route(mode)?),
        ("clock", clock) => panel.select_clock(parse_clock(clock)?),
        ("input", "synthetic") => panel.select_input(InputSelection::Synthetic),
        ("input", "simulated-callback") => panel.select_input(InputSelection::SimulatedCallback),
        ("input", "static-podxt-synthetic") => {
            panel.select_input(InputSelection::StaticPodxtSynthetic)
        }
        ("load", path) if !path.is_empty() => panel.load_wav_file(Path::new(path)),
        ("plan", "") => panel.inspect_native_plan().map(|_| ()),
        ("check-external", "") => panel.external_plan_status(),
        ("start", "") => panel.start(),
        ("feed", "") => panel.feed(),
        ("stop", "") => panel.stop(),
        ("cancel", "--confirm-discard") => panel.cancel(),
        ("cancel", "") => return Err("Use 'cancel --confirm-discard' to discard the take.".into()),
        ("save", args) => match split_command(args) {
            ("wav", path) if !path.is_empty() => panel.save(Path::new(path)).map(|_| ()),
            ("aiff", path) if !path.is_empty() => panel.save_aiff(Path::new(path)).map(|_| ()),
            _ => return Err("Use 'save wav NEW_PATH' or 'save aiff NEW_PATH'.".into()),
        },
        ("status", "") => {
            println!("{}", panel.phase_label());
            println!("{}", panel.guide_line());
            println!("{}", panel.meter_line());
            println!("{}", panel.message());
            return Ok(());
        }
        _ => return Err("Unknown recording command or arguments. Enter 'help' for usage.".into()),
    };
    result.map_err(|error| error.to_string())?;
    match command {
        "route" => println!("{}", panel.guide_line()),
        "feed" => println!("{}", panel.meter_line()),
        "plan" | "start" | "stop" | "cancel" | "save" => println!("{}", panel.message()),
        _ => (),
    }
    Ok(())
}

fn parse_route(mode: &str) -> Result<RecordRoute, String> {
    let mode: u8 = mode
        .parse()
        .map_err(|_| "Choose a route mode from 1 to 4.")?;
    recording::ROUTE_CHOICES
        .into_iter()
        .map(|(route, _)| route)
        .find(|route| behavior(*route).mode_number == mode)
        .ok_or_else(|| "Choose a route mode from 1 to 4.".into())
}

fn parse_clock(clock: &str) -> Result<ClockSelection, String> {
    if clock == "podxt" {
        return Ok(ClockSelection::NativePodxt);
    }
    let selection = clock.parse().ok().map(ClockSelection::Integer);
    recording::CLOCK_CHOICES
        .into_iter()
        .map(|(clock, _)| clock)
        .find(|clock| Some(*clock) == selection)
        .ok_or_else(|| "Choose 44100, 48000 or podxt.".into())
}
