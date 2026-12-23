use super::*;

use podxt::PreparedStore;
#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
use variax_workbench::session_log::PodxtStoreOutcome;

pub enum Transaction {
    Store {
        prepared: Vec<PreparedStore>,
        current: Option<Box<podxt::EditorSyncCurrent>>,
    },
    Revert(Vec<Location>),
    Backup(PathBuf),
}

pub(super) struct Completion {
    pub(super) entries: Vec<StoredTone>,
    pub(super) selection: Option<podxt::EditorSyncSelection>,
    pub(super) result: Result<(), String>,
}

pub(super) struct Worker {
    pub(super) device: detection::DeviceKey,
    pub(super) log: CommandLog,
    stop: Arc<AtomicBool>,
    pub(super) progress: Arc<std::sync::atomic::AtomicUsize>,
    thread: Option<std::thread::JoinHandle<Result<Completion, String>>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Worker {
    pub(super) fn start(
        device: detection::DeviceKey,
        transaction: Transaction,
        reply_pending: Arc<AtomicBool>,
        log: CommandLog,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let endpoint = device.clone();
        let operation = log.operation.clone();
        let stopping = Arc::clone(&stop);
        let progressed = Arc::clone(&progress);
        let repaint = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("podxt-locker".into())
            .spawn(move || {
                let result = run(
                    &endpoint,
                    transaction,
                    &reply_pending,
                    &stopping,
                    &progressed,
                    &operation,
                );
                repaint.request_repaint();
                result
            })
            .map_err(|error| format!("Could not start the PODxt Locker transaction. {error}"))?;
        Ok(Self {
            device,
            log,
            stop,
            progress,
            thread: Some(thread),
        })
    }

    pub(super) fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }

    pub(super) fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) -> Option<Result<Completion, String>> {
        if !self.thread.as_ref().expect("Locker worker").is_finished() {
            ctx.request_repaint_after(REPAINT_WHILE_READING);
            return None;
        }
        Some(
            self.thread
                .take()
                .expect("Locker worker")
                .join()
                .unwrap_or_else(|_| Err("The PODxt Locker worker stopped unexpectedly.".into())),
        )
    }
}

#[cfg(all(
    not(test),
    any(
        target_os = "linux",
        target_os = "macos",
        all(windows, feature = "usb")
    )
))]
fn run(
    device: &detection::DeviceKey,
    transaction: Transaction,
    reply_pending: &AtomicBool,
    stop: &AtomicBool,
    progress: &std::sync::atomic::AtomicUsize,
    log: &TraceOperation,
) -> Result<Completion, String> {
    let stopping = || stop.load(Ordering::Acquire);
    log.observe_device(|| {
        let lock =
            || line6_devices::device_lock::DeviceLock::acquire().map_err(|error| error.to_string());
        let link = |rig: &line6_devices::device_lock::DeviceLock,
                    run: RunOnLink<'_, Completion>| {
            #[cfg(target_os = "linux")]
            {
                let _ = rig;
                let (path, address) = device
                    .attachment
                    .usb_location()
                    .ok_or("The verified PODxt Live USB attachment is no longer available.")?;
                let source = variax_workbench::device_probe::LinuxSysfs::new();
                if source.usb_device_address(path) != Some(address) {
                    return Err("The PODxt Live USB attachment changed.".into());
                }
                with_owned_linux_link(
                    open_platform(device, stopping)?,
                    reply_pending,
                    run,
                    |link| checked_release(Some(log), || link.finish()),
                )
            }
            #[cfg(any(target_os = "macos", all(windows, feature = "usb")))]
            with_verified_platform_link(device, rig, reply_pending, Some(log), run)
        };
        match transaction {
            Transaction::Store { prepared, current } => {
                if !hardware_gates::podxt_replacement_store_approved() {
                    return Err(hardware_gates::PODXT_STORE_APPROVAL_REQUIRED.into());
                }
                hardware_gates::run_podxt_store(|| {
                    with_session(
                        stopping,
                        reply_pending,
                        lock,
                        link,
                        hardware_gates::PodxtLockerStorePolicy,
                        Some(log.clone()),
                        |session| {
                            sync_on(
                                session,
                                prepared,
                                current.map(|current| *current),
                                reply_pending,
                                stopping,
                                log,
                            )
                        },
                    )
                })
            }
            operation => hardware_gates::run_if_unlocked(Gate::FullBackupRead, || {
                let (slots, backup): (Vec<_>, _) = match operation {
                    Transaction::Revert(slots) => (slots, None),
                    Transaction::Backup(path) => {
                        (Location::all(&BankKind::ALL).collect(), Some(path))
                    }
                    Transaction::Store { .. } => unreachable!(),
                };
                let completion = with_session(
                    stopping,
                    reply_pending,
                    lock,
                    link,
                    variax_workbench::device_stream::PodxtEditorReadPolicy(ReadCommand::Library),
                    Some(log.clone()),
                    |session| {
                        let mut entries = Vec::new();
                        let result = track_reply(reply_pending, |outstanding| {
                            podxt::read_editor_slots(
                                session,
                                slots,
                                stopping,
                                outstanding,
                                |entry| {
                                    entries.push(entry);
                                    progress.store(entries.len(), Ordering::Release);
                                },
                            )
                        });
                        Ok(Completion {
                            entries,
                            selection: None,
                            result,
                        })
                    },
                )?;
                if let Some(path) = backup {
                    completion.result?;
                    let library = completion
                        .entries
                        .into_iter()
                        .map(|tone| (tone.location.address(), tone.tone))
                        .collect();
                    LockerDrafts::default()
                        .bundle(&library)?
                        .save_copy(&path)
                        .map_err(|error| error.detail())?;
                    Ok(Completion {
                        entries: Vec::new(),
                        selection: None,
                        result: Ok(()),
                    })
                } else {
                    Ok(completion)
                }
            }),
        }
    })
}

