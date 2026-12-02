//! Terminal presentation of the shared first-connection library backup offer.

use super::*;
use crate::session_log::{DeviceCheckAuxAction, DeviceCheckAuxEvent, Disposition, Operation};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Choice {
    Backup(PathBuf),
    Skip,
}

/// Parse the startup decision independently of each command's own consent flags.
pub(super) fn extract_choice(
    args: &[OsString],
) -> Result<(Vec<OsString>, Option<Choice>), CommandError> {
    let mut rest = Vec::new();
    let mut choice = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let selection = match arg.to_str() {
            Some("--skip-startup-backup") => Choice::Skip,
            Some("--startup-backup") => {
                let folder = args
                    .next()
                    .filter(|value| {
                        !value.is_empty() && !value.as_encoded_bytes().starts_with(b"-")
                    })
                    .ok_or_else(|| CommandError::usage("Use --startup-backup DIRECTORY."))?;
                Choice::Backup(folder.into())
            }
            _ => {
                rest.push(arg.clone());
                continue;
            }
        };
        if choice.replace(selection).is_some() {
            return Err(CommandError::usage(
                "Choose either --startup-backup DIRECTORY or --skip-startup-backup once.",
            ));
        }
    }
    Ok((rest, choice))
}

pub(super) fn family_action(family: &str) -> DeviceCheckAuxAction {
    match family {
        "variax" => DeviceCheckAuxAction::VariaxBackup,
        "podxt" => DeviceCheckAuxAction::PodxtBackup,
        _ => unreachable!("supported library backup family"),
    }
}

pub(super) fn remember(
    root: &Path,
    family: &str,
    accepted: bool,
    trace: &Operation,
) -> Result<(), CommandError> {
    let action = family_action(family);
    trace.device_check_aux(
        action,
        DeviceCheckAuxEvent::StartupSelection { selected: accepted },
        Disposition::Applied,
    );
    let saved = crate::remember_startup_backup_offer(root, &[(family, accepted)]);
    trace.device_check_aux(
        action,
        DeviceCheckAuxEvent::StartupChoice { accepted },
        match (&saved, accepted) {
            (Err(_), _) => Disposition::Failed,
            (Ok(()), true) => Disposition::Accepted,
            (Ok(()), false) => Disposition::Cancelled,
        },
    );
    saved.map_err(CommandError::refused)
}

#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
pub(super) fn run<B: super::workflow::Backend>(
    request: &Request,
    trace: &Operation,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
    root: Option<&Path>,
    choose: impl FnMut(&UnitReport) -> Result<Option<Choice>, CommandError>,
) -> Result<Report, CommandError> {
    let mut observed = Vec::new();
    let mut report = super::workflow::run(
        request,
        trace,
        || {
            let bridges = inventory()?;
            observed.clone_from(&bridges);
            Ok(bridges)
        },
        backend,
    );
    if !request.action.is_backup()
        && let Some(root) = root
    {
        offer(
            request.startup_backup.as_ref(),
            &mut report,
            root,
            trace,
            choose,
            |backup, trace| {
                // Reuse the verified attachment coordinates. The native opener
                // checks that the attachment is still current before opening it.
                super::workflow::run(backup, trace, || Ok(observed.clone()), backend)
            },
        )?;
    }
    Ok(report)
}

#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
fn offer(
    decision: Option<&Choice>,
    report: &mut Report,
    root: &Path,
    trace: &Operation,
    mut choose: impl FnMut(&UnitReport) -> Result<Option<Choice>, CommandError>,
    mut backup: impl FnMut(&Request, &Operation) -> Report,
) -> Result<(), CommandError> {
    if report
        .units
        .iter()
        .any(|unit| matches!(unit.state, State::CleanupFailed | State::Cancelled))
    {
        return Ok(());
    }
    // Report rows describe the exact units that passed identity and checked
    // release. A parent verified solely to reach a guitar is not a selected unit.
    for unit in &mut report.units {
        if unit.state != State::Verified {
            continue;
        }
        let family = match unit.family {
            "variax" => DeviceFamily::VariaxWorkbench,
            "podxt" => DeviceFamily::PodXt,
            _ => continue,
        };
        if !super::workflow::backup::offered(Some(family), false)
            || crate::startup_backup_decided(root, unit.family)
        {
            continue;
        }
        let action = family_action(unit.family);
        let trace = trace.child(action.endpoint());
        trace.device_check_aux(
            action,
            DeviceCheckAuxEvent::StartupOffer,
            Disposition::Accepted,
        );
        let choice = match decision {
            Some(choice) => Some(choice.clone()),
            None => choose(unit)?,
        };
        let Some(choice) = choice else {
            continue;
        };
        remember(
            root,
            unit.family,
            matches!(choice, Choice::Backup(_)),
            &trace,
        )?;
        let Choice::Backup(destination) = choice else {
            continue;
        };
        let mut request = Request::new(Action::Backup, Some(family));
        request.unit = Some(unit.id.clone());
        request.output = Some(destination);
        request.yes = true;
        let result = backup(&request, &trace);
        let status = result.status();
        if let Some(backup_unit) = result.units.into_iter().next() {
            unit.backup = backup_unit.backup;
            unit.detail = backup_unit.detail;
            unit.state = backup_unit.state;
        }
        if let Some(mut error) = result.error {
            error.status = status;
            if unit.detail.is_none() {
                unit.detail = Some(error.detail.clone());
            }
            report.error = Some(error);
            break;
        }
    }
    Ok(())
}

