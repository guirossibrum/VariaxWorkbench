//! Terminal front end for the same consent ladder used by Device Check.

use crate::{
    device_probe::{
        Consent, DEFAULT_CONSENT, ProbeBackend, ProbeSession, Stage, StageStatus, consent_yes_label,
    },
    session_log::{DeviceCheckIntent, Disposition, Operation as Trace},
};
use std::io::{BufRead, Write};

pub(super) fn guide<B: ProbeBackend>(
    session: &mut ProbeSession<B>,
    trace: &Trace,
    input: &mut impl BufRead,
    terminal: &mut impl Write,
    stopping: impl Fn() -> bool,
) -> Result<(), super::CommandError> {
    use super::{CommandError, Status};
    if session.awaiting().is_none() {
        return Err(CommandError::refused(
            "Device Check is unavailable in this build.",
        ));
    }

    while let Some(stage) = session.awaiting() {
        // The live Device Check ends at step 3, even on a simulated backend.
        if stage == Stage::ChangeCheck {
            break;
        }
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
    writeln!(
        terminal,
        "\nStep {} – {}\n{}\n{}",
        stage.number(),
        stage.title(),
        stage.action(),
        stage.risk()
    )
    .map_err(|error| error.to_string())?;
    write!(
        terminal,
        "{}? [y/N] ",
        consent_yes_label(session.mode(), stage)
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
    use std::io;
    let mut print_report = false;
    let mut save_report = None;
    let mut values = args.iter();
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::DeviceCheck.spec().usage()
        ))
    };
    while let Some(arg) = values.next() {
        match arg.to_str() {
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

    use crate::device_probe::{HostRig, LinuxSysfs};
    let rig = HostRig::new(LinuxSysfs::new());
    #[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
    let _cancellation = super::native::Cancellation::install().map_err(|error| error.detail)?;
    #[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
    let rig = {
        let rig = rig.with_cancellation(&super::native::STOP);
        #[cfg(target_os = "linux")]
        let rig = rig.with_recognition_lock();
        #[cfg(target_os = "macos")]
        let rig = rig.with_macos_usb();
        rig
    };
    let mut session = ProbeSession::new(rig);
    let stopping = || {
        #[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
        return super::native::STOP.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(all(feature = "usb", any(target_os = "linux", target_os = "macos"))))]
        false
    };
    let outcome = guide(
        &mut session,
        trace,
        &mut io::stdin().lock(),
        &mut io::stderr().lock(),
        stopping,
    );
    if print_report {
        trace.device_check(DeviceCheckIntent::CopyReport, Disposition::Applied);
        println!("{}", session.sanitized_report());
    }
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
    outcome
}

#[cfg(test)]
mod tests;