#[cfg(any(
    test,
    target_os = "linux",
    target_os = "macos",
    all(windows, feature = "usb")
))]
fn sync_on(
    session: &mut MidiSession<'_, &mut dyn Link>,
    prepared: Vec<PreparedStore>,
    current: Option<podxt::EditorSyncCurrent>,
    reply_pending: &AtomicBool,
    stopping: impl Fn() -> bool,
    log: &TraceOperation,
) -> Result<Completion, String> {
    use podxt::EditorBlockResult;

    let outcome = track_reply(reply_pending, |outstanding| {
        *outstanding = true;
        let outcome =
            podxt::store_editor_block(session, prepared, &podxt::StoreControl::default(), stopping);
        *outstanding = matches!(outcome, Ok(EditorBlockResult::Unknown { .. }));
        outcome
    })?;
    match outcome {
        EditorBlockResult::Acknowledged(entries) => {
            for entry in &entries {
                log.podxt_store(entry.location, PodxtStoreOutcome::Acknowledged);
            }
            let selection = current
                .map(|current| podxt::reselect_after_editor_sync(session, current, &entries))
                .transpose();
            Ok(match selection {
                Ok(selection) => Completion {
                    entries,
                    selection,
                    result: Ok(()),
                },
                Err(error) => Completion {
                    entries,
                    selection: None,
                    result: Err(format!(
                        "The store was acknowledged. Could not reselect the current patch. {error}"
                    )),
                },
            })
        }
        EditorBlockResult::Unknown { slots, reason } => {
            for slot in slots {
                log.podxt_store(slot, PodxtStoreOutcome::SlotStateUnknown);
            }
            Err(format!("PODxt slot state unknown. {reason}"))
        }
    }
}

#[cfg(any(
    test,
    not(any(
        target_os = "linux",
        target_os = "macos",
        all(windows, feature = "usb")
    ))
))]
fn run(
    _: &detection::DeviceKey,
    transaction: Transaction,
    _: &AtomicBool,
    _: &AtomicBool,
    _: &std::sync::atomic::AtomicUsize,
    _: &TraceOperation,
) -> Result<Completion, String> {
    match transaction {
        Transaction::Store { prepared, current } => drop((prepared, current)),
        Transaction::Revert(slots) => drop(slots),
        Transaction::Backup(path) => drop(path),
    }
    Err("PODxt Locker device access is unavailable in this build.".into())
}

#[cfg(test)]
mod tests;
