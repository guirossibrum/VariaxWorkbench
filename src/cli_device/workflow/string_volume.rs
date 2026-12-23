use super::{
    super::string_volume::{Setup, decision},
    *,
};
use crate::{
    session_log::{Decision, EditorAction, WidgetInput},
    string_volume::{EditSession, save_store_evidence, store_evidence_path, verify_ram_backup},
};

#[cfg(not(test))]
pub(in crate::cli_device) fn run_native(
    setup: Setup,
    trace: &Trace,
) -> Result<String, CommandError> {
    use super::super::native::Native;
    run_with_backend(
        setup,
        trace,
        &Native,
        system_inventory,
        |bridge| {
            crate::string_volume::route_supported(crate::cli_device::declared_route(
                ProductProfile::Variax600,
                bridge.standalone_variax,
            ))
        },
        || {
            #[cfg(windows)]
            return super::super::native::StringVolumeCancellation::install()
                .map_err(CommandError::refused);
            #[cfg(not(windows))]
            Ok(())
        },
        wait_for_close,
    )
}

fn run_with_backend<B: Backend, C>(
    setup: Setup,
    trace: &Trace,
    backend: &B,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
    eligible: impl Fn(&Bridge) -> bool,
    install_cancel: impl FnOnce() -> Result<C, CommandError>,
    wait: impl Fn(std::fmt::Arguments<'_>, &dyn Fn() -> bool) -> Result<(), String>,
) -> Result<String, CommandError> {
    use crate::string_volume::{StringVolumePolicy, backup_name, check_editor_identity};
    use variax::string_levels;

    let Setup {
        evidence,
        values,
        store,
        unit,
    } = setup;
    let mut bridges = discover(trace, inventory).map_err(admission_error)?;
    bridges.retain(eligible);
    let candidates = list(&bridges).units;
    let index = select_units(
        Some(DeviceFamily::VariaxWorkbench),
        unit.as_deref(),
        &candidates,
    )
    .map_err(admission_error)?[0];
    let bridge = crate::cli_device::bridge_for(&bridges, index);
    let location = bridge.location.as_ref().ok_or_else(|| {
        CommandError::refused(
            bridge
                .detail
                .clone()
                .unwrap_or_else(|| "The device route is unavailable.".into()),
        )
    })?;
    let lease = backend
        .begin()
        .map_err(|error| CommandError::new(error.state.status(), error.detail))?;
    let _cancel = install_cancel()?;
    let stopping = || backend.stopping();
    let result = trace.observe_device(|| {
        backend.with_status_link(&lease, location, ProductProfile::Variax600, trace, |link| {
            let mut log = trace.clone();
            let mut session = Session::new(link, &StringVolumePolicy, &mut log);
            session.log_packets = false;
            if stopping() {
                return Err(Failure::cancelled());
            }
            if let Some(root) = evidence.as_deref() {
                let values = values
                    .ok_or_else(|| Failure::refused("Specify six levels for the owner test."))?;
                let name = backup_name().map_err(Failure::refused)?;
                string_levels::with_temporary_edit(&mut session, root, &name, |edit| {
                    apply(edit, values, store, trace, &stopping, |backup| {
                        wait(
                            format_args!(
                                "String levels verified in RAM. Backup: {}.",
                                backup.display()
                            ),
                            &stopping,
                        )
                    })
                    .map_err(|error| {
                        format!("{error} RAM backup: {}", edit.backup_folder().display())
                    })
                })
                .map(RunOutcome::Evidence)
                .map_err(incomplete)
            } else {
                string_levels::with_editor_dialog_checked(
                    &mut session,
                    |identity| check_editor_identity(identity, None),
                    |dialog, starting| {
                        apply_editor(
                            values,
                            starting,
                            store,
                            trace,
                            &stopping,
                            &mut |action| match action {
                                EditorRequest::Preview(values) => dialog.preview(values),
                                EditorRequest::Store => {
                                    run_if_unlocked(Gate::StoreRestore, || dialog.request_store())
                                }
                                EditorRequest::Cancel => dialog.cancel(),
                            },
                            |starting| {
                                wait(
                                    format_args!("Starting levels (E A D G B E): {starting:.3?}."),
                                    &stopping,
                                )
                            },
                        )
                    },
                )
                .map_err(incomplete)
            }
        })
    });
    match result {
        Ok(RunOutcome::Evidence(Outcome::Restored(backup))) => Ok(format!(
            "Original string levels retained or restored in RAM. Backup: {}",
            backup.display()
        )),
        Ok(RunOutcome::Evidence(Outcome::Stored { backup, words })) => Ok(format!(
            "Store request sent. Flash persistence is unverified. RAM before request: {words:06X?}. Evidence: {}. Starting backup: {}",
            store_evidence_path(&backup).display(),
            backup.display()
        )),
        Ok(RunOutcome::Evidence(Outcome::Cancelled(backup))) => {
            Err(CommandError::cancelled(format!(
                "String Volume Setup cancelled. Original string levels retained or restored in RAM. Backup: {}",
                backup.display()
            )))
        }
        Ok(RunOutcome::Stored(starting)) => Ok(format!(
            "Starting levels (E A D G B E): {starting:.3?}. Store request sent. Flash persistence is unverified."
        )),
        Ok(RunOutcome::Restored) => Ok("Starting string levels restored.".into()),
        Ok(RunOutcome::Cancelled) => Err(CommandError::cancelled(
            "String Volume Setup cancelled. Starting levels restored.",
        )),
        Err(error) => Err(CommandError::new(error.state.status(), error.detail)),
    }
}

#[cfg(not(test))]
fn wait_for_close(
    message: std::fmt::Arguments<'_>,
    stopping: &dyn Fn() -> bool,
) -> Result<(), String> {
    use std::io::{self, Write};
    writeln!(
        io::stderr().lock(),
        "{message} Press Enter or Ctrl+C to close and restore."
    )
    .map_err(|error| format!("Cannot show String Volume Setup prompt: {error}"))?;
    wait_for_close_input(stopping)
}

#[cfg(all(not(test), unix))]
fn wait_for_close_input(stopping: &dyn Fn() -> bool) -> Result<(), String> {
    use std::io::{self, BufRead};
    use std::os::fd::AsRawFd;

    let input = io::stdin();
    let mut input = input.lock();
    let mut poll = libc::pollfd {
        fd: input.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    while !stopping() {
        // Bound the wait so a signal arriving just before poll still lets
        // the same thread restore RAM and release the owned link promptly.
        match unsafe { libc::poll(&mut poll, 1, 100) } {
            0 => {}
            -1 if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => {}
            -1 => {
                return Err(format!(
                    "Cannot wait for String Volume Setup input: {}",
                    io::Error::last_os_error()
                ));
            }
            _ => match input.fill_buf() {
                Ok(bytes) => {
                    let used = bytes.len();
                    input.consume(used);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    return Err(format!("Cannot read String Volume Setup input: {error}"));
                }
            },
        }
    }
    Ok(())
}

#[cfg(all(not(test), windows))]
fn wait_for_close_input(stopping: &dyn Fn() -> bool) -> Result<(), String> {
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Duration;

    // The reader owns only stdin. The caller retains the device and can restore
    // its levels and release it after Ctrl+C even while stdin is blocked.
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("string-volume-input".into())
        .spawn(move || {
            let result = std::io::stdin().read_line(&mut String::new());
            let _ = sender.send(result);
        })
        .map_err(|error| format!("Cannot wait for String Volume Setup input: {error}"))?;
    while !stopping() {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(_)) => return Ok(()),
            Ok(Err(error)) => {
                return Err(format!("Cannot read String Volume Setup input: {error}"));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err("String Volume Setup input stopped unexpectedly.".into());
            }
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum RunOutcome {
    Stored([f32; 6]),
    Restored,
    Cancelled,
    Evidence(Outcome),
}

#[derive(Debug, PartialEq)]
enum EditorRequest {
    Preview([f32; 6]),
    Store,
    Cancel,
}

fn apply_editor(
    values: Option<[f32; 6]>,
    starting: [f32; 6],
    store: bool,
    trace: &Trace,
    stopping: &dyn Fn() -> bool,
    request: &mut impl FnMut(EditorRequest) -> Result<(), String>,
    wait: impl FnOnce([f32; 6]) -> Result<(), String>,
) -> Result<RunOutcome, String> {
    if !stopping()
        && let Some(values) = values.filter(|values| *values != starting)
    {
        let preview = trace.child(Endpoint::Variax);
        log_level_changes(&preview, starting, values);
        preview.variax_editor(EditorAction::StringPreview, Disposition::Accepted);
        let result = preview.observe_device(|| request(EditorRequest::Preview(values)));
        preview.variax_editor(
            EditorAction::StringPreview,
            if result.is_ok() {
                Disposition::Applied
            } else {
                Disposition::Failed
            },
        );
        result?;
    }
    if store && !stopping() {
        decision(trace, Decision::Confirm, Disposition::Accepted);
        request(EditorRequest::Store)?;
        return Ok(RunOutcome::Stored(starting));
    }
    let waited = if stopping() { Ok(()) } else { wait(starting) };
    decision(trace, Decision::Cancel, Disposition::Cancelled);
    request(EditorRequest::Cancel)?;
    waited?;
    Ok(if stopping() {
        RunOutcome::Cancelled
    } else {
        RunOutcome::Restored
    })
}

fn log_level_changes(trace: &Trace, old_values: [f32; 6], values: [f32; 6]) {
    for (index, (old, new)) in old_values.into_iter().zip(values).enumerate() {
        if old != new {
            trace.variax_editor(
                EditorAction::StringLevel {
                    string: index as u8,
                    old: f64::from(old),
                    new: f64::from(new),
                    input: WidgetInput::Other,
                },
                Disposition::Queued,
            );
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Restored(PathBuf),
    Cancelled(PathBuf),
    Stored { backup: PathBuf, words: [u32; 6] },
}

fn apply(
    edit: &mut impl EditSession,
    values: [f32; 6],
    store: bool,
    trace: &Trace,
    stopping: &dyn Fn() -> bool,
    wait: impl FnOnce(&std::path::Path) -> Result<(), String>,
) -> Result<Outcome, String> {
    let original = edit.original();
    let backup = edit.backup_folder().to_owned();
    verify_ram_backup(&backup, original)?;
    if !stopping() {
        let preview = trace.child(Endpoint::Variax);
        let old_values = original.workbench_levels();
        log_level_changes(&preview, old_values, values);
        let levels = if old_values == values {
            original
        } else {
            original.with_workbench_levels(values)?
        };
        let verified = if levels == original {
            preview.variax_editor(EditorAction::StringPreview, Disposition::NoOp);
            original
        } else {
            preview.variax_editor(EditorAction::StringPreview, Disposition::Accepted);
            let result = preview.observe_device(|| edit.set_ram(levels));
            preview.variax_editor(
                EditorAction::StringPreview,
                if result.is_ok() {
                    Disposition::Applied
                } else {
                    Disposition::Failed
                },
            );
            result?
        };
        if store && !stopping() {
            decision(trace, Decision::Confirm, Disposition::Accepted);
            save_store_evidence(&backup, verified)?;
            if !stopping() {
                decision(trace, Decision::Write, Disposition::Accepted);
                let request = edit.request_store()?;
                return Ok(Outcome::Stored {
                    backup,
                    words: request.ram_before_request.wire_words(),
                });
            }
        }
        if !store && !stopping() {
            wait(&backup)?;
        }
    }
    decision(trace, Decision::Cancel, Disposition::Cancelled);
    edit.restore_ram()?;
    Ok(if stopping() {
        Outcome::Cancelled(backup)
    } else {
        Outcome::Restored(backup)
    })
}

#[cfg(test)]
mod tests;
