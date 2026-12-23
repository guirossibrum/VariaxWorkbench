//! Terminal front end for the same consent ladder used by Device Check.

#[cfg(not(test))]
use crate::outputln;
use crate::{
    device_probe::{
        Consent, DEFAULT_CONSENT, ProbeBackend, ProbeMode, ProbeSession, Stage, StageStatus,
    },
    session_log::{DeviceCheckIntent, Disposition, Operation as Trace},
};
use std::io::{BufRead, Write};

pub(super) fn guide<B: ProbeBackend, R: BufRead, W: Write>(
    session: &mut ProbeSession<B>,
    trace: &Trace,
    input: &mut R,
    terminal: &mut W,
    stopping: impl Fn() -> bool,
    mut after_stage: impl FnMut(&B, Stage, &mut R, &mut W) -> Result<(), super::CommandError>,
) -> Result<(), super::CommandError> {
    use super::{CommandError, Status};
    if session.awaiting().is_none() {
        return Err(CommandError::refused(
            "Device Check is unavailable in this build.",
        ));
    }

    while let Some(stage) = session.awaiting() {
        let choice = if stopping() {
            Consent::Cancel
        } else {
            prompt(session, stage, input, terminal, &stopping)?
        };
        if choice == Consent::Cancel {
            trace.device_check(
                DeviceCheckIntent::Close { stage: Some(stage) },
                Disposition::Applied,
            );
        }
        trace.device_check(
            DeviceCheckIntent::Consent { stage, choice },
            if choice == Consent::Yes {
                Disposition::Queued
            } else {
                Disposition::Cancelled
            },
        );
        if choice == Consent::Yes {
            trace.device_check_stage_started(stage);
            trace.observe_device_check_stage(|| session.run_consented_stage());
            trace.device_check_stage_completed(stage, session.status(stage));
        } else {
            session.answer(choice);
        }
        writeln!(
            terminal,
            "Step {} {}. {}",
            stage.number(),
            session.status(stage).label(),
            session.detail(stage).unwrap_or_default()
        )
        .map_err(|error| error.to_string())?;

        if choice == Consent::Cancel || stopping() {
            if choice != Consent::Cancel {
                trace.device_check(
                    DeviceCheckIntent::Close { stage: Some(stage) },
                    Disposition::Applied,
                );
            }
            return Err(CommandError::cancelled("Device Check cancelled."));
        }
        if session.status(stage) != StageStatus::Passed {
            return Err(CommandError::new(
                if choice == Consent::Yes {
                    Status::Incomplete
                } else {
                    Status::Refused
                },
                format!("Device Check stopped at step {}.", stage.number()),
            ));
        }
        after_stage(session.backend(), stage, input, terminal)?;
    }
    Ok(())
}

