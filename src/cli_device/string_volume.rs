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
struct Setup {
    root: PathBuf,
    values: [f32; 6],
    store: bool,
    unit: Option<String>,
}

#[derive(Debug)]
enum Request {
    Cancel,
    Setup {
        setup: Setup,
        yes: bool,
        confirm: bool,
    },
}

fn parse(args: &[OsString]) -> Result<Request, String> {
    let usage = || {
        format!(
            "Usage: variax-workbench {}",
            super::WorkbenchCommand::DeviceStringVolume.spec().usage()
        )
    };
    if matches!(args, [cancel] if cancel == "--cancel") {
        return Ok(Request::Cancel);
    }
    let [mode, root, low_e, a, d, g, b, high_e, flags @ ..] = args else {
        return Err(usage());
    };
    let store = match mode.to_str() {
        Some("preview") => false,
        Some("store") => true,
        _ => return Err(usage()),
    };
    if root.is_empty() || root.as_encoded_bytes().starts_with(b"-") {
        return Err(usage());
    }
    let mut values = [0.0; 6];
    for (value, arg) in values.iter_mut().zip([low_e, a, d, g, b, high_e]) {
        *value = arg
            .to_str()
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| (0.0..=1.0).contains(value))
            .ok_or("Variax string level fractions must be in 0..=1.")?;
    }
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
            root: root.into(),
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
        "{CONSENT}\nSet six fractions from 0 to 1, low E to high E. These levels affect every model. String Volume Setup requires the Linux USB build and the editor's approvals. Preview restores the original RAM levels on Enter, EOF, or Ctrl+C. Store sends one request after read-back and saves the evidence locally. Flash persistence is checked separately. Use --cancel to exit before opening the device."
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
    let _guard = crate::session_log::start(crate::session_log::default_data_root());
    let trace = Operation::begin(Endpoint::Variax);
    let Request::Setup {
        setup,
        yes,
        confirm,
    } = request
    else {
        decision(&trace, Decision::Cancel, Disposition::Cancelled);
        command(&trace, Disposition::Cancelled);
        trace.finished(true);
        return Err(CommandError::cancelled("String Volume Setup cancelled."));
    };
    let result = dispatch(setup, yes, confirm, &trace);
    command(
        &trace,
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
    outputln!("{}", result?)?;
    Ok(())
}

fn dispatch(
    setup: Setup,
    yes: bool,
    confirm: bool,
    trace: &Operation,
) -> Result<String, CommandError> {
    if !yes || !confirm {
        return Err(CommandError::refused(CONSENT));
    }
    check_edit_approval().map_err(CommandError::refused)?;
    if setup.store && !store_approved() {
        return Err(CommandError::refused(STORE_UNAVAILABLE));
    }
    command(trace, Disposition::Accepted);
    let Setup {
        root,
        values,
        store,
        unit,
    } = setup;
    #[cfg(all(not(test), feature = "usb", target_os = "linux"))]
    {
        super::workflow::string_volume::run_native(&root, values, store, unit.as_deref(), trace)
    }
    #[cfg(not(all(not(test), feature = "usb", target_os = "linux")))]
    {
        let _ = (root, values, store, unit);
        Err(CommandError::refused(
            "This build cannot open a USB link for String Volume Setup.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_volume_requires_both_flags_and_honors_the_closed_gui_switch() {
        let trace = Operation::begin(Endpoint::Variax);
        let folder = tempfile::tempdir().unwrap();
        let base = [
            "preview",
            folder.path().to_str().unwrap(),
            "0",
            "0.2",
            "0.4",
            "0.6",
            "0.8",
            "1",
        ];
        for (flags, reason) in [
            (&[][..], CONSENT),
            (&["--yes"][..], CONSENT),
            (&["--confirm"][..], CONSENT),
            (
                &["--yes", "--confirm"][..],
                crate::string_volume::EDIT_UNAVAILABLE,
            ),
        ] {
            let args: Vec<_> = base
                .into_iter()
                .chain(flags.iter().copied())
                .map(OsString::from)
                .collect();
            let Request::Setup {
                setup,
                yes,
                confirm,
            } = parse(&args).unwrap()
            else {
                unreachable!()
            };
            let error = dispatch(setup, yes, confirm, &trace).unwrap_err();
            assert_eq!(error.status, Status::Refused);
            assert_eq!(error.detail, reason);
        }
        assert!(folder.path().read_dir().unwrap().next().is_none());
    }
}
