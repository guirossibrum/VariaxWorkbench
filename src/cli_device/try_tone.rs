use super::{CommandError, Status};
use crate::{
    device_probe::Consent,
    session_log::{DeviceCheckAuxAction, DeviceCheckAuxEvent, Disposition, Endpoint, Operation},
};
use std::ffi::OsString;

const ACTION: DeviceCheckAuxAction = DeviceCheckAuxAction::TryCurrentTone;

pub(super) fn run(args: &[OsString], trace: &Operation) -> Result<String, CommandError> {
    run_with(args, trace, |unit, trace| {
        super::require_native_devices().map_err(|error| (Disposition::Blocked, error.detail))?;
        #[cfg(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        ))]
        return super::workflow::try_tone::run(
            unit,
            trace,
            super::system_inventory,
            &super::native::Native,
        );
        #[cfg(not(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        )))]
        {
            let _ = (unit, trace);
            Err((
                Disposition::Blocked,
                "this build does not open a device for a tone check; nothing was sent".into(),
            ))
        }
    })
}

pub(super) fn run_with(
    args: &[OsString],
    trace: &Operation,
    execute: impl FnOnce(Option<&str>, &Operation) -> Result<String, (Disposition, String)>,
) -> Result<String, CommandError> {
    let trace = trace.child(Endpoint::Podxt);
    let record = |event, disposition| trace.device_check_aux(ACTION, event, disposition);
    record(DeviceCheckAuxEvent::OpenConsent, Disposition::Applied);
    if args == ["--cancel"] {
        record(
            DeviceCheckAuxEvent::Consent {
                choice: Consent::Cancel,
            },
            Disposition::Cancelled,
        );
        trace.finished(false);
        return Err(CommandError::cancelled("PODxt tone check cancelled."));
    }

    let result = (|| {
        let usage = || {
            CommandError::usage(format!(
                "Usage: variax-workbench {}",
                crate::cli_actions::WorkbenchCommand::DeviceTryCurrentTone
                    .spec()
                    .usage()
            ))
        };
        let mut unit = None;
        let mut yes = false;
        let mut confirm = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--yes") if !yes => yes = true,
                Some("--confirm") if !confirm => confirm = true,
                Some("--unit") if unit.is_none() => {
                    unit = Some(
                        args.next()
                            .and_then(|arg| arg.to_str())
                            .filter(|id| !id.is_empty() && !id.starts_with('-'))
                            .ok_or_else(usage)?,
                    );
                }
                _ => return Err(usage()),
            }
        }
        if yes && confirm {
            Ok(unit)
        } else {
            Err(CommandError::refused(
                "Trying the current tone requires --yes and --confirm.",
            ))
        }
    })();
    let unit = match result {
        Ok(unit) => unit,
        Err(error) => {
            record(
                DeviceCheckAuxEvent::Consent {
                    choice: Consent::No,
                },
                Disposition::Blocked,
            );
            trace.finished(false);
            return Err(error);
        }
    };
    record(
        DeviceCheckAuxEvent::Consent {
            choice: Consent::Yes,
        },
        Disposition::Accepted,
    );
    let result = execute(unit, &trace);
    if let Err((disposition, _)) = &result
        && *disposition == Disposition::Blocked
    {
        record(DeviceCheckAuxEvent::WorkerAdmission, Disposition::Blocked);
    }
    trace.finished(result.is_ok());
    result.map_err(|(disposition, detail)| {
        let status = match disposition {
            Disposition::Blocked => Status::Refused,
            Disposition::Cancelled => Status::Cancelled,
            _ => Status::Failed,
        };
        CommandError::new(status, detail)
    })
}