fn prompt<B: ProbeBackend>(
    session: &ProbeSession<B>,
    stage: Stage,
    input: &mut impl BufRead,
    terminal: &mut impl Write,
    stopping: &impl Fn() -> bool,
) -> Result<Consent, String> {
    writeln!(terminal, "\nStep {} – {}", stage.number(), stage.title())
        .and_then(|()| {
            if session.mode() == ProbeMode::Simulation {
                let action = match stage {
                    Stage::UsbRecognition => "Read the synthetic USB inventory.",
                    Stage::Identification => "Read the synthetic guitar identity.",
                    Stage::SettingsRead => "Read the initial synthetic settings.",
                    Stage::ChangeCheck => {
                        "Read the later synthetic settings and compare the first-string tuning."
                    }
                };
                writeln!(terminal, "{action}")
            } else {
                writeln!(
                    terminal,
                    "{}\n{}",
                    session.stage_action(stage),
                    session.stage_risk(stage)
                )
            }
        })
        .map_err(|error| error.to_string())?;
    write!(
        terminal,
        "{}? [y/N] ",
        session.stage_yes_label(session.mode(), stage)
    )
    .and_then(|()| terminal.flush())
    .map_err(|error| error.to_string())?;

    // BufRead::read_line retries EINTR. Check the stop flag before retrying
    // so Ctrl+C at a pending prompt stops without waiting for another line.
    let mut answer = Vec::new();
    loop {
        match input.fill_buf() {
            _ if stopping() => return Ok(Consent::Cancel),
            Ok([]) => break,
            Ok(bytes) => {
                let end = bytes.iter().position(|&byte| byte == b'\n');
                let used = end.map_or(bytes.len(), |index| index + 1);
                answer.extend_from_slice(&bytes[..used]);
                input.consume(used);
                if end.is_some() {
                    break;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("Cannot read Device Check consent: {error}")),
        }
    }
    Ok(match std::str::from_utf8(&answer) {
        Ok(answer)
            if ["y", "yes"]
                .iter()
                .any(|yes| answer.trim().eq_ignore_ascii_case(yes)) =>
        {
            Consent::Yes
        }
        _ => DEFAULT_CONSENT,
    })
}

#[cfg(not(test))]
pub(super) fn run(args: &[std::ffi::OsString], trace: &Trace) -> Result<(), super::CommandError> {
    use super::CommandError;
    use crate::cli_actions::WorkbenchCommand;
    let mut simulation = None;
    let mut print_report = false;
    let mut save_report = None;
    let (args, startup_choice) = super::startup_backup::extract_choice(args)?;
    let mut values = args.iter();
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::DeviceCheck.spec().usage()
        ))
    };
    while let Some(arg) = values.next() {
        match arg.to_str() {
            Some("--simulation") if simulation.is_none() => {
                use crate::device_probe::Scenario;
                simulation = Some(match values.next().and_then(|value| value.to_str()) {
                    Some("changed") => Scenario::Connected,
                    Some("unchanged") => Scenario::NoChange,
                    _ => return Err(usage()),
                });
            }
            Some("--report") if !print_report => print_report = true,
            Some("--save-report") if save_report.is_none() => {
                save_report = Some(
                    values
                        .next()
                        .filter(|path| {
                            !path.is_empty() && !path.as_encoded_bytes().starts_with(b"-")
                        })
                        .ok_or_else(usage)?,
                );
            }
            _ => return Err(usage()),
        }
    }

    if let Some(scenario) = simulation {
        if startup_choice.is_some() {
            return Err(usage());
        }
        eprintln!("Device Check simulation. The settings and any change are synthetic.");
        let mut session = ProbeSession::new(crate::device_probe::SimulatedRig::new(scenario));
        return run_session(
            &mut session,
            trace,
            print_report,
            save_report,
            || false,
            |_, _, _, _| Ok(()),
        );
    }

    super::require_native_devices()?;
    use crate::device_probe::{HostRig, LinuxSysfs};
    let rig = HostRig::new(LinuxSysfs::new());
    #[cfg(all(
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    let _cancellation = super::native::Cancellation::install()
        .map_err(|error| CommandError::new(error.state.status(), error.detail))?;
    #[cfg(all(
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    let rig = rig
        .with_cancellation(&super::native::STOP)
        .with_native_editor_route();
    #[cfg(all(feature = "usb", target_os = "linux"))]
    let rig = rig.with_exact_attachment();
    let mut session = ProbeSession::new(rig);
    let stopping = || {
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        return super::native::STOP.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        )))]
        false
    };
    run_session(
        &mut session,
        trace,
        print_report,
        save_report,
        stopping,
        |rig, stage, input, terminal| {
            #[cfg(all(
                feature = "usb",
                any(target_os = "linux", target_os = "macos", windows)
            ))]
            if let Some(root) = crate::session_log::default_data_root()
                && let Some(attachment) = rig.check_attachment()
                && let Some(family) =
                    verified_family(stage, attachment.standalone_variax, rig.podxt_only())
            {
                use super::{Bridge, Location, startup_backup};
                use std::io::IsTerminal;
                let bridge = Bridge {
                    id: attachment.path.clone(),
                    standalone_variax: attachment.standalone_variax,
                    location: Some(Location {
                        path: attachment.path,
                        address: attachment.address,
                        standalone_variax: attachment.standalone_variax,
                        #[cfg(any(target_os = "macos", windows))]
                        registry_id: attachment.registry_id,
                    }),
                    detail: None,
                    #[cfg(target_os = "macos")]
                    passive_usb_details: String::new(),
                };
                let interactive = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
                let result = startup_backup::after_verified(
                    family,
                    &bridge,
                    &root,
                    trace,
                    startup_choice.as_ref(),
                    &super::native::Native,
                    |unit| {
                        startup_backup::prompt(
                            unit,
                            interactive.then_some(&mut *input),
                            terminal,
                            stopping,
                        )
                    },
                )?;
                return startup_backup::write_alternate(result, terminal);
            }
            let _ = (rig, stage, input, terminal);
            Ok(())
        },
    )
}

#[cfg(not(test))]
fn run_session<B: ProbeBackend>(
    session: &mut ProbeSession<B>,
    trace: &Trace,
    print_report: bool,
    save_report: Option<&std::ffi::OsString>,
    stopping: impl Fn() -> bool,
    after_stage: impl FnMut(
        &B,
        Stage,
        &mut std::io::StdinLock<'_>,
        &mut std::io::StderrLock<'_>,
    ) -> Result<(), super::CommandError>,
) -> Result<(), super::CommandError> {
    use std::io;
    let outcome = guide(
        session,
        trace,
        &mut io::stdin().lock(),
        &mut io::stderr().lock(),
        stopping,
        after_stage,
    );
    let displayed = if print_report {
        trace.device_check(DeviceCheckIntent::CopyReport, Disposition::Applied);
        outputln!("{}", session.sanitized_report())
    } else {
        Ok(())
    };
    if let Some(path) = save_report {
        let saved = session.save_sanitized_report(std::path::Path::new(path));
        trace.device_check(
            DeviceCheckIntent::SaveReport { restart: false },
            if saved.is_ok() {
                Disposition::Applied
            } else {
                Disposition::Failed
            },
        );
        if let Err(error) = saved {
            return Err(match outcome {
                Ok(()) => error.to_owned(),
                Err(stopped) => format!("{} {error}", stopped.detail),
            }
            .into());
        }
    }
    displayed?;
    outcome
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
))]
fn verified_family(
    stage: Stage,
    standalone: bool,
    podxt_only: bool,
) -> Option<super::DeviceFamily> {
    match stage {
        Stage::Identification if !podxt_only => Some(super::DeviceFamily::VariaxWorkbench),
        Stage::SettingsRead if !standalone => Some(super::DeviceFamily::PodXt),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
