//! Workbench editor-side scheduling. The device adapter is supplied by #245.
#[cfg(test)]
use super::TUNING;
use super::diagnostics::{
    self, Command, Disposition, EditorAction, LiveStage, Operation, WidgetInput,
};
use super::{FamilyTab, PresetFile, VariaxEditor, egui, live_attachment::Attachment};
use line6_devices::family::variax::{Preset, procedures::Image};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use variax_workbench::{
    hardware_gates::{
        Gate, VARIAX_LIVE_EDIT_SEND_LOCKED, VARIAX_PRESET_SELECT_LOCKED, run_if_unlocked,
    },
    variax_live_buffer::{
        DEBOUNCE, LIVE_EDIT_LOCK_REASON, MANUAL_EDIT_BUFFER_SEND_LOCKED, MANUAL_SEND_LOCK_REASON,
        Previous,
    },
};

/// Operations hold the rig lock and finish the USB session before returning.
/// Working-buffer sends retain the transmitted image for subsequent differences. Preset selection reports the
/// Program Change transfer and checked release separately.
pub(super) trait EditBufferDevice: Send + Sync {
    fn send(
        &self,
        attachment: &Attachment,
        model: &PresetFile,
        previous: Option<&Previous>,
        cancel: &AtomicBool,
    ) -> Result<Image, String>;

    fn program(
        &self,
        attachment: &Attachment,
        preset: Preset,
        cancel: &AtomicBool,
    ) -> Result<ProgramSend, String>;

    fn supports_buffer(&self) -> bool {
        true
    }

    fn get(&self, attachment: &Attachment, cancel: &AtomicBool) -> Result<PresetFile, String>;
}

pub(super) struct ProgramSend {
    pub(super) send: Result<(), String>,
    pub(super) release: Result<(), String>,
}

enum Request {
    Send {
        model: PresetFile,
        previous: Option<Previous>,
    },
    Program(Preset),
    Get,
}

enum Reply {
    Sent(Box<Image>),
    Program(ProgramSend),
    Current(PresetFile),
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
}

#[derive(Clone, Copy)]
enum Action {
    Automatic,
    Select,
    Program(Preset),
    Send,
    Get,
    GetPlayback,
}

