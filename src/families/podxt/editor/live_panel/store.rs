use super::*;
use diagnostics::{PodxtCommandInput, PodxtSelection};
use podxt::{ConfirmedStore, PreparedStore, StoreControl, StoreResult, StoreSource};
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
use variax_workbench::session_log::PodxtStoreOutcome;

// #222 implements this path offline. The owner's separate store decision
// is required before the native entry point can open the rig.
const STORE_OWNER_APPROVED: bool = false;

const SETUP_STORE_OWNER_APPROVED: bool = false;
const SYNC_OWNER_APPROVED: bool = false;

#[derive(Clone, Copy)]
enum StoreStage {
    Tone,
    Setup,
    Sync,
}

#[derive(Clone, Copy)]
pub(super) enum StoreView<'a> {
    Original,
    Current,
    Sync(&'a CommandLog),
}

impl StoreStage {
    fn original(bank: BankKind) -> Self {
        match bank {
            BankKind::Tones => Self::Tone,
            BankKind::AmpSetups | BankKind::FxSetups => Self::Setup,
        }
    }

    fn approved(self) -> bool {
        STORE_OWNER_APPROVED
            && match self {
                Self::Tone => true,
                Self::Setup => SETUP_STORE_OWNER_APPROVED,
                Self::Sync => SYNC_OWNER_APPROVED,
            }
    }
}

#[derive(Default)]
pub(super) struct StorePanel {
    index: u16,
    bank: usize,
    prepared: Option<(StoreStage, PreparedStore)>,
    typed: String,
    typed_draft: Option<TraceOperation>,
    worker: Option<StoreWorker>,
    status: Option<String>,
    #[cfg(test)]
    pub(super) scripts: std::collections::VecDeque<TestStore>,
    #[cfg(test)]
    pub(super) typed_rect: Option<egui::Rect>,
}

#[cfg(test)]
pub(super) type TestStore = Box<
    dyn FnOnce(
            ConfirmedStore,
            &StoreControl,
            &AtomicBool,
            &TraceOperation,
        ) -> Result<StoreCompletion, String>
        + Send,
>;

#[derive(Debug)]
pub(super) struct StoreCompletion {
    outcome: StoreResult,
    release_failure: Option<String>,
}

impl StoreCompletion {
    #[cfg(any(test, target_os = "macos"))]
    fn released(outcome: StoreResult) -> Self {
        Self {
            outcome,
            release_failure: None,
        }
    }

    fn status(&self) -> String {
        let mut status = match &self.outcome {
            StoreResult::Verified { slot, .. } => format!(
                "Slot {} acknowledged and verified byte for byte.",
                slot.slot_name()
            ),
            StoreResult::SlotStateUnknown { reason, .. } if self.release_failure.is_some() => {
                format!("Slot state unknown. {reason}")
            }
            StoreResult::SlotStateUnknown { slot, reason } => {
                format!("Slot {} state unknown. {reason}", slot.slot_name())
            }
        };
        if let Some(release) = &self.release_failure {
            status.push(' ');
            status.push_str(release);
        }
        status
    }
}

struct StoreWorker {
    log: CommandLog,
    device: detection::DeviceKey,
    control: Arc<StoreControl>,
    thread: Option<std::thread::JoinHandle<Result<StoreCompletion, String>>>,
}

