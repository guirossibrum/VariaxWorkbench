use crate::outputln;
use crate::{
    cli_output::{CommandError, Status},
    session_log::{
        Command, Decision, Dialog, Disposition, EditorAction, Endpoint, Operation, WidgetInput,
    },
    string_volume::{STORE_UNAVAILABLE, check_edit_approval, store_approved},
};
use std::{ffi::OsString, path::PathBuf};

const CONSENT: &str = "Supply --yes for device access and --confirm for string-level writes, including temporary previews.";

#[derive(Debug)]
pub(super) struct Setup {
    pub(super) evidence: Option<PathBuf>,
    pub(super) values: Option<[f32; 6]>,
    pub(super) store: bool,
    pub(super) unit: Option<String>,
}

#[derive(Debug)]
pub(super) enum Request {
    Cancel,
    Setup {
        setup: Setup,
        yes: bool,
        confirm: bool,
    },
}

pub(super) fn parse(args: &[OsString]) -> Result<Request, String> {
    let usage = || {
        format!(
            "Usage: variax-workbench {}",
            super::WorkbenchCommand::DeviceStringVolume.spec().usage()
        )
    };
    if matches!(args, [cancel] if cancel == "--cancel") {
        return Ok(Request::Cancel);
    }
    let (test, args) = match args {
        [test, rest @ ..] if test == "test" => (true, rest),
        _ => (false, args),
    };
    let [mode, rest @ ..] = args else {
        return Err(usage());
    };
    let store = match mode.to_str() {
        Some("preview") => false,
        Some("store") => true,
        _ => return Err(usage()),
    };
    let (evidence, values_and_flags) = if test {
        let [root, rest @ ..] = rest else {
            return Err(usage());
        };
        if root.is_empty() || root.as_encoded_bytes().starts_with(b"-") {
            return Err(usage());
        }
        (Some(PathBuf::from(root)), rest)
    } else {
        (None, rest)
    };
    let (values, flags) = match values_and_flags {
        [current, flags @ ..] if !test && current == "--current" => (None, flags),
        [low_e, a, d, g, b, high_e, flags @ ..] => {
            let mut values = [0.0; 6];
            for (value, arg) in values.iter_mut().zip([low_e, a, d, g, b, high_e]) {
                *value = arg
                    .to_str()
                    .and_then(|value| value.parse::<f32>().ok())
                    .filter(|value| (0.0..=1.0).contains(value))
                    .ok_or("Variax string level fractions must be in 0..=1.")?;
            }
            if !test {
                values = values.map(|value| (value * 1000.0).round() / 1000.0);
            }
            (Some(values), flags)
        }
        _ => return Err(usage()),
    };
    let mut unit = None;
    let mut yes = false;
    let mut confirm = false;
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.to_str() {
            Some("--unit") if unit.is_none() => {
                unit = Some(
                    flags
                        .next()
                        .and_then(|id| id.to_str())
                        .filter(|id| !id.is_empty() && !id.starts_with('-'))
                        .ok_or_else(usage)?
                        .to_owned(),
                );
            }
            Some("--yes") if !yes => yes = true,
            Some("--confirm") if !confirm => confirm = true,
            _ => return Err(usage()),
        }
    }
    Ok(Request::Setup {
        setup: Setup {
            evidence,
            values,
            store,
            unit,
        },
        yes,
        confirm,
    })
}

pub fn print_help() -> Result<(), CommandError> {
    outputln!(
        "{CONSENT}\nSupply six fractions from 0 to 1 in low-E to high-E order, or use --current to leave the sliders at their starting positions. String levels affect every model. Preview restores the starting levels on Enter, EOF, or Ctrl+C. Store sends one request. The owner-run test mode saves exact RAM evidence and uses read-back. Flash persistence is checked separately. Use --cancel to exit before opening the device."
    )?;
    Ok(())
}

pub(super) fn decision(trace: &Operation, decision: Decision, disposition: Disposition) {
    trace.variax_editor(
        EditorAction::Decision {
            dialog: Dialog::StringVolume,
            decision,
            input: WidgetInput::Other,
        },
        disposition,
    );
}

fn command(trace: &Operation, disposition: Disposition) {
    trace.variax_editor(
        EditorAction::Command {
            command: Command::StringVolume,
            input: WidgetInput::Other,
        },
        disposition,
    );
}

pub(super) fn run(args: &[OsString]) -> Result<(), CommandError> {
    let request = parse(args).map_err(CommandError::usage)?;
    let _guard = crate::session_log::start(crate::output_paths::log());
    let trace = Operation::begin(Endpoint::Variax);
    outputln!(
        "{}",
        run_with(request, &trace, super::require_native_devices, execute)?
    )?;
    Ok(())
}

pub(super) fn run_with(
    request: Request,
    trace: &Operation,
    admit: impl FnOnce() -> Result<(), CommandError>,
    execute: impl FnOnce(Setup, &Operation) -> Result<String, CommandError>,
) -> Result<String, CommandError> {
    let Request::Setup {
        setup,
        yes,
        confirm,
    } = request
    else {
        decision(trace, Decision::Cancel, Disposition::Cancelled);
        command(trace, Disposition::Cancelled);
        trace.finished(true);
        return Err(CommandError::cancelled("String Volume Setup cancelled."));
    };
    let result = if yes && confirm {
        admit().and_then(|()| {
            check_edit_approval().map_err(CommandError::refused)?;
            if setup.store && !store_approved() {
                return Err(CommandError::refused(STORE_UNAVAILABLE));
            }
            command(trace, Disposition::Accepted);
            execute(setup, trace)
        })
    } else {
        Err(CommandError::refused(CONSENT))
    };
    command(
        trace,
        match &result {
            Ok(_) => Disposition::Applied,
            Err(error) => match error.status {
                Status::Refused => Disposition::Blocked,
                Status::Cancelled => Disposition::Cancelled,
                _ => Disposition::Failed,
            },
        },
    );
    trace.finished(result.is_ok());
    result
}

fn execute(setup: Setup, trace: &Operation) -> Result<String, CommandError> {
    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    {
        super::workflow::string_volume::run_native(setup, trace)
    }
    #[cfg(not(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    )))]
    {
        let Setup {
            evidence,
            values,
            store,
            unit,
        } = setup;
        let _ = (evidence, values, store, unit, trace);
        Err(CommandError::refused(
            "This build cannot open a USB link for String Volume Setup.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_volume_requires_both_flags_before_route_dispatch() {
        let trace = Operation::begin(Endpoint::Variax);
        let folder = tempfile::tempdir().unwrap();
        let base = ["preview", "0", "0.2", "0.4", "0.6", "0.8", "1"];
        for (flags, reason) in [
            (&[][..], CONSENT),
            (&["--yes"][..], CONSENT),
            (&["--confirm"][..], CONSENT),
            (
                &["--yes", "--confirm"][..],
                "This build cannot open a USB link for String Volume Setup.",
            ),
        ] {
            let args: Vec<_> = base
                .into_iter()
                .chain(flags.iter().copied())
                .map(OsString::from)
                .collect();
            let error = run_with(parse(&args).unwrap(), &trace, || Ok(()), execute).unwrap_err();
            assert_eq!(error.status, Status::Refused);
            assert_eq!(error.detail, reason);
        }
        assert!(folder.path().read_dir().unwrap().next().is_none());
    }
}