impl Action {
    fn command(self) -> Command {
        match self {
            Self::Automatic => Command::LiveEditUpdate,
            Self::Select => Command::LoadSlot,
            Self::Program(_) => Command::SelectDevicePreset,
            Self::Send => Command::SendEditBuffer,
            Self::Get | Self::GetPlayback => Command::GetEditBuffer,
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

struct Selection {
    position: (usize, usize),
    input: WidgetInput,
    trace: Operation,
}

struct Work {
    trace: Operation,
    action: Action,
    model: Option<Model>,
    selection: Option<Selection>,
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
    sent: Option<(Model, Box<Image>)>,
    selections: VecDeque<Selection>,
    queued: Option<QueuedEdit>,
    edit_trace: Option<Operation>,
    worker: Option<Work>,
    fetched: Option<(PresetFile, Operation)>,
    #[cfg(test)]
    fake_unlocked: bool,
    #[cfg(test)]
    fake_program_unlocked: bool,
}

impl LiveEdit {
    pub(super) fn new(_preferences: Option<&std::path::Path>) -> Self {
        #[cfg(all(any(target_os = "linux", target_os = "macos"), not(test)))]
        {
            let mut state = Self::default();
            state.device = Some(Arc::new(super::procedure_device::EditorDevice::new(
                _preferences,
            )));
            state
        }
        #[cfg(any(not(any(target_os = "linux", target_os = "macos")), test))]
        Self::default()
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn shows_operation_progress(&self) -> bool {
        self.worker.as_ref().is_some_and(|work| {
            matches!(
                work.action,
                Action::Send | Action::Get | Action::GetPlayback
            )
        })
    }

    pub(super) fn selecting(&self) -> bool {
        !self.selections.is_empty()
            || self
                .worker
                .as_ref()
                .is_some_and(|work| work.selection.is_some())
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn observe(&mut self, attachment: Option<Attachment>) {
        if self.attachment != attachment {
            self.stop();
            if let Some((_, trace)) = self.fetched.take() {
                record(&trace, Action::Get, Disposition::Cancelled);
            }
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
        self.discard_selections();
        if let Some(work) = &self.worker {
            work.cancel.store(true, Ordering::Relaxed);
        }
        self.seen = None;
        self.discard_queue();
        self.sent = None;
    }

    fn discard_selections(&mut self) {
        for selection in self.selections.drain(..) {
            selection.trace.variax_editor(
                EditorAction::Selection {
                    old: None,
                    new: selection.position.into(),
                    input: selection.input,
                },
                Disposition::Cancelled,
            );
        }
    }

    pub(super) fn stop(&mut self) {
        self.enabled = false;
        self.discard_selections();
        self.seen = None;
        self.discard_queue();
        self.sent = None;
        if let Some(work) = &self.worker {
            work.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn permits(&self, action: Action) -> bool {
        #[cfg(test)]
        if matches!(action, Action::Program(_)) && self.fake_program_unlocked
            || !matches!(action, Action::Program(_) | Action::GetPlayback) && self.fake_unlocked
        {
            return true;
        }
        match action {
            Action::Automatic | Action::Select => !VARIAX_LIVE_EDIT_SEND_LOCKED,
            Action::Program(_) => !VARIAX_PRESET_SELECT_LOCKED,
            Action::Send => !MANUAL_EDIT_BUFFER_SEND_LOCKED,
            Action::Get => true,
            Action::GetPlayback => {
                !variax_workbench::variax_live_buffer::GET_EDIT_BUFFER_PLAYBACK_LOCKED
            }
        }
    }

    fn ready(&self, action: Action) -> bool {
        self.permits(action)
            && self.device.as_ref().is_some_and(|device| {
                matches!(action, Action::Program(_)) || device.supports_buffer()
            })
            && self.attachment.is_some()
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
        selection: Option<Selection>,
        trace: Operation,
    ) -> Result<(), String> {
        if self.busy() || !self.ready(action) {
            return Err("The Variax edit buffer is unavailable.".into());
        }
        let device = Arc::clone(self.device.as_ref().expect("verified adapter"));
        let attachment = self.attachment.clone().expect("verified attachment");
        let request = match action {
            Action::Get => Request::Get,
            Action::Program(preset) => Request::Program(preset),
            _ => {
                let target = model.as_ref().ok_or("Select a Variax model first.")?;
                let previous = self.sent.as_ref().and_then(|(before, image)| {
                    (matches!(action, Action::Automatic) && before.same_location(target))
                        .then(|| Previous::new(image.clone(), &before.preset, &target.preset))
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
            .spawn(move || {
                worker_trace.observe_device(|| {
                    run_if_unlocked(gate, || {
                        if worker_cancel.load(Ordering::Relaxed) {
                            return Err("Edit-buffer operation cancelled.".into());
                        }
                        match request {
                            Request::Send { model, previous } => device
                                .send(&attachment, &model, previous.as_ref(), &worker_cancel)
                                .map(|image| Reply::Sent(Box::new(image))),
                            Request::Program(preset) => device
                                .program(&attachment, preset, &worker_cancel)
                                .map(Reply::Program),
                            Request::Get => {
                                device.get(&attachment, &worker_cancel).map(Reply::Current)
                            }
                        }
                    })
                })
            })
            .map_err(|error| format!("Could not start the Variax edit-buffer worker: {error}"))?;
        self.worker = Some(Work {
            trace,
            action,
            model,
            selection,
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
        self.live_edit.sent = None;
    }

    pub(super) fn live_tone_followed(&mut self, position: f32) {
        if !self.live_edit.enabled() {
            return;
        }
        let Some(model) = self.live_model() else {
            return;
        };
        let live = &mut self.live_edit;
        if live.seen.is_none() && live.edit_trace.is_none() {
            live.seen = Some(model);
            return;
        }
        // Advance only the tone field in the comparison and queued models.
        // A physical knob turn must neither queue a send nor consume a user edit.
        for tracked in live
            .seen
            .iter_mut()
            .chain(live.queued.iter_mut().map(|edit| &mut edit.model))
            .filter(|tracked| tracked.same_location(&model))
        {
            // A previously staged local edit may have saved tone disabled.
            // Preserve that difference so the normal staging path sees it.
            let _ = tracked
                .preset
                .set_parameter(super::WIRING, 0x200004, 1, position.to_bits());
        }
    }

    /// Returns true when the UI must wait for a device result before selecting.
    pub(super) fn live_select_explicit(
        &mut self,
        position: (usize, usize),
        input: WidgetInput,
        trace: Operation,
    ) -> bool {
        let action = self.selection_target(position).map(|(action, _)| action);
        let admitted = action.filter(|action| self.live_edit.ready(*action));
        if admitted.is_none() && !self.live_edit.selecting() {
            if let Some(action) = action {
                record(&trace, action, Disposition::Blocked);
            }
            return false;
        }
        let selection = Selection {
            position,
            input,
            trace,
        };
        if !self.edit_buffer_available() {
            self.record_selection(&selection, Disposition::Blocked);
            self.status = "Guitar is busy. The current preset was kept.".into();
            return true;
        }
        if let Some(action) = admitted {
            dispatch(
                &selection.trace,
                action,
                LiveStage::Queue,
                Disposition::Queued,
            );
        }
        self.live_edit.discard_queue();
        self.live_edit.selections.push_back(selection);
        self.start_next_selection();
        true
    }

    fn selection_target(&self, (bank, slot): (usize, usize)) -> Option<(Action, Model)> {
        if self.has_historical_guitar_library() {
            return None;
        }
        let document = self.document.as_ref()?;
        let preset = document.banks()?.get(bank)?.presets().get(slot)?;
        if !preset.is_legacy_electric() {
            return None;
        }
        let action = if self.has_current_guitar_library() && !document.slot_is_unsent(bank, slot) {
            Action::Program(Preset::new(
                u8::try_from(bank).ok()?,
                u8::try_from(slot).ok()?,
            )?)
        } else if self.live_edit.enabled() {
            Action::Select
        } else {
            return None;
        };
        Some((
            action,
            Model {
                generation: self.live_edit.generation,
                position: Some((bank, slot)),
                preset: preset.clone(),
            },
        ))
    }

    fn start_next_selection(&mut self) {
        if self.live_edit.busy() || !self.edit_buffer_available() || self.opening_file {
            return;
        }
        let Some(selection) = self.live_edit.selections.pop_front() else {
            return;
        };
        let Some((action, model)) = self
            .selection_target(selection.position)
            .filter(|(action, _)| self.live_edit.ready(*action))
        else {
            match self.apply_selection(&selection) {
                Ok(()) => {
                    self.status = "Preset selected offline.".into();
                    self.error = None;
                }
                Err(error) => {
                    self.record_selection(&selection, Disposition::Failed);
                    self.selection_failed(error);
                }
            }
            return;
        };
        let trace = selection.trace.clone();
        match self
            .live_edit
            .start(action, Some(model), Some(selection), trace.clone())
        {
            Ok(()) => {
                self.error = None;
                self.status = "Switching guitar preset…".into();
            }
            Err(error) => {
                record(&trace, action, Disposition::Failed);
                self.selection_failed(error);
            }
        }
    }

    fn record_selection(&self, selection: &Selection, disposition: Disposition) {
        selection.trace.variax_editor(
            EditorAction::Selection {
                old: self
                    .document
                    .as_ref()
                    .and_then(|document| document.selection())
                    .map(Into::into),
                new: selection.position.into(),
                input: selection.input,
            },
            disposition,
        );
    }

    fn apply_selection(&mut self, selection: &Selection) -> Result<(), String> {
        let previous = self
            .document
            .as_ref()
            .and_then(|document| document.selection());
        let (bank, slot) = selection.position;
        self.document
            .as_mut()
            .ok_or("The guitar library was closed.")?
            .select(bank, slot)?;
        selection.trace.variax_editor(
            EditorAction::Selection {
                old: previous.map(Into::into),
                new: selection.position.into(),
                input: selection.input,
            },
            Disposition::Applied,
        );
        self.drag_origin = None;
        self.clear_text_drafts();
        self.live_selection_followed();
        Ok(())
    }

    fn selection_failed(&mut self, error: String) {
        self.live_edit.sent = None;
        self.status = "Guitar preset switch failed. The editor kept its current preset.".into();
        self.error = Some(error);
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
            .on_disabled_hover_text(LIVE_EDIT_LOCK_REASON);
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
        let send = ui
            .add_enabled(
                idle && self.has_edit_buffer_model() && self.live_edit.ready(Action::Send),
                egui::Button::new("Send Edit Buffer"),
            )
            .on_disabled_hover_text(if MANUAL_EDIT_BUFFER_SEND_LOCKED {
                MANUAL_SEND_LOCK_REASON
            } else {
                "The Variax edit buffer is unavailable."
            });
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
            self.start_edit_buffer_with(Action::Send, self.live_model(), trace);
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
            self.read_edit_buffer(trace);
            ui.close();
        }
    }

    #[cfg(test)]
    pub(super) fn get_edit_buffer(&mut self) {
        self.read_edit_buffer(diagnostics::begin());
    }

    fn read_edit_buffer(&mut self, trace: Operation) {
        if !self.device_sync.stopped_after_store()
            && !self.is_reading()
            && !self.follow.disconnected()
        {
            self.start_edit_buffer_with(Action::Get, self.live_model(), trace);
        } else {
            record(&trace, Action::Get, Disposition::Blocked);
        }
    }

    pub(super) fn accept_get_edit_buffer(&mut self) {
        let Some((preset, trace)) = self.live_edit.fetched.take() else {
            return;
        };
        record(&trace, Action::Get, Disposition::Applied);
        self.adopt_opened_document(
            super::EditorDocument::from_preset(preset, "Guitar working buffer".into()),
            None,
        );
        let model = self.live_model();
        self.live_edit.seen = model.clone();
        self.live_edit.sent = None;
        self.status = "Read the guitar working buffer.".into();
        if self.live_edit.ready(Action::GetPlayback) {
            self.start_edit_buffer_with(Action::GetPlayback, model, trace);
        }
    }

    pub(super) fn cancel_get_edit_buffer(&mut self) {
        if let Some((_, trace)) = self.live_edit.fetched.take() {
            record(&trace, Action::Get, Disposition::Cancelled);
            if self.live_edit.ready(Action::GetPlayback) {
                self.start_edit_buffer_with(Action::GetPlayback, self.live_model(), trace);
            }
        }
    }

    fn start_edit_buffer_with(&mut self, action: Action, model: Option<Model>, trace: Operation) {
        if !matches!(action, Action::Get) && self.has_historical_guitar_library() {
            record(&trace, action, Disposition::Blocked);
            return;
        }
        match self.live_edit.start(action, model, None, trace.clone()) {
            Ok(()) => {
                self.error = None;
                if !matches!(action, Action::Automatic) {
                    self.status = match action {
                        Action::Get => "Reading guitar working buffer…",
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
            selection: None,
            generation: self.live_edit.generation,
            cancel: Arc::new(AtomicBool::new(false)),
            thread: std::thread::spawn(move || {
                let _ = wait.recv();
                Ok(Reply::Sent(Box::new(
                    [0; line6_devices::family::variax::procedures::PROGRAM_BYTES],
                )))
            }),
        });
        finish
    }

    pub(super) fn poll_edit_buffer(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.advance_edit_buffer(now);
        if self.live_edit.enabled() || self.live_edit.busy() || self.live_edit.selecting() {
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
        }
        if self
            .live_edit
            .worker
            .as_ref()
            .is_some_and(|work| work.thread.is_finished())
        {
            self.finish_edit_buffer();
            if self.live_edit.selecting() {
                return;
            }
        }
        self.start_next_selection();
        if self.live_edit.selecting()
            || !self.live_edit.enabled()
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
                .sent
                .as_ref()
                .is_some_and(|(sent, _)| sent.same(&model))
            {
                self.start_edit_buffer_with(Action::Automatic, Some(model), trace);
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
            if let Some(selection) = &work.selection {
                self.record_selection(selection, Disposition::Cancelled);
            }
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
                _ => "Guitar operation stopped. The active model could not be confirmed.",
            }
            .into();
            self.error = result.err();
            return;
        }
        if let Some(selection) = work.selection {
            let (result, release) = match result {
                Ok(Reply::Program(program)) => (program.send.map(|()| None), program.release),
                Ok(Reply::Sent(image)) => (Ok(Some(image)), Ok(())),
                Ok(Reply::Current(..)) => {
                    (Err("Unexpected Variax selection result.".into()), Ok(()))
                }
                Err(error) => (Err(error), Ok(())),
            };
            match result.and_then(|image| self.apply_selection(&selection).map(|()| image)) {
                Ok(image) => {
                    record(&work.trace, work.action, Disposition::Applied);
                    self.status = if let Some(image) = image {
                        self.live_edit.sent = work.model.map(|model| (model, image));
                        "Sent the guitar working buffer."
                    } else {
                        "Guitar preset selected."
                    }
                    .into();
                }
                Err(error) => {
                    self.record_selection(&selection, Disposition::Failed);
                    record(&work.trace, work.action, Disposition::Failed);
                    self.selection_failed(error);
                }
            }
            if let Err(release) = release {
                self.error = Some(match self.error.take() {
                    Some(error) => format!("{error}. {release}"),
                    None => release,
                });
                self.live_edit.stop();
            }
            return;
        }
        match (work.action, result) {
            (Action::Automatic | Action::Send | Action::GetPlayback, Ok(Reply::Sent(image))) => {
                record(&work.trace, work.action, Disposition::Applied);
                self.live_edit.sent = work.model.map(|model| (model, image));
                if matches!(work.action, Action::Send) {
                    self.status = "Sent the guitar working buffer.".into();
                }
            }
            (Action::Get, Ok(Reply::Current(preset))) if preset.is_legacy_electric() => {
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
                self.live_edit.fetched = Some((preset, work.trace.clone()));
                if self.dirty() {
                    Self::with_operation(&work.trace, || {
                        self.pend(super::GuitarPending::Open(
                            super::OpenDestination::EditBuffer,
                        ));
                    });
                } else {
                    self.accept_get_edit_buffer();
                }
            }
            (_, result) => {
                record(&work.trace, work.action, Disposition::Failed);
                self.live_edit.stop();
                self.error = Some(
                    result
                        .err()
                        .unwrap_or_else(|| "Unexpected Variax edit-buffer result.".into()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    mod selection_tests;

    use super::*;
    use crate::editor::tests::app;
    use std::sync::{Mutex, mpsc};

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        Full(String),
        Transition(String),
        Difference { before: String, after: String },
        Program(Preset),
        Get,
    }

    struct Fake {
        attachment: Attachment,
        calls: Mutex<Vec<Call>>,
        result: PresetFile,
        cancelled: Option<mpsc::Sender<()>>,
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

        fn program(
            &self,
            attachment: &Attachment,
            preset: Preset,
            _: &AtomicBool,
        ) -> Result<ProgramSend, String> {
            assert!(attachment == &self.attachment);
            self.calls.lock().unwrap().push(Call::Program(preset));
            Ok(ProgramSend {
                send: Ok(()),
                release: Ok(()),
            })
        }

        fn get(&self, attachment: &Attachment, _: &AtomicBool) -> Result<PresetFile, String> {
            assert!(attachment == &self.attachment);
            self.calls.lock().unwrap().push(Call::Get);
            Ok(self.result.clone())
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
    fn normal_slider_coalesces_into_one_difference_with_the_edit_operation() {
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
        let assert_wire = |operation: &serde_json::Value, reads| {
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
            assert_eq!(
                transport.iter().any(|r| r["observation"]["stage"] == "Poll"
                    && r["observation"]["outcome"] == "Packet"),
                reads,
            );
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
            assert_wire(operation, command == "get_edit_buffer");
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
    fn physical_tone_changes_only_saved_positions_and_never_queues_an_echo() {
        use super::super::WIRING;
        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        editor.live_edit.fake_unlocked = true;
        editor.live_edit.enabled = true;
        editor.change(|preset| preset.set_parameter(WIRING, 0x200005, 0, 0));
        editor.live_selection_followed();

        let now = Instant::now();
        let before = editor.document.as_ref().unwrap().as_bytes().to_vec();
        editor.follow.test_tone_position(31, now);
        editor.advance_follow(&ctx);
        editor.advance_edit_buffer(now);
        assert_eq!(editor.document.as_ref().unwrap().as_bytes(), before);
        assert!(editor.live_edit.queued.is_none());

        editor.change(|preset| preset.set_parameter(WIRING, 0x200005, 0, 1));
        editor.live_selection_followed();
        editor.follow.test_tone_position(63, now + DEBOUNCE);
        editor.advance_follow(&ctx);
        editor.advance_edit_buffer(now + DEBOUNCE);
        assert_eq!(editor.float(WIRING, 0x200004), Some(63.0 / 127.0));
        assert!(editor.live_edit.queued.is_none());
        assert!(device.calls.lock().unwrap().is_empty());

        editor.change(|preset| preset.rename("Pending local edit"));
        let staged = now + 2 * DEBOUNCE;
        editor.advance_edit_buffer(staged);
        let queued = editor.live_edit.queued.as_ref().unwrap().deadline;
        editor.follow.test_tone_position(80, staged);
        editor.advance_follow(&ctx);
        editor.advance_edit_buffer(staged);
        let local_edit = editor.live_edit.queued.as_ref().unwrap();
        assert_eq!(local_edit.deadline, queued);
        assert_eq!(local_edit.model.preset.name(), "Pending local edit");
        assert_eq!(editor.float(WIRING, 0x200004), Some(80.0 / 127.0));
        assert!(device.calls.lock().unwrap().is_empty());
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
        assert_eq!(editor.document.as_ref().unwrap().selection(), Some((0, 0)));
        complete(editor, Instant::now());
        assert_eq!(editor.document.as_ref().unwrap().selection(), Some((1, 0)));
        let bank_model = editor.document.as_ref().unwrap().preset().name().to_owned();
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
        editor.start_edit_buffer_with(Action::Send, editor.live_model(), diagnostics::begin());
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
    fn get_reads_before_asking_and_cancel_preserves_dirty_model_with_playback_locked() {
        let (_, mut app) = app();
        let editor = app.variax_mut();
        editor.open_example();
        let device = connect(editor, None);
        editor.change(|preset| preset.rename("Unsaved model"));
        let bytes = editor.document.as_ref().unwrap().as_bytes().to_vec();

        editor.get_edit_buffer();
        assert!(editor.pending.is_none());
        complete(editor, Instant::now());
        assert!(matches!(
            editor.pending,
            Some(super::super::GuitarPending::Open(
                super::super::OpenDestination::EditBuffer,
            ))
        ));
        assert!(editor.live_edit.fetched.is_some());
        editor.cancel_get_edit_buffer();
        assert_eq!(*device.calls.lock().unwrap(), [Call::Get]);
        assert_eq!(editor.document.as_ref().unwrap().as_bytes(), bytes);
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
        editor.start_edit_buffer_with(Action::Send, editor.live_model(), diagnostics::begin());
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
        assert!(editor.live_edit.queued.is_none() && editor.live_edit.sent.is_none());
        assert!(!editor.live_edit.enabled());
        assert!(editor.dirty());
    }
}
