use super::{super::string_volume::decision, *};
use crate::{
    session_log::{Decision, EditorAction, WidgetInput},
    string_volume::{EditSession, save_store_evidence, store_evidence_path, verify_ram_backup},
};

#[cfg(not(test))]
pub(in crate::cli_device) fn run_native(
    root: &std::path::Path,
    values: [f32; 6],
    store: bool,
    unit: Option<&str>,
    trace: &Trace,
) -> Result<String, CommandError> {
    use super::super::native::Native;
    use crate::string_volume::{StringVolumePolicy, backup_name};
    use variax::string_levels;

    let bridges = discover(trace, system_inventory).map_err(admission_error)?;
    let candidates = list(&bridges).units;
    let index = select_units(Some(DeviceFamily::VariaxWorkbench), unit, &candidates)
        .map_err(admission_error)?[0];
    let bridge = &bridges[index / 2];
    let location = bridge.location.as_ref().ok_or_else(|| {
        CommandError::refused(
            bridge
                .detail
                .clone()
                .unwrap_or_else(|| "The device route is unavailable.".into()),
        )
    })?;
    let backend = Native;
    let lease = backend
        .begin()
        .map_err(|error| CommandError::new(error.state.status(), error.detail))?;
    let stopping = || backend.stopping();
    let result = trace.observe_device(|| {
        backend.with_link(&lease, location, ProductProfile::Variax600, trace, |link| {
            let mut log = trace.clone();
            let mut session = Session::new(link, &StringVolumePolicy, &mut log);
            session.log_packets = false;
            let name = backup_name().map_err(Failure::refused)?;
            if stopping() {
                return Err(Failure::cancelled());
            }
            string_levels::with_temporary_edit(&mut session, root, &name, |edit| {
                apply(edit, values, store, trace, &stopping, |backup| {
                    wait_for_close(backup, &stopping)
                })
                .map_err(|error| format!("{error} RAM backup: {}", edit.backup_folder().display()))
            })
            .map_err(incomplete)
        })
    });
    match result {
        Ok(Outcome::Restored(backup)) => Ok(format!(
            "Original string levels retained or restored in RAM. Backup: {}",
            backup.display()
        )),
        Ok(Outcome::Stored { backup, words }) => Ok(format!(
            "Store request sent. Flash persistence is unverified. RAM before request: {words:06X?}. Evidence: {}. Starting backup: {}",
            store_evidence_path(&backup).display(),
            backup.display()
        )),
        Ok(Outcome::Cancelled(backup)) => Err(CommandError::cancelled(format!(
            "String Volume Setup cancelled. Original string levels retained or restored in RAM. Backup: {}",
            backup.display()
        ))),
        Err(error) => Err(CommandError::new(error.state.status(), error.detail)),
    }
}

#[cfg(not(test))]
fn wait_for_close(backup: &std::path::Path, stopping: &dyn Fn() -> bool) -> Result<(), String> {
    use std::io::{self, BufRead, Write};
    use std::os::fd::AsRawFd;
    writeln!(
        io::stderr().lock(),
        "String levels verified in RAM. Backup: {}. Press Enter or Ctrl+C to close and restore.",
        backup.display()
    )
    .map_err(|error| format!("Cannot show String Volume Setup prompt: {error}"))?;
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
        for (index, (old, new)) in old_values.into_iter().zip(values).enumerate() {
            if old != new {
                preview.variax_editor(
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