impl Drop for StoreWorker {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
struct StorePolicy;

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl GatePolicy for StorePolicy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::PodxtIdentity => !hardware_gates::is_locked(Gate::CurrentSettingsRead),
            Operation::PodxtLibraryRead => !hardware_gates::is_locked(Gate::FullBackupRead),
            Operation::PodxtStoreRestore => !hardware_gates::is_locked(Gate::StoreRestore),
            _ => false,
        }
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn store_transaction<'a, G>(
    confirmation: ConfirmedStore,
    control: &'a StoreControl,
    reply_pending: &AtomicBool,
    lock: impl FnOnce() -> Result<G, String>,
    with_link: impl FnOnce(&G, RunOnLink<'a, StoreResult>) -> Result<StoreCompletion, String>,
    log: Option<variax_workbench::session_log::Operation>,
) -> Result<StoreCompletion, String> {
    hardware_gates::run_if_unlocked(Gate::StoreRestore, || {
        hardware_gates::run_if_unlocked(Gate::FullBackupRead, || {
            with_session(
                || control.cancelled(),
                reply_pending,
                lock,
                with_link,
                StorePolicy,
                log.clone(),
                move |session| {
                    let outcome = podxt::store_tone(session, confirmation, control);
                    if let Some(log) = log {
                        match &outcome {
                            Ok(StoreResult::Verified { slot, .. }) => {
                                log.podxt_store(*slot, PodxtStoreOutcome::Verified);
                            }
                            Ok(StoreResult::SlotStateUnknown { slot, .. }) => {
                                log.podxt_store(*slot, PodxtStoreOutcome::SlotStateUnknown);
                            }
                            Err(_) => {}
                        }
                    }
                    outcome
                },
            )
        })
    })
}

#[cfg(all(not(test), any(target_os = "linux", target_os = "macos")))]
fn platform_store(
    device: &detection::DeviceKey,
    stage: StoreStage,
    confirmation: ConfirmedStore,
    control: &StoreControl,
    reply_pending: &AtomicBool,
    log: &variax_workbench::session_log::Operation,
) -> Result<StoreCompletion, String> {
    if !stage.approved() {
        return Err("This PODxt store stage awaits separate owner approval.".into());
    }
    log.observe_device(|| {
        store_transaction(
            confirmation,
            control,
            reply_pending,
            || line6_devices::device_lock::DeviceLock::acquire().map_err(|error| error.to_string()),
            |rig, run| {
                #[cfg(target_os = "linux")]
                {
                    let _ = rig;
                    with_owned_store_link(
                        open_platform(device)?,
                        reply_pending,
                        run,
                        log,
                        line6_devices::transport::rawmidi::RawMidiLink::finish,
                    )
                }
                #[cfg(target_os = "macos")]
                {
                    with_platform_link(device, rig, reply_pending, Some(log), run)
                        .map(StoreCompletion::released)
                }
            },
            Some(log.clone()),
        )
    })
}

#[cfg(any(test, target_os = "linux"))]
fn with_owned_store_link<L: Link, E: std::fmt::Display>(
    link: L,
    reply_pending: &AtomicBool,
    run: RunOnLink<'_, StoreResult>,
    log: &TraceOperation,
    finish: impl FnOnce(L) -> Result<(), E>,
) -> Result<StoreCompletion, String> {
    let (outcome, release) = run_owned_linux_link(link, reply_pending, run, |link| {
        checked_release(Some(log), || finish(link))
    });
    let release_failure = release.err().map(|error| {
        format!(
            "Device release failed: {error}. Reconnect the PODxt Live before using device actions."
        )
    });
    match outcome {
        Ok(outcome) => Ok(StoreCompletion {
            outcome,
            release_failure,
        }),
        Err(error) => match release_failure {
            Some(release) => Err(format!("{error} {release}")),
            None => Err(error),
        },
    }
}

#[cfg(any(test, not(any(target_os = "linux", target_os = "macos"))))]
fn platform_store(
    _device: &detection::DeviceKey,
    _stage: StoreStage,
    _confirmation: ConfirmedStore,
    _control: &StoreControl,
    _reply_pending: &AtomicBool,
    _log: &variax_workbench::session_log::Operation,
) -> Result<StoreCompletion, String> {
    Err("PODxt store is unavailable in this build.".into())
}

fn admitted(stage: StoreStage) -> bool {
    stage.approved()
        && platform_available()
        && !hardware_gates::is_locked(Gate::StoreRestore)
        && !hardware_gates::is_locked(Gate::FullBackupRead)
        && !hardware_gates::is_locked(Gate::CurrentSettingsRead)
        && !hardware_gates::is_locked(Gate::OsDiscovery)
}

impl StorePanel {
    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    pub(super) fn cancel(&self) {
        if let Some(worker) = &self.worker {
            worker.control.cancel();
        }
    }

