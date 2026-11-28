//! Workbench editor-side scheduling. The device adapter is supplied by #245.
use super::diagnostics::{
    self, Command, Disposition, EditorAction, LiveStage, Operation, RecallFallback, WidgetInput,
};
use super::{
    FamilyTab, PresetFile, TUNING, VariaxEditor, egui, follow::ObservedSlot,
    live_attachment::Attachment,
};
use line6_devices::family::variax::{Preset, procedures::Image};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

const LIVE_EDIT_SEND_LOCKED: bool = true;
const MANUAL_EDIT_BUFFER_SEND_LOCKED: bool = true;
const DEBOUNCE: Duration = Duration::from_millis(120);

/// The adapter holds the rig lock, re-verifies the
/// attachment, and admits only reference-verified programs. A send result
/// means the working buffer was verified. All operations honor cancellation
/// and release the session before returning. No request addresses flash.
pub(super) trait EditBufferDevice: Send + Sync {
    fn send(
        &self,
        attachment: &Attachment,
        model: &PresetFile,
        previous: Option<&Previous>,
        cancel: &AtomicBool,
    ) -> Result<Image, String>;

    fn recall(
        &self,
        attachment: &Attachment,
        request: &Recall,
        cancel: &AtomicBool,
    ) -> Result<RecallOutcome, String>;

    fn get(
        &self,
        attachment: &Attachment,
        cancel: &AtomicBool,
    ) -> Result<(PresetFile, Image), String>;
}

pub(super) struct Previous {
    pub(super) image: Box<Image>,
    pub(super) tuning_transition: bool,
}

pub(super) struct Recall {
    pub(super) current: ObservedSlot,
    pub(super) target: Preset,
    pub(super) starting_image: Box<Image>,
    pub(super) target_image: Box<Image>,
}

#[derive(Debug)]
pub(super) enum RecallOutcome {
    Verified(Box<Image>),
    Local(RecallFallback),
}

enum Request {
    Send {
        model: PresetFile,
        previous: Option<Previous>,
    },
    Recall(Recall),
    Get,
}

enum Reply {
    Verified(Box<Image>),
    SelectionLocal(RecallFallback),
    Current(PresetFile, Box<Image>),
}

#[derive(Clone)]
struct Model {
    generation: u64,
    position: Option<(usize, usize)>,
    preset: PresetFile,
}

impl Model {
    fn same_location(&self, other: &Self) -> bool {
        self.generation == other.generation && self.position == other.position
    }

    fn same(&self, other: &Self) -> bool {
        self.same_location(other) && self.preset.as_bytes() == other.preset.as_bytes()
    }

    fn tuning_enabled(&self) -> Option<bool> {
        self.preset.model(TUNING).map(|model| model.enabled)
    }
}

#[derive(Clone, Copy)]
enum Action {
    Automatic,
    Select,
    Recall,
    Send,
    Get,
}

impl Action {
    fn command(self) -> Command {
        match self {
            Self::Automatic => Command::LiveEditUpdate,
            Self::Select => Command::LoadSlot,
            Self::Recall => Command::RecallDeviceModel,
            Self::Send => Command::SendEditBuffer,
            Self::Get => Command::GetEditBuffer,
        }
    }
}

fn record(trace: &Operation, action: Action, outcome: Disposition) {
    trace.variax_editor(
        EditorAction::Command {
            command: action.command(),
            input: WidgetInput::Other,
        },
        outcome,
    );
}

fn dispatch(trace: &Operation, action: Action, stage: LiveStage, outcome: Disposition) {
    trace.variax_editor(
        EditorAction::LiveDispatch {
            command: action.command(),
            stage,
        },
        outcome,
    );
}

struct QueuedEdit {
    model: Model,
    deadline: Instant,
    trace: Operation,
    held: bool,
}

struct Work {
    trace: Operation,
    action: Action,
    model: Option<Model>,
    generation: u64,
    cancel: Arc<AtomicBool>,
    thread: JoinHandle<Result<Reply, String>>,
}

#[derive(Default)]
pub(super) struct LiveEdit {
    device: Option<Arc<dyn EditBufferDevice>>,
    attachment: Option<Attachment>,
    enabled: bool,
    generation: u64,
    seen: Option<Model>,
    verified: Option<(Model, Box<Image>)>,
    stored: HashMap<u8, (PresetFile, Box<Image>)>,
    queued: Option<QueuedEdit>,
    edit_trace: Option<Operation>,
    worker: Option<Work>,
    get_trace: Option<Operation>,
    #[cfg(test)]
    fake_unlocked: bool,
}

impl LiveEdit {
    pub(super) fn new(_preferences: Option<&std::path::Path>) -> Self {
        #[cfg(all(target_os = "linux", not(test)))]
        {
            let mut state = Self::default();
            state.device = Some(Arc::new(super::procedure_device::EditorDevice::new(
                _preferences,
            )));
            state
        }
        #[cfg(any(not(target_os = "linux"), test))]
        Self::default()
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn shows_operation_progress(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|work| !matches!(work.action, Action::Automatic))
    }

    pub(super) fn selecting(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|work| matches!(work.action, Action::Select | Action::Recall))
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn observe(&mut self, attachment: Option<Attachment>) {
        if self.attachment != attachment {
            self.stop();
            self.forget_stored_images();
            self.attachment = attachment;
        }
    }

    pub(super) fn edited(&mut self, trace: &Operation) {
        if self.enabled()
            && let Some(previous) = self.edit_trace.replace(trace.clone())
            && previous.id() != trace.id()
        {
            dispatch(
                &previous,
                Action::Automatic,
                LiveStage::Supersede,
                Disposition::Cancelled,
            );
        }
    }

    pub(super) fn new_document(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.forget_stored_images();
        if let Some(work) = &self.worker {
            work.cancel.store(true, Ordering::Relaxed);
        }
        self.seen = None;
        self.discard_queue();
        self.verified = None;
    }

    pub(super) fn document_generation(&self) -> u64 {
        self.generation
    }

    pub(super) fn forget_stored_images(&mut self) {
        self.stored.clear();
    }

    pub(super) fn remember_stored_images(
        &mut self,
        images: Vec<(Preset, Box<Image>)>,
        models: &[(usize, usize, PresetFile)],
    ) {
        for (position, image) in images {
            if let Some((_, _, model)) = models.iter().find(|(bank, slot, _)| {
                (*bank, *slot) == (usize::from(position.bank()), usize::from(position.slot()))
            }) {
                self.stored
                    .insert(position.program_number(), (model.clone(), image));
            }
        }
    }