#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
pub(super) fn run_stream<B: super::workflow::Backend>(
    request: &Request,
    trace: &Operation,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    backend: &B,
    root: Option<&Path>,
    choose: impl FnMut(&UnitReport) -> Result<Option<Choice>, CommandError>,
    mut emit: impl FnMut(&str, super::workflow::stream::Event) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    if let Some((root, family)) = root.zip(request.family)
        && request.yes
        && request.follow_draft.is_none()
        && super::workflow::backup::offered(Some(family), false)
        && !crate::startup_backup_decided(root, family_id(family))
    {
        // A backup uses its own checked connection and may change the playing
        // preset. Resolve the choice before the streaming link is opened.
        let mut verification = Request::new(Action::Status, Some(family));
        verification.unit = request.unit.clone();
        verification.yes = true;
        verification.startup_backup = request.startup_backup.clone();
        let mut observed = Vec::new();
        let report = run(
            &verification,
            trace,
            || {
                observed = inventory()?;
                Ok(observed.clone())
            },
            backend,
            Some(root),
            choose,
        )?;
        if let Some((id, backup)) = report.units.iter().find_map(|unit| {
            unit.backup
                .as_ref()
                .map(|backup| (unit.id.as_str(), backup))
        }) {
            emit(
                id,
                super::workflow::stream::Event::Backup {
                    path: backup.path.clone(),
                    complete: backup.complete,
                    captured_entries: backup.captured_entries,
                },
            )?;
        }
        let status = report.status();
        if let Some(mut error) = report.error {
            error.status = status;
            return Err(error);
        }
        return super::workflow::stream::run(request, trace, || Ok(observed), backend, emit);
    }
    super::workflow::stream::run(request, trace, inventory, backend, emit)
}

#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
pub(super) fn after_verified<B: super::workflow::Backend>(
    family: DeviceFamily,
    bridge: &Bridge,
    root: &Path,
    trace: &Operation,
    decision: Option<&Choice>,
    backend: &B,
    choose: impl FnMut(&UnitReport) -> Result<Option<Choice>, CommandError>,
) -> Result<Option<Report>, CommandError> {
    let mut report = super::list(std::slice::from_ref(bridge));
    report.units.retain(|unit| unit.family == family_id(family));
    let Some(unit) = report.units.first_mut() else {
        return Ok(None);
    };
    unit.state = State::Verified;
    offer(
        decision,
        &mut report,
        root,
        trace,
        choose,
        |request, trace| super::workflow::run(request, trace, || Ok(vec![bridge.clone()]), backend),
    )?;
    Ok(
        (report.error.is_some() || report.units.iter().any(|unit| unit.backup.is_some()))
            .then_some(report),
    )
}

#[cfg(all(
    not(test),
    feature = "usb",
    any(target_os = "linux", target_os = "macos")
))]
pub(super) fn publish_alternate(report: Option<Report>) -> Result<(), CommandError> {
    if let Some(report) = report {
        eprintln!("{}", report.render(false)?);
        let status = report.status();
        if let Some(mut error) = report.error {
            error.status = status;
            return Err(error.reported());
        }
    }
    Ok(())
}

#[cfg(all(
    not(test),
    feature = "usb",
    any(target_os = "linux", target_os = "macos")
))]
pub(super) fn choose_at_terminal(
    unit: &UnitReport,
    json: bool,
) -> Result<Option<Choice>, CommandError> {
    use std::io::{self, IsTerminal};

    let interactive = !json && io::stdin().is_terminal() && io::stderr().is_terminal();
    let mut errors = io::stderr().lock();
    if !interactive {
        return prompt(unit, None::<&mut io::StdinLock<'_>>, &mut errors);
    }
    prompt(unit, Some(&mut io::stdin().lock()), &mut errors)
}

#[cfg(all(feature = "usb", any(target_os = "linux", target_os = "macos")))]
pub(super) fn prompt(
    unit: &UnitReport,
    input: Option<&mut impl std::io::BufRead>,
    output: &mut impl std::io::Write,
) -> Result<Option<Choice>, CommandError> {
    let io_error = |error: std::io::Error| format!("Startup backup prompt: {error}");
    let Some(input) = input else {
        writeln!(
            output,
            "First connection to {} ({}). To back up or skip, run device status --unit {} --yes with --startup-backup DIRECTORY or --skip-startup-backup.",
            unit.model, unit.id, unit.id,
        )
        .map_err(io_error)?;
        return Ok(None);
    };
    write!(
        output,
        "Back up the {} library? [y/n, Enter to decide later] ",
        unit.model
    )
    .and_then(|()| output.flush())
    .map_err(io_error)?;
    let mut answer = String::new();
    input.read_line(&mut answer).map_err(io_error)?;
    match answer.trim().to_ascii_lowercase().as_str() {
        "n" | "no" => Ok(Some(Choice::Skip)),
        "y" | "yes" => {
            if unit.family == "variax" {
                writeln!(output, "The guitar changes presets while it is backed up.")
                    .map_err(io_error)?;
            }
            write!(
                output,
                "Backup destination folder [Enter to decide later]: "
            )
            .and_then(|()| output.flush())
            .map_err(io_error)?;
            answer.clear();
            input.read_line(&mut answer).map_err(io_error)?;
            let path = answer.trim();
            Ok((!path.is_empty()).then(|| Choice::Backup(path.into())))
        }
        _ => Ok(None),
    }
}