    pub(super) fn clear_preparation(&mut self) {
        self.prepared = None;
        self.discard_confirmation_text();
    }

    pub(super) fn discard_confirmation_text(&mut self) {
        if let Some(log) = self.typed_draft.take()
            && !self.typed.is_empty()
        {
            log.podxt_command(
                PodxtAction::DiscardTextDraft,
                PodxtCommandInput::Other,
                Disposition::Applied,
            );
        }
        self.typed.clear();
    }

    pub(super) fn prepare_replacement(
        &mut self,
        directory: &std::path::Path,
        slot: Location,
        tone: podxt::TonePayload,
        original: &podxt::TonePayload,
    ) -> Result<(), String> {
        self.clear_preparation();
        let prepared = podxt::prepare_tone_store(directory, slot, StoreSource::Replacement(tone))?;
        if !prepared.original_matches(original) {
            return Err("The verified backup and the slot used to stage this edit differ.".into());
        }
        self.prepared = Some((StoreStage::Sync, prepared));
        self.status = None;
        Ok(())
    }

    pub(super) fn prepare_current(
        &mut self,
        directory: &std::path::Path,
        slot: Location,
        tone: Option<&EditBuffer>,
    ) -> bool {
        self.clear_preparation();
        let result = tone
            .ok_or("Refresh the current tone before storing.".to_owned())
            .and_then(podxt::TonePayload::from_dump)
            .and_then(|tone| {
                podxt::prepare_tone_store(directory, slot, StoreSource::Replacement(tone))
            });
        self.status = match result {
            Ok(prepared) => {
                // The existing replacement gate is required for current edits too.
                self.prepared = Some((StoreStage::Sync, prepared));
                None
            }
            Err(error) => Some(error),
        };
        self.prepared.is_some()
    }

    pub(super) fn detach(&mut self) {
        self.cancel();
        self.clear_preparation();
    }

    fn can_dispatch(&self, stage: StoreStage) -> bool {
        #[cfg(test)]
        if !self.scripts.is_empty() && matches!(stage, StoreStage::Sync) {
            return true;
        }
        admitted(stage)
    }

    fn start(
        &mut self,
        device: &detection::DeviceKey,
        reply_pending: &Arc<AtomicBool>,
        ctx: &egui::Context,
        log: CommandLog,
    ) {
        log.record(Disposition::Accepted);
        if self.busy()
            || reply_pending.load(Ordering::Acquire)
            || !self
                .prepared
                .as_ref()
                .is_some_and(|(stage, _)| self.can_dispatch(*stage))
        {
            log.record(Disposition::Blocked);
            return;
        }
        let Some((stage, prepared)) = self.prepared.take() else {
            return;
        };
        let confirmation = prepared.confirm(&self.typed);
        self.typed.clear();
        self.typed_draft = None;
        let confirmation = match confirmation {
            Ok(confirmation) => confirmation,
            Err(error) => {
                log.result(false);
                self.status = Some(error);
                return;
            }
        };
        let device = device.clone();
        let endpoint = device.clone();
        let control = Arc::new(StoreControl::default());
        let thread_control = Arc::clone(&control);
        let reply_pending = Arc::clone(reply_pending);
        let repaint = ctx.clone();
        let operation = log.operation.clone();
        #[cfg(test)]
        let scripted = self.scripts.pop_front();
        let thread = std::thread::Builder::new()
            .name("podxt-store".into())
            .spawn(move || {
                #[cfg(test)]
                if let Some(run) = scripted {
                    let result = run(confirmation, &thread_control, &reply_pending, &operation);
                    repaint.request_repaint();
                    return result;
                }
                let result = platform_store(
                    &endpoint,
                    stage,
                    confirmation,
                    &thread_control,
                    &reply_pending,
                    &operation,
                );
                repaint.request_repaint();
                result
            });
        match thread {
            Ok(thread) => {
                self.status = None;
                self.worker = Some(StoreWorker {
                    log,
                    device,
                    control,
                    thread: Some(thread),
                });
            }
            Err(error) => {
                log.result(false);
                self.status = Some(format!("Could not start store. No store was sent. {error}"))
            }
        }
    }