    pub(super) fn stop(&mut self) {
        self.enabled = false;
        self.seen = None;
        self.discard_queue();
        self.verified = None;
        if let Some(work) = &self.worker {
            work.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn permits(&self, action: Action) -> bool {
        #[cfg(test)]
        if self.fake_unlocked {
            return true;
        }
        match action {
            Action::Automatic | Action::Select | Action::Recall => !LIVE_EDIT_SEND_LOCKED,
            Action::Send => !MANUAL_EDIT_BUFFER_SEND_LOCKED,
            Action::Get => true,
        }
    }

    fn ready(&self, action: Action) -> bool {
        self.permits(action) && self.device.is_some() && self.attachment.is_some()
    }

    fn stage(&mut self, model: Model, now: Instant) {
        if self.seen.as_ref().is_some_and(|seen| seen.same(&model)) {
            if let Some(trace) = self.edit_trace.take() {
                record(&trace, Action::Automatic, Disposition::NoOp);
            }
            return;
        }
        let deadline = match &self.seen {
            Some(seen) if seen.same_location(&model) => now + DEBOUNCE,
            _ => now,
        };
        self.seen = Some(model.clone());
        let trace = self.edit_trace.take().unwrap_or_else(diagnostics::begin);
        if let Some(previous) = self.queued.take() {
            if previous.trace.id() != trace.id() {
                dispatch(
                    &previous.trace,
                    Action::Automatic,
                    LiveStage::Supersede,
                    Disposition::Cancelled,
                );
            }
            dispatch(
                &trace,
                Action::Automatic,
                LiveStage::Coalesce,
                Disposition::Coalesced,
            );
        } else {
            dispatch(
                &trace,
                Action::Automatic,
                LiveStage::Queue,
                Disposition::Queued,
            );
        }
        self.queued = Some(QueuedEdit {
            model,
            deadline,
            trace,
            held: false,
        });
    }

    fn discard_queue(&mut self) {
        if let Some(trace) = self.edit_trace.take() {
            dispatch(
                &trace,
                Action::Automatic,
                LiveStage::Supersede,
                Disposition::Cancelled,
            );
        }
        if let Some(queued) = self.queued.take() {
            dispatch(
                &queued.trace,
                Action::Automatic,
                LiveStage::Supersede,
                Disposition::Cancelled,
            );
        }
    }

    fn hold_queue(&mut self) {
        if let Some(queued) = &mut self.queued
            && !queued.held
        {
            dispatch(
                &queued.trace,
                Action::Automatic,
                LiveStage::HoldOff,
                Disposition::Blocked,
            );
            queued.held = true;
        }
    }

    fn start(
        &mut self,
        action: Action,
        model: Option<Model>,
        recall: Option<Recall>,
        trace: Operation,
    ) -> Result<(), String> {
        if self.busy() || !self.ready(action) {
            return Err("The Variax edit buffer is unavailable.".into());
        }
        let device = Arc::clone(self.device.as_ref().expect("verified adapter"));
        let attachment = self.attachment.clone().expect("verified attachment");
        let request = match action {
            Action::Get => Request::Get,
            Action::Recall => Request::Recall(recall.ok_or("Saved model evidence expired.")?),
            _ => {
                let target = model.as_ref().ok_or("Select a Variax model first.")?;
                let previous = self.verified.as_ref().and_then(|(before, image)| {
                    (matches!(action, Action::Automatic) && before.same_location(target)).then(
                        || Previous {
                            image: image.clone(),
                            tuning_transition: before.tuning_enabled() != target.tuning_enabled(),
                        },
                    )
                });
                Request::Send {
                    model: target.preset.clone(),
                    previous,
                }
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let gate = match action {
            Action::Get => Gate::CurrentSettingsRead,
            _ => Gate::EditBufferWrite,
        };
        dispatch(&trace, action, LiveStage::Dispatch, Disposition::Accepted);
        let worker_trace = trace.clone();
        let thread = std::thread::Builder::new()
            .name("variax-edit-buffer".into())
            .spawn(move || worker_trace.observe_device(|| {
                run_if_unlocked(gate, || {
                    if worker_cancel.load(Ordering::Relaxed) {
                        return Err("Edit-buffer operation cancelled.".into());
                    }
                    match request {
                        Request::Send { model, previous } => device
                            .send(&attachment, &model, previous.as_ref(), &worker_cancel)
                            .map(|image| Reply::Verified(Box::new(image))),
                        Request::Recall(request) => {
                            match device.recall(&attachment, &request, &worker_cancel)? {
                                RecallOutcome::Local(reason) => Ok(Reply::SelectionLocal(reason)),
                                RecallOutcome::Verified(image) if request.current.validate().is_ok() => {
                                    Ok(Reply::Verified(image))
                                }
                                RecallOutcome::Verified(_) => Err("The current slot changed during recall. The active guitar model could not be verified.".into()),
                            }
                        }
                        Request::Get => device
                            .get(&attachment, &worker_cancel)
                            .map(|(preset, image)| Reply::Current(preset, Box::new(image))),
                    }
                })
            }))
            .map_err(|error| format!("Could not start the Variax edit-buffer worker: {error}"))?;
        self.worker = Some(Work {
            trace,
            action,
            model,
            generation: self.generation,
            cancel,
            thread,
        });
        Ok(())
    }
}

impl Drop for LiveEdit {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.thread.join();
        }
    }
}

impl VariaxEditor {
    fn live_model(&self) -> Option<Model> {
        let document = self.document.as_ref()?;
        let preset = document
            .selected_preset()?
            .is_legacy_electric()
            .then(|| document.preset().clone())?;
        Some(Model {
            generation: self.live_edit.generation,
            position: document.selection(),
            preset,
        })
    }

    pub(super) fn live_selection_followed(&mut self) {
        self.live_edit.seen = self.live_model();
        self.live_edit.discard_queue();
        self.live_edit.verified = None;
    }

    pub(super) fn live_select_explicit(&mut self, trace: Operation) {
        self.live_selection_followed();
        if !self.live_edit.enabled()
            || !self.edit_buffer_available()
            || self.live_edit.busy()
            || !self.live_edit.ready(Action::Select)
        {
            if self.live_edit.enabled() {
                record(&trace, Action::Select, Disposition::Blocked);
            }
            return;
        }
        let Some(model) = self.live_model() else {
            record(&trace, Action::Select, Disposition::Blocked);
            return;
        };
        if self.has_historical_guitar_library() {
            self.saved_recall_local(&trace, RecallFallback::StaleProof);
            return;
        }
        let document = self.document.as_ref().expect("selected live model");
        if let Some((bank, slot)) = model.position
            && self.has_current_guitar_library()
            && !document.slot_is_unsent(bank, slot)
        {
            match self.recall_request(bank, slot, &model.preset) {
                Ok(recall) => {
                    self.start_edit_buffer_with(Action::Recall, Some(model), Some(recall), trace);
                }
                Err(reason) => self.saved_recall_local(&trace, reason),
            }
        } else {
            self.start_edit_buffer_with(Action::Select, Some(model), None, trace);
        }
    }

    fn recall_request(
        &self,
        bank: usize,
        slot: usize,
        model: &PresetFile,
    ) -> Result<Recall, RecallFallback> {
        let target = u8::try_from(bank)
            .ok()
            .zip(u8::try_from(slot).ok())
            .and_then(|(bank, slot)| Preset::new(bank, slot))
            .ok_or(RecallFallback::StaleProof)?;
        let (saved_model, target_image) = self
            .live_edit
            .stored
            .get(&target.program_number())
            .ok_or(RecallFallback::MissingProgramImage)?;
        if saved_model.as_bytes() != model.as_bytes() {
            return Err(RecallFallback::StaleProof);
        }
        let attachment = self
            .live_edit
            .attachment
            .as_ref()
            .ok_or(RecallFallback::StaleProof)?;
        let current = self.follow.observed_slot(attachment)?;
        let (_, starting_image) = self
            .live_edit
            .stored
            .get(&current.preset.program_number())
            .ok_or(RecallFallback::MissingProgramImage)?;
        Ok(Recall {
            current,
            target,
            starting_image: starting_image.clone(),
            target_image: target_image.clone(),
        })
    }

    fn saved_recall_local(&mut self, trace: &Operation, reason: RecallFallback) {
        trace.variax_editor(
            EditorAction::SavedRecallLocal { reason },
            Disposition::Blocked,
        );
        self.status = match reason {
            RecallFallback::StaleProof => "Selected locally. Saved guitar slot evidence is stale.",
            RecallFallback::ListenerGap => {
                "Selected locally. The guitar slot could not be verified through the handoff."
            }
            RecallFallback::MissingProgramImage => {
                "Selected locally. Saved recall needs verified guitar positions."
            }
        }
        .into();
    }

    pub(super) fn live_paste_completed(&mut self) {
        // Copy/Paste changes the library locally. The next explicit edit or
        // model selection can send again from an unknown buffer baseline.
        let enabled = self.live_edit.enabled();
        self.live_edit.stop();
        self.live_edit.enabled = enabled;
        self.live_edit.seen = self.live_model();
    }

    fn edit_buffer_available(&self) -> bool {
        !self.device_sync.stopped_after_store()
            && !self.is_reading()
            && !self.follow.disconnected()
            && !self.blocking_prompt()
    }

    fn has_edit_buffer_model(&self) -> bool {
        !self.has_historical_guitar_library()
            && self
                .document
                .as_ref()
                .and_then(|doc| doc.selected_preset())
                .is_some_and(PresetFile::is_legacy_electric)
    }

    pub(super) fn live_edit_toggle(&mut self, ui: &mut egui::Ui) {
        let mut enabled = self.live_edit.enabled();
        let can_enable = self.edit_buffer_available()
            && self.has_edit_buffer_model()
            && self.live_edit.ready(Action::Automatic);
        let toggle = ui
            .add_enabled(
                enabled || can_enable,
                egui::Checkbox::new(&mut enabled, "Live editing"),
            )
            .on_disabled_hover_text("Live editing awaits its first owner test.");
        if toggle.changed() {
            let trace = diagnostics::action(
                EditorAction::LiveEditing {
                    old: !enabled,
                    new: enabled,
                    input: diagnostics::input(&toggle),
                },
                Disposition::Applied,
            );
            if enabled {
                self.live_edit.enabled = true;
                self.live_edit.edit_trace = Some(trace);
            } else {
                self.live_edit.stop();
            }
        }
    }

    pub(super) fn edit_buffer_actions(&mut self, ui: &mut egui::Ui) {
        let idle = self.edit_buffer_available() && !self.live_edit.busy();
        let send = ui.add_enabled(
            idle && self.has_edit_buffer_model() && self.live_edit.ready(Action::Send),
            egui::Button::new("Send Edit Buffer"),
        );
        #[cfg(test)]
        self.slot_file_buttons.insert("send-edit-buffer", send.rect);
        if let Some(input) = variax_workbench::ui::interaction::button_input(&send) {
            let trace = diagnostics::action(
                EditorAction::Command {
                    command: Command::SendEditBuffer,
                    input,
                },
                Disposition::Accepted,
            );
            self.start_edit_buffer_with(Action::Send, self.live_model(), None, trace);
            ui.close();
        }
        let read = ui
            .add_enabled(
                idle && self.live_edit.ready(Action::Get),
                egui::Button::new("Read current model from guitar…"),
            )
            .on_hover_text("Read the guitar’s working buffer (Get Edit Buffer in Workbench 1.75). Opens an editable model. Use Save As to write a file.");
        #[cfg(test)]
        self.slot_file_buttons.insert("get-edit-buffer", read.rect);
        if let Some(input) = variax_workbench::ui::interaction::button_input(&read) {
            let trace = diagnostics::action(
                EditorAction::Command {
                    command: Command::GetEditBuffer,
                    input,
                },
                Disposition::Accepted,
            );
            self.live_edit.get_trace = Some(trace.clone());
            if self.dirty() {
                Self::with_operation(&trace, || {
                    self.pend(super::GuitarPending::Open(
                        super::OpenDestination::EditBuffer,
                    ))
                });
            } else {
                self.get_edit_buffer();
            }
            ui.close();
        }
    }

    pub(super) fn get_edit_buffer(&mut self) {
        let trace = self
            .live_edit
            .get_trace
            .take()
            .unwrap_or_else(diagnostics::begin);
        if !self.device_sync.stopped_after_store()
            && !self.is_reading()
            && !self.follow.disconnected()
        {
            self.start_edit_buffer_with(Action::Get, self.live_model(), None, trace);
        } else {
            record(&trace, Action::Get, Disposition::Blocked);
        }
    }

    pub(super) fn cancel_get_edit_buffer(&mut self) {
        if let Some(trace) = self.live_edit.get_trace.take() {
            record(&trace, Action::Get, Disposition::Cancelled);
        }
    }

    fn start_edit_buffer_with(
        &mut self,
        action: Action,
        model: Option<Model>,
        recall: Option<Recall>,
        trace: Operation,
    ) {
        if !matches!(action, Action::Get) && self.has_historical_guitar_library() {
            record(&trace, action, Disposition::Blocked);
            return;
        }
        match self.live_edit.start(action, model, recall, trace.clone()) {
            Ok(()) => {
                self.error = None;
                if !matches!(action, Action::Automatic) {
                    self.status = match action {
                        Action::Get => "Reading guitar working buffer…",
                        Action::Recall => "Recalling saved guitar model…",
                        _ => "Updating guitar working buffer…",
                    }
                    .into();
                }
            }
            Err(error) => {
                record(&trace, action, Disposition::Failed);
                self.live_edit.stop();
                self.error = Some(error);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn hold_fake_edit(&mut self) -> std::sync::mpsc::Sender<()> {
        let (finish, wait) = std::sync::mpsc::channel();
        self.live_edit.worker = Some(Work {
            trace: diagnostics::begin(),
            action: Action::Send,
            model: self.live_model(),
            generation: self.live_edit.generation,
            cancel: Arc::new(AtomicBool::new(false)),
            thread: std::thread::spawn(move || {
                let _ = wait.recv();
                Ok(Reply::Verified(Box::new(
                    [0; line6_devices::family::variax::procedures::PROGRAM_BYTES],
                )))
            }),
        });
        finish
    }

    pub(super) fn poll_edit_buffer(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.advance_edit_buffer(now);
        if self.live_edit.enabled() || self.live_edit.busy() {
            let delay =
                self.live_edit
                    .queued
                    .as_ref()
                    .map_or(Duration::from_millis(35), |queued| {
                        queued
                            .deadline
                            .saturating_duration_since(now)
                            .clamp(Duration::from_millis(10), Duration::from_millis(35))
                    });
            ctx.request_repaint_after(delay);
        }
    }

    fn advance_edit_buffer(&mut self, now: Instant) {
        if self.follow.disconnected() {
            self.live_edit.stop();
            self.live_edit.forget_stored_images();
        }
        if self
            .live_edit
            .worker
            .as_ref()
            .is_some_and(|work| work.thread.is_finished())
        {
            self.finish_edit_buffer();
        }
        if !self.live_edit.enabled()
            || self.has_historical_guitar_library()
            || self.is_reading()
            || self.opening_file
            || self.blocking_prompt()
        {
            self.live_edit.hold_queue();
            return;
        }
        if self
            .document
            .as_ref()
            .is_some_and(|document| self.follow.pending_selection(document))
        {
            self.live_selection_followed();
            return;
        }
        if let Some(model) = self.live_model() {
            self.live_edit.stage(model, now);
        } else {
            self.live_edit.discard_queue();
            self.live_edit.edit_trace = None;
            self.live_edit.seen = None;
        }
        if self
            .live_edit
            .queued
            .as_ref()
            .is_some_and(|queued| queued.deadline <= now)
        {
            if self.live_edit.busy() {
                self.live_edit.hold_queue();
                return;
            }
            let QueuedEdit { model, trace, .. } =
                self.live_edit.queued.take().expect("ready update");
            if !self
                .live_edit
                .verified
                .as_ref()
                .is_some_and(|(verified, _)| verified.same(&model))
            {
                self.start_edit_buffer_with(Action::Automatic, Some(model), None, trace);
            } else {
                record(&trace, Action::Automatic, Disposition::NoOp);
            }
        }
    }

    fn finish_edit_buffer(&mut self) {
        let work = self
            .live_edit
            .worker
            .take()
            .expect("finished edit-buffer worker");
        let result = work
            .thread
            .join()
            .unwrap_or_else(|_| Err("The Variax edit-buffer worker stopped unexpectedly.".into()));
        if work.cancel.load(Ordering::Relaxed) || work.generation != self.live_edit.generation {
            record(
                &work.trace,
                work.action,
                if result.is_err() {
                    Disposition::Failed
                } else {
                    Disposition::Cancelled
                },
            );
            self.status = match work.action {
                Action::Get => "Guitar working-buffer read stopped.",
                _ => "Guitar operation stopped. The active model was not verified.",
            }
            .into();
            self.error = result.err();
            return;
        }
        match (work.action, result) {
            (Action::Recall, Ok(Reply::SelectionLocal(reason))) => {
                self.saved_recall_local(&work.trace, reason);
            }
            (
                Action::Automatic | Action::Send | Action::Select | Action::Recall,
                Ok(Reply::Verified(image)),
            ) => {
                record(&work.trace, work.action, Disposition::Applied);
                self.live_edit.verified = work.model.map(|model| (model, image));
                if !matches!(work.action, Action::Automatic) {
                    self.status = if matches!(work.action, Action::Recall) {
                        "Saved guitar model recalled and verified."
                    } else {
                        "Guitar working buffer verified."
                    }
                    .into();
                }
            }
            (Action::Get, Ok(Reply::Current(preset, image))) if preset.is_legacy_electric() => {
                let current = self.live_model();
                let unchanged = match (&work.model, current.as_ref()) {
                    (Some(before), Some(after)) => before.same(after),
                    (None, None) => true,
                    _ => false,
                };
                if self.live_edit.generation != work.generation || !unchanged {
                    record(&work.trace, work.action, Disposition::Blocked);
                    self.error =
                        Some("The open model changed during the read. The editor kept it.".into());
                    self.live_edit.stop();
                    return;
                }
                record(&work.trace, work.action, Disposition::Applied);
                self.adopt_opened_document(
                    super::EditorDocument::from_preset(preset, "Guitar working buffer".into()),
                    None,
                );
                let model = self.live_model();
                self.live_edit.seen = model.clone();
                self.live_edit.verified = model.map(|model| (model, image));
                self.status = "Read the guitar working buffer.".into();
            }
            (_, result) => {
                record(&work.trace, work.action, Disposition::Failed);
                self.live_edit.stop();
                self.error = Some(
                    result
                        .err()
                        .unwrap_or_else(|| "Unexpected Variax edit-buffer result.".into()),
                );
                if matches!(work.action, Action::Select | Action::Recall) {
                    self.status =
                        "Selected locally. The active guitar model was not verified.".into();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    mod recall_tests;

    use super::*;
    use crate::editor::tests::app;
    use std::sync::{Mutex, mpsc};

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Full(String),
        Transition(String),
        Difference { before: String, after: String },
        Recall(Preset, Preset),
        Get,
    }

    struct Fake {
        attachment: Attachment,
        calls: Mutex<Vec<Call>>,
        result: PresetFile,
        cancelled: Option<mpsc::Sender<()>>,
        recall_error: Mutex<Option<&'static str>>,
        recall_gap: AtomicBool,
    }

    impl EditBufferDevice for Fake {
        fn send(
            &self,
            attachment: &Attachment,
            model: &PresetFile,
            previous: Option<&Previous>,
            cancel: &AtomicBool,
        ) -> Result<Image, String> {
            assert!(attachment == &self.attachment);
            let call = match previous {
                Some(previous) if previous.tuning_transition => {
                    Call::Transition(model.name().into())
                }
                Some(previous) => {
                    let name = &previous.image[1..=usize::from(previous.image[0])];
                    Call::Difference {
                        before: String::from_utf8_lossy(name).into(),
                        after: model.name().into(),
                    }
                }
                None => Call::Full(model.name().into()),
            };
            self.calls.lock().unwrap().push(call);
            if let Some(ack) = &self.cancelled {
                while !cancel.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                ack.send(()).unwrap();
            }
            Ok(fake_image(model.name()))
        }

        fn recall(
            &self,
            attachment: &Attachment,
            request: &Recall,
            _: &AtomicBool,
        ) -> Result<RecallOutcome, String> {
            assert!(attachment == &self.attachment);
            if self.recall_gap.load(Ordering::Relaxed) {
                request.current.interrupt();
            }
            if let Err(reason) = request.current.validate() {
                return Ok(RecallOutcome::Local(reason));
            }
            self.calls
                .lock()
                .unwrap()
                .push(Call::Recall(request.current.preset, request.target));
            match *self.recall_error.lock().unwrap() {
                Some(error) => Err(error.into()),
                None => Ok(RecallOutcome::Verified(request.target_image.clone())),
            }
        }

        fn get(
            &self,
            attachment: &Attachment,
            _: &AtomicBool,
        ) -> Result<(PresetFile, Image), String> {
            assert!(attachment == &self.attachment);
            self.calls.lock().unwrap().push(Call::Get);
            Ok((self.result.clone(), fake_image(self.result.name())))
        }
    }

    fn fake_image(name: &str) -> Image {
        let mut image = [0; line6_devices::family::variax::procedures::PROGRAM_BYTES];
        image[0] = name.len() as u8;
        image[1..=name.len()].copy_from_slice(name.as_bytes());
        image
    }

    fn connect(editor: &mut VariaxEditor, cancelled: Option<mpsc::Sender<()>>) -> Arc<Fake> {
        let tab = super::super::refresh::tests::verified_tab();
        let mut preset = editor.document.as_ref().unwrap().preset().clone();
        preset.rename("Working buffer").unwrap();
        let device = Arc::new(Fake {
            attachment: Attachment::verified(&tab).unwrap(),
            calls: Mutex::default(),
            result: preset,
            cancelled,
            recall_error: Mutex::default(),
            recall_gap: AtomicBool::new(false),
        });
        editor.observe_device(Some(&tab));
        editor.live_edit.device = Some(device.clone());
        device
    }

    fn complete(editor: &mut VariaxEditor, now: Instant) {
        let timeout = Instant::now() + Duration::from_secs(2);
        while editor
            .live_edit
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.thread.is_finished())
        {
            assert!(Instant::now() < timeout);
            std::thread::yield_now();
        }
        editor.advance_edit_buffer(now);
    }

    #[test]
    fn normal_slider_coalesces_into_one_verified_difference_with_the_edit_operation() {
        use super::super::{
            PICKUP1, diagnostics::TestCapture, procedure_device::tests::CheckedWireDevice,
            value_format::ValueFormat,
        };
        use egui::{Event, PointerButton, Pos2, Rect};
        let (ctx, mut app) = app();
        let capture = TestCapture::open();
        ctx.style_mut(|style| style.spacing.slider_width = 200.);
        let editor = app.variax_mut();
        editor.load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/synthetic-host-preset.vwm"),
        );
        let tab = super::super::refresh::tests::verified_tab();
        editor.observe_device(Some(&tab));
        editor.live_edit.device = Some(Arc::new(CheckedWireDevice));
        editor.live_edit.fake_unlocked = true;

        let frame = |editor: &mut VariaxEditor, events| {
            diagnostics::with_log(&capture.log, || {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            editor.edit_buffer_actions(ui);
                            editor.float_control(
                                ui,
                                PICKUP1,
                                0x200000,
                                "Position",
                                ValueFormat::POSITION,
                            );
                        });
                    },
                );
            });
        };
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let click = |editor: &mut VariaxEditor, pos| {
            frame(editor, vec![Event::PointerMoved(pos), pointer(pos, true)]);
            frame(editor, vec![pointer(pos, false)]);
        };
        frame(editor, vec![]);
        let send = editor.slot_file_buttons["send-edit-buffer"].center();
        click(editor, send);
        let now = Instant::now();
        complete(editor, now);
        assert!(editor.error.is_none());
        // Already verified by the manual send, so arming this fixture needs
        // no additional traffic before its two drag samples.
        editor.live_edit.enabled = true;
        editor.live_edit.seen = editor.live_model();

        let slider = editor.pickup_slider.unwrap();
        let start = Pos2::new(slider.left() + 30., slider.center().y);
        frame(
            editor,
            vec![Event::PointerMoved(start), pointer(start, true)],
        );
        for (elapsed, dx) in [(10, 40.), (25, 70.)] {
            frame(
                editor,
                vec![Event::PointerMoved(start + egui::vec2(dx, 0.))],
            );
            editor.advance_edit_buffer(now + Duration::from_millis(elapsed));
        }
        let end = start + egui::vec2(70., 0.);
        frame(editor, vec![pointer(end, false)]);
        editor.advance_edit_buffer(now + Duration::from_millis(120));
        assert!(!editor.live_edit.busy());
        editor.advance_edit_buffer(now + Duration::from_millis(145));
        complete(editor, now + Duration::from_millis(145));
        assert!(editor.error.is_none());

        editor.live_edit.stop();
        editor.document.as_mut().unwrap().discard_changes();
        frame(editor, vec![]);
        let get = editor.slot_file_buttons["get-edit-buffer"].center();
        click(editor, get);
        complete(editor, Instant::now());
        assert!(editor.error.is_none());
        assert_eq!(
            editor.document.as_ref().unwrap().preset().name(),
            "Original"
        );

        let (_, records) = capture.finish();
        let assert_wire =
            |operation: &serde_json::Value| {
                let transport: Vec<_> = records
                    .iter()
                    .filter(|r| &r["operation"] == operation && r["category"] == "transport")
                    .collect();
                assert!(
                    transport
                        .iter()
                        .any(|r| r["observation"]["stage"] == "Send"),
                    "{transport:?}"
                );
                assert!(transport.iter().any(|r| r["observation"]["stage"] == "Poll"
                    && r["observation"]["outcome"] == "Packet"));
            };
        for command in ["send_edit_buffer", "get_edit_buffer", "live_edit_update"] {
            let rows: Vec<_> = records
                .iter()
                .filter(|r| r["action"]["command"] == command)
                .collect();
            let applied = rows
                .iter()
                .find(|r| r["action"]["id"] == "command" && r["disposition"] == "applied")
                .unwrap_or_else(|| {
                    panic!(
                        "missing applied {command}: {rows:?}; number edits: {:?}",
                        records
                            .iter()
                            .filter(|r| r["action"]["id"] == "parameter_number")
                            .collect::<Vec<_>>()
                    )
                });
            let operation = &applied["operation"];
            assert!(
                rows.iter()
                    .any(|r| &r["operation"] == operation && r["disposition"] == "accepted")
            );
            assert_wire(operation);
            if command == "live_edit_update" {
                for stage in ["queue", "coalesce", "dispatch"] {
                    assert!(
                        rows.iter()
                            .any(|r| &r["operation"] == operation && r["action"]["stage"] == stage),
                        "missing {stage}: {rows:?}"
                    );
                }
                assert!(
                    records
                        .iter()
                        .filter(|r| &r["operation"] == operation
                            && r["action"]["id"] == "parameter_number")
                        .count()
                        >= 2
                );
            }
        }
    }

    #[test]
    fn physical_selection_clears_a_queued_live_edit_without_uploading_either_slot() {
        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        super::super::refresh::tests::download(editor, &ctx);
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        editor.live_selection_followed();
        editor.change(|preset| preset.rename("Keep edited source"));
        let now = Instant::now();
        editor.advance_edit_buffer(now);
        assert!(editor.live_edit.queued.is_some());

        let before = editor.document.as_ref().unwrap().as_bytes().to_vec();
        editor.follow.test_program(Preset::new(4, 2).unwrap(), now);
        editor.advance_follow(&ctx);
        editor.advance_edit_buffer(now + DEBOUNCE);
        assert!(editor.live_edit.queued.is_none());

        editor
            .follow
            .test_program(Preset::new(4, 2).unwrap(), now - Duration::from_secs(2));
        editor.advance_follow(&ctx);
        editor.advance_edit_buffer(now + Duration::from_secs(1));
        let document = editor.document.as_ref().unwrap();
        assert_eq!(document.selection(), Some((4, 2)));
        assert_eq!(document.as_bytes(), before);
        assert!(document.is_dirty() && document.can_undo());
        assert!(device.calls.lock().unwrap().is_empty());
        assert!(editor.live_edit.enabled());
    }

    #[test]
    fn live_pointer_bank_and_keyboard_slot_use_full_upload_for_local_drafts() {
        use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
        let (ctx, mut app) = app();
        ctx.style_mut(|style| style.animation_time = 0.);
        app.variax_mut().open_example();
        let device = connect(app.variax_mut(), None);
        let capture = diagnostics::TestCapture::open();
        let frame = |app: &mut crate::editor::Workbench, events| {
            diagnostics::with_log(&capture.log, || {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1120., 760.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| app.guitar_workspace(ui));
                    },
                );
            });
        };
        let click = |app: &mut crate::editor::Workbench, pos| {
            for pressed in [true, false] {
                frame(
                    app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            frame(app, vec![]);
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        // An enabled fixture with the closed send switch admits local selection only.
        app.variax_mut().live_edit.enabled = true;
        let slot = app.variax().bank_slots[&0].center();
        click(&mut app, slot);
        assert_eq!(
            app.variax().document.as_ref().unwrap().selection(),
            Some((0, 0))
        );
        assert!(device.calls.lock().unwrap().is_empty());

        let editor = app.variax_mut();
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        editor.change(|preset| preset.rename("Keep local draft"));
        let before = editor.document.as_ref().unwrap().as_bytes().to_vec();
        let combo = app.variax().bank_dropdown.unwrap().center();
        click(&mut app, combo);
        let option = app.variax().bank_options[&1].center();
        click(&mut app, option);
        let editor = app.variax_mut();
        assert_eq!(editor.document.as_ref().unwrap().selection(), Some((1, 0)));
        let bank_model = editor.document.as_ref().unwrap().preset().name().to_owned();
        complete(editor, Instant::now());
        frame(&mut app, vec![]);

        let target = app.variax().bank_slots[&2];
        let tap = |app: &mut crate::editor::Workbench, key| {
            for pressed in [true, false] {
                frame(
                    app,
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        for _ in 0..80 {
            if ctx
                .memory(|memory| memory.focused())
                .and_then(|id| ctx.read_response(id))
                .is_some_and(|response| response.rect == target)
            {
                break;
            }
            tap(&mut app, Key::Tab);
        }
        tap(&mut app, Key::Enter);
        let editor = app.variax_mut();
        complete(editor, Instant::now());
        let document = editor.document.as_ref().unwrap();
        assert_eq!(document.selection(), Some((1, 2)));
        assert_eq!(document.as_bytes(), before);
        assert!(document.slot_is_dirty(0, 0));
        assert_eq!(
            *device.calls.lock().unwrap(),
            [
                Call::Full(bank_model),
                Call::Full(document.preset().name().into())
            ]
        );
        let (_, records) = capture.finish();
        let selections: Vec<_> = records
            .iter()
            .filter(|r| r["action"]["id"] == "selection")
            .collect();
        for (index, input, outcome) in [
            (0, "pointer", "blocked"),
            (1, "pointer", "applied"),
            (2, "keyboard", "applied"),
        ] {
            let selection = selections[index];
            assert_eq!(selection["action"]["input"], input);
            assert!(
                records
                    .iter()
                    .any(|r| r["operation"] == selection["operation"]
                        && r["action"]["command"] == "load_slot"
                        && r["disposition"] == outcome)
            );
        }
    }

    #[test]
    fn only_current_attachment_and_exact_synchronized_slots_route_to_recall() {
        use super::super::{LibraryOrigin, refresh::tests};
        use std::time::SystemTime;
        use variax_workbench::bundle::BundleFile;

        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        let key = device.attachment.key.clone();
        let mut rig = tests::verified_rig();
        let first = tests::verified_tab_for(&mut rig);
        let profiles = crate::editor::registry::DEVICE_PROFILES;
        rig.report_guitar_disconnect(&first.device.key, profiles)
            .unwrap();
        assert!(rig.queue_guitar_refresh(&first.device.key.attachment, false));
        let other_key = tests::verified_tab_for(&mut rig).device.key;
        assert!(key != other_key);
        editor
            .adopt_startup_library(
                BundleFile::new_default_bundle().unwrap(),
                LibraryOrigin::AttachedDownload(SystemTime::UNIX_EPOCH, key.clone()),
            )
            .unwrap();
        let document = editor.document.as_ref().unwrap();
        let models: Vec<_> = (0..=1)
            .map(|slot| {
                (
                    0,
                    slot,
                    document.banks().unwrap()[0].presets()[slot].clone(),
                )
            })
            .collect();
        // Duplicate images cannot stand in for a missing independent selector event.
        let identical = Box::new(fake_image("Same sound"));
        let images = (0..=1)
            .map(|slot| (Preset::new(0, slot).unwrap(), identical.clone()))
            .collect();
        editor.live_edit.remember_stored_images(images, &models);
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        editor.document.as_mut().unwrap().select(0, 1).unwrap();
        editor.live_select_explicit(diagnostics::begin());
        assert!(device.calls.lock().unwrap().is_empty());

        editor.follow.listen_for_test_slot::<0>(&ctx);
        editor.library_origin = Some(LibraryOrigin::AttachedDownload(
            SystemTime::UNIX_EPOCH,
            other_key,
        ));
        editor.live_select_explicit(diagnostics::begin());
        assert!(device.calls.lock().unwrap().is_empty());

        editor.library_origin = Some(LibraryOrigin::AttachedDownload(SystemTime::UNIX_EPOCH, key));
        *device.recall_error.lock().unwrap() =
            Some("Injected mismatch and checked release failure");
        editor.live_select_explicit(diagnostics::begin());
        complete(editor, Instant::now());
        let expected = Call::Recall(Preset::new(0, 0).unwrap(), Preset::new(0, 1).unwrap());
        assert_eq!(*device.calls.lock().unwrap(), [expected]);
        assert_eq!(
            editor.error.as_deref(),
            Some("Injected mismatch and checked release failure")
        );
        assert!(
            editor
                .status
                .contains("active guitar model was not verified")
        );
        assert!(!editor.live_edit.enabled());
        assert_eq!(editor.document.as_ref().unwrap().selection(), Some((0, 1)));

        editor.change(|preset| preset.rename("Edited slot"));
        editor.live_edit.enabled = true;
        editor.live_select_explicit(diagnostics::begin());
        complete(editor, Instant::now());
        assert_eq!(
            device.calls.lock().unwrap().last(),
            Some(&Call::Full("Edited slot".into()))
        );
        assert!(editor.dirty());
        editor.undo();
        device.recall_gap.store(true, Ordering::Relaxed);
        let before = device.calls.lock().unwrap().len();
        editor.live_select_explicit(diagnostics::begin());
        complete(editor, Instant::now());
        assert_eq!(device.calls.lock().unwrap().len(), before);
        assert!(
            editor
                .status
                .contains("could not be verified through the handoff")
        );
        assert!(editor.live_edit.enabled());
        assert!(editor.error.is_none());
        editor.observe_device(None);
        assert!(editor.live_edit.stored.is_empty());
        assert!(editor.live_edit.verified.is_none());
    }

    #[test]
    fn normal_download_and_reopened_startup_library_supply_no_exact_recall_images() {
        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        super::super::refresh::tests::download(editor, &ctx);
        assert!(editor.has_current_guitar_library());
        assert!(editor.live_edit.stored.is_empty());
        editor.follow.listen_for_test_slot::<0>(&ctx);
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        editor.document.as_mut().unwrap().select(3, 3).unwrap();
        editor.live_select_explicit(diagnostics::begin());
        assert!(editor.status.contains("needs verified guitar positions"));
        assert!(!editor.live_edit.busy());

        let bundle = variax_workbench::bundle::BundleFile::new_default_bundle().unwrap();
        let origin = super::super::LibraryOrigin::Download(std::time::SystemTime::UNIX_EPOCH);
        editor.adopt_startup_library(bundle, origin).unwrap();
        assert!(editor.has_historical_guitar_library());
        editor.live_select_explicit(diagnostics::begin());
        assert!(!editor.live_edit.busy());
        assert!(device.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn live_edits_debounce_differences_and_route_model_loads_and_tuning_toggles() {
        let (_, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        let now = Instant::now();
        let first = editor.document.as_ref().unwrap().preset().name().to_owned();
        editor.advance_edit_buffer(now);
        complete(editor, now);
        assert_eq!(*device.calls.lock().unwrap(), [Call::Full(first.clone())]);

        let capture = diagnostics::TestCapture::open();
        let first_trace = Operation::with_log(&capture.log, diagnostics::Endpoint::Variax);
        let latest_trace = Operation::with_log(&capture.log, diagnostics::Endpoint::Variax);
        editor.change(|preset| preset.rename("First edit"));
        editor.live_edit.edited(&first_trace);
        let first_edit = now + Duration::from_millis(10);
        editor.advance_edit_buffer(first_edit);
        editor.change(|preset| preset.rename("Debounced edit"));
        editor.live_edit.edited(&latest_trace);
        let last_edit = now + Duration::from_millis(70);
        editor.advance_edit_buffer(last_edit);
        editor.advance_edit_buffer(first_edit + DEBOUNCE);
        assert!(!editor.live_edit.busy());
        assert_eq!(device.calls.lock().unwrap().len(), 1);
        editor.pend(super::super::GuitarPending::Quit);
        editor.advance_edit_buffer(last_edit + DEBOUNCE);
        assert_eq!(device.calls.lock().unwrap().len(), 1);
        editor.pending = None;
        editor.advance_edit_buffer(last_edit + DEBOUNCE);
        complete(editor, last_edit + DEBOUNCE);
        assert!(
            crate::editor::tabs::FamilyTab::pending_changes(editor)
                .iter()
                .any(|item| item.contains("Debounced edit"))
        );
        assert_eq!(
            device.calls.lock().unwrap()[1],
            Call::Difference {
                before: first,
                after: "Debounced edit".into()
            }
        );
        assert!(
            editor
                .document
                .as_ref()
                .unwrap()
                .selection()
                .is_some_and(|(bank, slot)| editor
                    .document
                    .as_ref()
                    .unwrap()
                    .slot_is_unsent(bank, slot))
        );

        let enabled = editor
            .document
            .as_ref()
            .unwrap()
            .preset()
            .model(TUNING)
            .unwrap()
            .enabled;
        editor.change(|preset| preset.set_enabled(TUNING, !enabled));
        let tuning = now + DEBOUNCE * 3;
        editor.advance_edit_buffer(tuning);
        editor.advance_edit_buffer(tuning + DEBOUNCE);
        complete(editor, tuning + DEBOUNCE);
        assert_eq!(
            device.calls.lock().unwrap()[2],
            Call::Transition("Debounced edit".into())
        );

        editor.document.as_mut().unwrap().select(0, 3).unwrap();
        let selected_name = editor.document.as_ref().unwrap().preset().name().to_owned();
        editor.advance_edit_buffer(tuning + DEBOUNCE * 2);
        complete(editor, tuning + DEBOUNCE * 2);
        assert_eq!(device.calls.lock().unwrap()[3], Call::Full(selected_name));

        let mut file = editor.document.as_ref().unwrap().preset().clone();
        file.rename("Opened file").unwrap();
        editor.adopt_opened_document(
            super::super::EditorDocument::from_preset(file, "opened.vwm".into()),
            Some(std::path::Path::new("opened.vwm")),
        );
        editor.advance_edit_buffer(tuning + DEBOUNCE * 3);
        complete(editor, tuning + DEBOUNCE * 3);
        assert_eq!(
            device.calls.lock().unwrap()[4],
            Call::Full("Opened file".into())
        );
        let (_, records) = capture.finish();
        let stages = |trace: &Operation| {
            let operation = serde_json::to_value(trace.id()).unwrap();
            records
                .iter()
                .filter(|r| r["operation"] == operation)
                .map(|r| {
                    (
                        r["action"]["stage"].as_str(),
                        r["disposition"].as_str().unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            stages(&first_trace),
            [(Some("queue"), "queued"), (Some("supersede"), "cancelled")]
        );
        assert_eq!(
            stages(&latest_trace),
            [
                (Some("coalesce"), "coalesced"),
                (Some("hold_off"), "blocked"),
                (Some("dispatch"), "accepted"),
                (None, "applied"),
            ]
        );
    }

    #[test]
    fn closed_switches_refuse_sends_and_manual_get_keeps_the_library() {
        let (_, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        let now = Instant::now();
        for action in [Action::Automatic, Action::Send] {
            assert!(
                editor
                    .live_edit
                    .start(action, editor.live_model(), None, diagnostics::begin())
                    .is_err()
            );
        }
        assert!(device.calls.lock().unwrap().is_empty());

        editor.live_edit.fake_unlocked = true;
        let before = editor.document.as_ref().unwrap().as_bytes().to_vec();
        let initial = editor.document.as_ref().unwrap().preset().name().to_owned();
        editor.start_edit_buffer_with(
            Action::Send,
            editor.live_model(),
            None,
            diagnostics::begin(),
        );
        complete(editor, now);
        editor.get_edit_buffer();
        complete(editor, now);
        assert_eq!(
            *device.calls.lock().unwrap(),
            [Call::Full(initial), Call::Get]
        );
        assert_eq!(
            editor.document.as_ref().unwrap().preset().name(),
            "Working buffer"
        );
        assert_eq!(
            editor.parked_library.as_ref().unwrap().document.as_bytes(),
            before
        );
        assert!(!editor.dirty());
        assert!(!editor.live_edit.enabled);
    }

    #[test]
    fn historical_library_cannot_supply_the_working_buffer_send() {
        use super::super::LibraryOrigin;
        use std::time::SystemTime;

        let (_, mut app) = app();
        let editor = app.variax_mut();
        editor
            .adopt_startup_library(
                variax_workbench::bundle::BundleFile::new_default_bundle().unwrap(),
                LibraryOrigin::Download(SystemTime::UNIX_EPOCH),
            )
            .unwrap();
        let device = connect(editor, None);
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        let now = Instant::now();
        editor.start_edit_buffer_with(
            Action::Send,
            editor.live_model(),
            None,
            diagnostics::begin(),
        );
        editor.advance_edit_buffer(now);
        editor.advance_edit_buffer(now + DEBOUNCE);
        assert!(!editor.live_edit.busy());
        assert!(editor.live_edit.queued.is_none());
        assert!(device.calls.lock().unwrap().is_empty());

        editor.get_edit_buffer();
        complete(editor, now);
        assert_eq!(*device.calls.lock().unwrap(), [Call::Get]);
        editor.return_to_library();
        assert!(editor.has_historical_guitar_library());
    }

    #[test]
    fn disconnect_cancels_the_verified_attachment_worker_and_discards_queued_edits() {
        let (_, mut app) = app();
        let editor = app.variax_mut();
        let (tx, rx) = mpsc::channel();
        let device = connect(editor, Some(tx));
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        let now = Instant::now();
        editor.advance_edit_buffer(now);
        let timeout = Instant::now() + Duration::from_secs(2);
        while device.calls.lock().unwrap().is_empty() {
            assert!(Instant::now() < timeout);
            std::thread::yield_now();
        }
        editor.change(|preset| preset.rename("Keep locally"));
        editor.advance_edit_buffer(now + DEBOUNCE);
        editor.observe_device(None);
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        complete(editor, now + DEBOUNCE * 2);
        assert_eq!(device.calls.lock().unwrap().len(), 1);
        assert!(editor.live_edit.queued.is_none() && editor.live_edit.verified.is_none());
        assert!(!editor.live_edit.enabled());
        assert!(editor.dirty());
    }
}