    pub(super) fn poll(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<(detection::DeviceKey, Result<podxt::StoredTone, ()>)> {
        let Some(worker) = &self.worker else {
            return None;
        };
        if !worker.thread.as_ref().expect("store worker").is_finished() {
            ctx.request_repaint_after(REPAINT_WHILE_READING);
            return None;
        }
        let mut worker = self.worker.take().expect("finished store worker");
        let result = worker.thread.take().expect("store worker").join();
        self.status = Some(match &result {
            Ok(Ok(completion)) => completion.status(),
            Ok(Err(error)) if worker.control.started() => {
                format!("Slot state unknown. {error}")
            }
            Ok(Err(error)) => error.clone(),
            Err(_) if worker.control.started() => {
                "Slot state unknown. The store worker stopped after dispatch.".into()
            }
            Err(_) => "The store worker stopped before dispatch.".into(),
        });
        let cancelled = worker.control.cancelled()
            && matches!(&result, Ok(Err(error)) if matches!(
                error.as_str(), "PODxt Live operation cancelled." | "The PODxt store was cancelled or already dispatched."
            ));
        let outcome = match result {
            Ok(Ok(StoreCompletion {
                outcome: StoreResult::Verified { slot, tone },
                release_failure: None,
            })) => Ok(podxt::StoredTone {
                location: slot,
                tone,
            }),
            _ => Err(()),
        };
        if cancelled {
            worker.log.finish(Disposition::Cancelled);
        } else {
            worker.log.result(outcome.is_ok());
        }
        Some((worker.device.clone(), outcome))
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        device: Option<&detection::DeviceKey>,
        reply_pending: &Arc<AtomicBool>,
        other_idle: bool,
        view: StoreView<'_>,
    ) {
        ui.collapsing(
            match view {
                StoreView::Original => "Store original to slot",
                StoreView::Current => "Confirm Store to POD",
                StoreView::Sync(_) => "Sync slot confirmation",
            },
            |ui| {
                let stage = if !matches!(view, StoreView::Original) {
                    StoreStage::Sync
                } else {
                    StoreStage::original(BankKind::ALL[self.bank])
                };
                if !stage.approved() {
                    ui.label(
                        "PODxt store is not approved. Backup verification is available offline.",
                    );
                }
                ui.add_enabled_ui(other_idle && !self.busy(), |ui| {
                    if matches!(view, StoreView::Original) {
                        let old_bank = BankKind::ALL[self.bank];
                        let mut bank_input = None;
                        egui::ComboBox::from_label("Destination bank")
                            .selected_text(old_bank.name())
                            .show_ui(ui, |ui| {
                                for (index, bank) in BankKind::ALL.into_iter().enumerate() {
                                    let choice =
                                        ui.selectable_value(&mut self.bank, index, bank.name());
                                    if let Some(input) = diagnostics::click_input(&choice) {
                                        bank_input = Some(input);
                                    }
                                }
                            });
                        let kind = BankKind::ALL[self.bank];
                        if let Some(input) = bank_input {
                            diagnostics::selection(
                                ui.ctx(),
                                PodxtSelection::StoreBank {
                                    old: Some(old_bank),
                                    new: Some(kind),
                                },
                                input,
                                kind != old_bank,
                            );
                        }
                        if kind != old_bank {
                            self.index = 0;
                        }
                        let selected = Location::new(kind, self.index).expect("valid selection");
                        egui::ComboBox::from_label("Destination slot")
                            .selected_text(selected.slot_name())
                            .show_ui(ui, |ui| {
                                for slot in Location::all(&[kind]) {
                                    let choice = ui.selectable_value(
                                        &mut self.index,
                                        slot.index(),
                                        slot.slot_name(),
                                    );
                                    if let Some(input) = diagnostics::click_input(&choice) {
                                        diagnostics::selection(
                                            ui.ctx(),
                                            PodxtSelection::StoreSlot {
                                                old: Some(selected),
                                                new: Some(slot),
                                            },
                                            input,
                                            slot != selected,
                                        );
                                    }
                                }
                            });
                        if self.index != selected.index() || kind != old_bank {
                            self.clear_preparation();
                            self.status = None;
                        }
                        if let Some(input) =
                            diagnostics::click_input(&ui.button("Verify library backup"))
                        {
                            let log =
                                CommandLog::begin(ui.ctx(), PodxtAction::VerifyOriginalStoreBackup)
                                    .with_input(input.into());
                            let destination =
                                Location::new(kind, self.index).expect("valid selection");
                            diagnostics::pick_with_log(
                                services,
                                ui.ctx(),
                                log,
                                PickRequest::Folder,
                                move |editor, folder, _, log| {
                                    let live = &mut editor.live;
                                    let store = &mut live.store;
                                    if live.locker.syncing()
                                        || BankKind::ALL[store.bank] != destination.kind()
                                        || store.index != destination.index()
                                    {
                                        log.record(Disposition::Blocked);
                                        return;
                                    }
                                    store.clear_preparation();
                                    match podxt::prepare_tone_store(
                                        &folder,
                                        destination,
                                        StoreSource::OriginalSlot,
                                    ) {
                                        Ok(prepared) => {
                                            log.result(true);
                                            store.status = None;
                                            store.prepared = Some((
                                                StoreStage::original(destination.kind()),
                                                prepared,
                                            ));
                                        }
                                        Err(error) => {
                                            log.result(false);
                                            store.status = Some(error);
                                        }
                                    }
                                },
                            );
                        }
                    }
                    if let Some((stage, prepared)) = &self.prepared {
                        let phrase = prepared.confirmation();
                        ui.label(format!("Verified backup · {}", prepared.original_name()));
                        ui.label(format!("Candidate · {}", prepared.candidate_name()));
                        ui.label(format!("Type {phrase} to confirm the destination."));
                        let response = ui.text_edit_singleline(&mut self.typed);
                        #[cfg(test)]
                        {
                            self.typed_rect = Some(response.rect);
                        }
                        if response.changed() {
                            self.typed_draft =
                                (!self.typed.is_empty()).then(|| diagnostics::operation(ui.ctx()));
                        }
                        let confirmed = self.typed == phrase && self.can_dispatch(*stage);
                        let button = ui.add_enabled(
                            confirmed && device.is_some(),
                            egui::Button::new(match view {
                                StoreView::Original => "Store original to slot",
                                StoreView::Current => "Store to POD",
                                StoreView::Sync(_) => "Store selected slot",
                            }),
                        );
                        if let Some(input) = diagnostics::click_input(&button)
                            && let Some(device) = device
                        {
                            let log = match view {
                                StoreView::Original => {
                                    CommandLog::begin(ui.ctx(), PodxtAction::StoreOriginalSlot)
                                }
                                StoreView::Current => {
                                    CommandLog::begin(ui.ctx(), PodxtAction::StoreCurrentTone)
                                }
                                StoreView::Sync(queue) => queue.child(PodxtAction::StoreSyncSlot),
                            };
                            self.start(
                                device,
                                reply_pending,
                                ui.ctx(),
                                log.with_input(input.into()),
                            );
                        }
                    }
                });
                if let Some(worker) = &self.worker {
                    if worker.control.started() {
                        ui.label("Store dispatched. Waiting for acknowledgement and readback.");
                    } else {
                        let button = ui.add_enabled(
                            !worker.control.cancelled(),
                            egui::Button::new("Cancel before store"),
                        );
                        if button.clicked() {
                            let disposition = if worker.control.cancel() {
                                Disposition::Cancelled
                            } else {
                                Disposition::Blocked
                            };
                            worker
                                .log
                                .operation
                                .podxt_action(PodxtAction::CancelStore, disposition);
                        }
                    }
                }
                if let Some(status) = &self.status {
                    ui.label(status);
                }
            },
        );
    }
}

#[cfg(test)]
pub(super) mod tests;
