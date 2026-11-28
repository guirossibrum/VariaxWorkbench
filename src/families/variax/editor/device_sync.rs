use super::diagnostics::{
    self, Command, Decision, Dialog, Disposition, EditorAction, Operation, WidgetInput,
};
use super::{FamilyTab, PresetFile, VariaxEditor, egui, live_attachment::Attachment};
use line6_devices::family::variax::{Preset, procedures::Image};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread::JoinHandle,
    time::Duration,
};
use variax_workbench::ui::interaction::button_input;

const WRITE_TO_DEVICE_LOCKED: bool = true;
const SYNC_TO_DEVICE_LOCKED: bool = true;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    WriteSelected,
    Sync,
    ReadUnmodified,
}

impl Action {
    pub(super) fn permitted(self) -> bool {
        match self {
            Self::WriteSelected => !WRITE_TO_DEVICE_LOCKED,
            Self::Sync => !SYNC_TO_DEVICE_LOCKED,
            Self::ReadUnmodified => true,
        }
    }

    fn command(self) -> Command {
        match self {
            Self::WriteSelected => Command::WriteToDevice,
            Self::Sync => Command::Sync,
            Self::ReadUnmodified => Command::ReadUnmodified,
        }
    }

    pub(super) fn writes(self) -> bool {
        self != Self::ReadUnmodified
    }
}

type Position = (usize, usize);
type ModelUpdate = (usize, usize, PresetFile);

pub(super) struct Target {
    pub(super) position: Preset,
    pub(super) model: PresetFile,
}

#[derive(Default)]
pub(super) struct Report {
    pub(super) verified: Vec<ModelUpdate>,
    pub(super) images: Vec<(Preset, Box<Image>)>,
    pub(super) error: Option<String>,
    pub(super) store_unknown: bool,
}

enum Prompt {
    Choose(Vec<Position>),
    Confirm(Action, Vec<Position>),
}

struct Worker {
    action: Action,
    trace: Operation,
    document_generation: u64,
    cancel: Arc<AtomicBool>,
    status: Receiver<String>,
    thread: JoinHandle<Report>,
}

#[cfg(test)]
type SyncFixture = fn(Action, &[Target], &AtomicBool) -> Report;

#[derive(Default)]
pub(super) struct DeviceSync {
    attachment: Option<Attachment>,
    prompt: Option<Prompt>,
    prompt_trace: Option<Operation>,
    pub(super) imported_backup: Option<PathBuf>,
    worker: Option<Worker>,
    unsafe_store: bool,
    #[cfg(test)]
    fixture: Option<SyncFixture>,
}

impl DeviceSync {
    pub(super) fn observe(&mut self, attachment: Option<Attachment>) {
        if self.attachment != attachment {
            self.cancel();
            self.dismiss_prompt();
            self.attachment = attachment;
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn stopped_after_store(&self) -> bool {
        self.unsafe_store
    }

    pub(super) fn prompting(&self) -> bool {
        self.prompt.is_some()
    }

    pub(super) fn dismiss_prompt(&mut self) {
        self.prompt = None;
        if let Some(trace) = self.prompt_trace.take() {
            trace.variax_editor(
                EditorAction::Decision {
                    dialog: Dialog::Sync,
                    decision: Decision::Cancel,
                    input: WidgetInput::Other,
                },
                Disposition::Cancelled,
            );
        }
    }

    pub(super) fn cancel(&self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for DeviceSync {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.thread.join();
        }
    }
}

#[cfg(any(not(target_os = "linux"), test))]
pub(super) fn unavailable(
    _: Action,
    _: &Attachment,
    _: (Option<&std::path::Path>, Option<&std::path::Path>),
    _: &[Target],
    _: &AtomicBool,
    _: &mpsc::Sender<String>,
) -> Report {
    Report {
        error: Some("Variax library device actions are unavailable in this build.".into()),
        ..Default::default()
    }
}

impl VariaxEditor {
    pub(super) fn modified_guitar_positions(&self) -> Vec<Position> {
        if !self.has_current_guitar_library() {
            return Vec::new();
        }
        let Some(document) = &self.document else {
            return Vec::new();
        };
        Preset::all()
            .map(|p| (usize::from(p.bank()), usize::from(p.slot())))
            .filter(|&(bank, slot)| document.slot_is_unsent(bank, slot))
            .collect()
    }

    pub(super) fn sync_ready(&self, action: Action) -> bool {
        cfg!(target_os = "linux")
            && self.has_current_guitar_library()
            && self.sync_permitted(action)
            && self.device_sync.attachment.is_some()
            && !self.device_sync.unsafe_store
            && !self.follow.disconnected()
            && !self.live_edit.busy()
            && !self.is_reading()
            && !self.opening_file
    }

    fn sync_permitted(&self, action: Action) -> bool {
        #[cfg(test)]
        if self.device_sync.fixture.is_some() {
            return true;
        }
        action.permitted()
    }

    pub(super) fn sync_button(&mut self, ui: &mut egui::Ui) {
        if self.has_current_guitar_library() {
            let sync = ui.add_enabled(
                !self.is_reading() && !self.blocking_prompt(),
                egui::Button::new("Sync"),
            );
            #[cfg(test)]
            self.slot_file_buttons.insert("sync-button", sync.rect);
            if let Some(input) = button_input(&sync) {
                let positions = self.modified_guitar_positions();
                self.device_sync.prompt_trace = Some(diagnostics::action(
                    EditorAction::Command {
                        command: Command::Sync,
                        input,
                    },
                    if positions.is_empty() {
                        Disposition::NoOp
                    } else {
                        Disposition::Accepted
                    },
                ));
                self.device_sync.prompt = Some(Prompt::Choose(positions));
            }
        }
    }

    pub(super) fn confirm_position_action(
        &mut self,
        action: Action,
        position: Position,
        trace: Operation,
    ) {
        if self.sync_ready(action) {
            self.device_sync.prompt = Some(Prompt::Confirm(action, vec![position]));
            self.device_sync.prompt_trace = Some(trace);
        } else {
            trace.variax_editor(
                EditorAction::Command {
                    command: action.command(),
                    input: WidgetInput::Other,
                },
                Disposition::Blocked,
            );
        }
    }

    pub(super) fn sync_dialog(&mut self, ctx: &egui::Context) {
        if self.device_sync.busy() {
            egui::Modal::new(egui::Id::new("variax-sync-progress")).show(ctx, |ui| {
                ui.heading("Guitar library");
                ui.label(&self.status);
                if let Some(input) = button_input(&ui.button("Cancel remaining work")) {
                    if let Some(worker) = &self.device_sync.worker
                        && !worker.cancel.load(Ordering::Relaxed)
                    {
                        worker.trace.variax_editor(
                            EditorAction::Decision {
                                dialog: Dialog::Sync,
                                decision: Decision::Cancel,
                                input,
                            },
                            Disposition::Cancelled,
                        );
                    }
                    self.device_sync.cancel();
                }
            });
            return;
        }
        let Some(prompt) = self.device_sync.prompt.take() else {
            return;
        };
        let trace = self
            .device_sync
            .prompt_trace
            .take()
            .unwrap_or_else(diagnostics::begin);
        let record = |decision, input, disposition| {
            trace.variax_editor(
                EditorAction::Decision {
                    dialog: Dialog::Sync,
                    decision,
                    input,
                },
                disposition,
            )
        };
        let modal = egui::Modal::new(egui::Id::new("variax-sync")).show(ctx, |ui| {
            match &prompt {
                Prompt::Choose(positions) if positions.is_empty() => {
                    ui.heading("Nothing to do");
                    ui.label("There are no modified tones!");
                    button_input(&ui.button("OK")).map(|input| {
                        record(Decision::Acknowledge, input, Disposition::NoOp);
                        None
                    })
                }
                Prompt::Choose(positions) => {
                    ui.heading("Sync");
                    ui.label(format!("There are {} modified Models.", positions.len()));
                    let write = ui.add_enabled(self.sync_ready(Action::Sync), egui::Button::new("Save modified Models to Variax"))
                        .on_disabled_hover_text("Sync stores await their first owner test and require a verified guitar.");
                    #[cfg(test)]
                    self.slot_file_buttons.insert("sync-write", write.rect);
                    if let Some(input) = button_input(&write) {
                        record(Decision::Write, input, Disposition::Accepted);
                        return Some(Some(Prompt::Confirm(Action::Sync, positions.clone())));
                    }
                    let read = ui.add_enabled(self.sync_ready(Action::ReadUnmodified), egui::Button::new("Revert to unmodified Models"));
                    #[cfg(test)]
                    self.slot_file_buttons.insert("sync-read", read.rect);
                    button_input(&read).map(|input| {
                        record(Decision::ReadUnmodified, input, Disposition::Accepted);
                        Some(Prompt::Confirm(Action::ReadUnmodified, positions.clone()))
                    })
                }
                Prompt::Confirm(action, positions) => {
                    let (title, detail, button) = if action.writes() {
                        ("Overwrite?", "Replace the stored guitar models at these positions?", "Overwrite")
                    } else {
                        ("Read unmodified from device?", "Reload the guitar’s saved models into these positions?", "Read unmodified")
                    };
                    ui.heading(title);
                    ui.label(detail);
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        if let Some(banks) = self.document.as_ref().and_then(|doc| doc.banks()) {
                            for &(bank, slot) in positions {
                                ui.label(format!("{} {} · {}", banks[bank].name, slot + 1, banks[bank].presets()[slot].name()));
                            }
                        }
                    });
                    ui.label("The guitar will play the last position read or verified.");
                    let confirm = ui.add_enabled(self.sync_ready(*action), egui::Button::new(button));
                    #[cfg(test)]
                    self.slot_file_buttons.insert("sync-confirm", confirm.rect);
                    if let Some(input) = button_input(&confirm) {
                        record(Decision::Confirm, input, Disposition::Accepted);
                        if let Err(error) = self.start_device_sync(*action, positions, trace.clone()) {
                            trace.variax_editor(EditorAction::Command { command: action.command(), input: WidgetInput::Other },
                                Disposition::Failed);
                            self.error = Some(error);
                        }
                        Some(None)
                    } else {
                        None
                    }
                }
            }.or_else(|| button_input(&ui.button("Cancel")).map(|input| {
                record(Decision::Cancel, input, Disposition::Cancelled);
                None
            }))
        });
        if let Some(input) = diagnostics::modal_dismissal(&modal) {
            if modal.inner.is_none() {
                record(Decision::Cancel, input, Disposition::Cancelled);
            }
        } else {
            self.device_sync.prompt = modal.inner.unwrap_or(Some(prompt));
            self.device_sync.prompt_trace = self.device_sync.prompt.is_some().then_some(trace);
        }
    }

    fn start_device_sync(
        &mut self,
        action: Action,
        positions: &[Position],
        trace: Operation,
    ) -> Result<(), String> {
        if !self.sync_ready(action) || positions.is_empty() {
            return Err("The guitar library action is unavailable.".into());
        }
        let attachment = self
            .device_sync
            .attachment
            .clone()
            .ok_or("No verified guitar.")?;
        let banks = self
            .document
            .as_ref()
            .and_then(|doc| doc.banks())
            .ok_or("Open a guitar library first.")?;
        let targets = positions
            .iter()
            .map(|&(bank, slot)| {
                let position = u8::try_from(bank)
                    .ok()
                    .zip(u8::try_from(slot).ok())
                    .and_then(|(bank, slot)| Preset::new(bank, slot))
                    .ok_or("Invalid guitar position.")?;
                let model = banks
                    .get(bank)
                    .and_then(|bank| bank.presets().get(slot))
                    .ok_or("Missing guitar library position.")?
                    .clone();
                Ok(Target { position, model })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let preferences = self.preferences_path.clone();
        let imported_backup = self.device_sync.imported_backup.clone();
        let (send, status) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&cancel);
        self.live_edit.stop();
        if action.writes() {
            self.live_edit.forget_stored_images();
        }
        let worker_trace = trace.clone();
        #[cfg(test)]
        let fixture = self.device_sync.fixture;
        let thread = std::thread::Builder::new()
            .name("variax-library-sync".into())
            .spawn(move || {
                worker_trace.observe_device(|| {
                    #[cfg(test)]
                    if let Some(fixture) = fixture {
                        return fixture(action, &targets, &stopping);
                    }
                    execute(
                        action,
                        &attachment,
                        (preferences.as_deref(), imported_backup.as_deref()),
                        &targets,
                        &stopping,
                        &send,
                    )
                })
            })
            .map_err(|error| format!("Could not start guitar library worker: {error}"))?;
        self.error = None;
        self.status = "Checking guitar library…".into();
        self.device_sync.worker = Some(Worker {
            action,
            trace,
            document_generation: self.live_edit.document_generation(),
            cancel,
            status,
            thread,
        });
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn hold_fake_store(&mut self, report: Report) -> mpsc::Sender<()> {
        let (finish, wait) = mpsc::channel();
        let (_progress, status) = mpsc::channel();
        self.device_sync.worker = Some(Worker {
            action: Action::WriteSelected,
            trace: diagnostics::begin(),
            document_generation: self.live_edit.document_generation(),
            cancel: Arc::new(AtomicBool::new(false)),
            status,
            thread: std::thread::spawn(move || {
                let _ = wait.recv();
                report
            }),
        });
        finish
    }

    pub(super) fn poll_device_sync(&mut self, ctx: &egui::Context) {
        if self.follow.disconnected() {
            self.device_sync.cancel();
        }
        let Some(worker) = &self.device_sync.worker else {
            return;
        };
        if let Some(status) = worker.status.try_iter().last() {
            self.status = status;
        }
        if worker.thread.is_finished() {
            let worker = self
                .device_sync
                .worker
                .take()
                .expect("finished sync worker");
            let complete = |outcome| {
                worker.trace.variax_editor(
                    EditorAction::Command {
                        command: worker.action.command(),
                        input: WidgetInput::Other,
                    },
                    outcome,
                )
            };
            match worker.thread.join() {
                Ok(mut report) => {
                    let cancelled = worker.cancel.load(Ordering::Relaxed);
                    if cancelled
                        || worker.document_generation != self.live_edit.document_generation()
                    {
                        report.images.clear();
                    }
                    let failed = report.error.is_some() || report.store_unknown;
                    self.finish_device_sync(worker.action, report);
                    complete(if failed || self.error.is_some() {
                        Disposition::Failed
                    } else if cancelled {
                        Disposition::Cancelled
                    } else {
                        Disposition::Applied
                    });
                }
                Err(_) => {
                    complete(Disposition::Failed);
                    self.device_sync.unsafe_store |= worker.action.writes();
                    self.error = Some("The guitar library worker stopped unexpectedly.".into());
                }
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    fn finish_device_sync(&mut self, action: Action, report: Report) {
        self.device_sync.unsafe_store |= report.store_unknown;
        let count = report.verified.len();
        if count != 0
            && let Some(document) = &mut self.document
        {
            if let Err(error) = document.accept_guitar_models(&report.verified, !action.writes()) {
                self.error = Some(error);
                return;
            }
            if !action.writes() && report.error.is_none() {
                self.live_edit
                    .remember_stored_images(report.images, &report.verified);
            }
            self.clear_text_drafts();
        }
        self.status = if action.writes() {
            format!("Verified {count} stored model(s).")
        } else {
            format!("Read {count} unmodified model(s).")
        };
        self.error = report.error;
    }
}

#[cfg(all(target_os = "linux", not(test)))]
use super::procedure_device::sync as execute;
#[cfg(any(not(target_os = "linux"), test))]
use unavailable as execute;

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use super::super::refresh::tests::{
        attach, download, download_and_keep, verified_rig, verified_tab_for,
    };
    use super::super::{LibraryOrigin, refresh::tests::verified_tab};
    use super::*;
    #[cfg(target_os = "linux")]
    use crate::editor::tests::app;
    use std::time::SystemTime;
    use variax_workbench::{bundle::BundleFile, document::SlotBuffer};

    #[test]
    #[cfg(target_os = "linux")]
    fn sync_and_read_unmodified_keep_the_confirmation_and_exact_traffic_on_one_operation() {
        use super::super::{diagnostics::TestCapture, procedure_device::tests::checked_sync_wire};
        use egui::{Event, PointerButton, Pos2, Rect};

        for (decision_button, decision, completed_command) in [
            ("sync-read", "read_unmodified", "read_unmodified"),
            ("sync-write", "write", "sync"),
        ] {
            let (ctx, mut app) = app();
            ctx.style_mut(|style| style.animation_time = 0.);
            let editor = app.variax_mut();
            let tab = verified_tab();
            editor.observe_device(Some(&tab));
            editor
                .adopt_startup_library(
                    BundleFile::new_default_bundle().unwrap(),
                    LibraryOrigin::AttachedDownload(SystemTime::UNIX_EPOCH, tab.device.key),
                )
                .unwrap();
            editor.document.as_mut().unwrap().select(2, 1).unwrap();
            editor.change(|model| model.rename("Original"));
            assert_eq!(editor.modified_guitar_positions(), [(2, 1)]);
            editor.device_sync.fixture = Some(checked_sync_wire);

            let capture = TestCapture::open();
            let frame = |editor: &mut VariaxEditor, events| {
                diagnostics::with_log(&capture.log, || {
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                egui::vec2(800., 600.),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| editor.sync_button(ui));
                            editor.sync_dialog(ctx);
                        },
                    );
                });
            };
            for button in ["sync-button", decision_button, "sync-confirm"] {
                frame(editor, vec![]);
                frame(editor, vec![]);
                let pos = editor.slot_file_buttons[button].center();
                let pointer = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                };
                frame(editor, vec![Event::PointerMoved(pos), pointer(true)]);
                frame(editor, vec![pointer(false)]);
            }
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while editor.device_sync.busy() {
                assert!(std::time::Instant::now() < deadline);
                editor.poll_device_sync(&ctx);
                std::thread::yield_now();
            }
            assert!(editor.error.is_none(), "{:?}", editor.error);
            assert!(editor.modified_guitar_positions().is_empty());

            let (_, records) = capture.finish();
            let intent = records
                .iter()
                .find(|r| r["action"]["command"] == "sync" && r["disposition"] == "accepted")
                .unwrap();
            let operation = &intent["operation"];
            assert_eq!(intent["action"]["input"], "pointer");
            for decision in [decision, "confirm"] {
                assert!(records.iter().any(|r| &r["operation"] == operation
                    && r["action"]["decision"] == decision
                    && r["disposition"] == "accepted"));
            }
            let wire: Vec<_> = records
                .iter()
                .filter(|r| r["category"] == "transport")
                .collect();
            assert!(!wire.is_empty() && wire.iter().all(|r| &r["operation"] == operation));
            assert!(records.iter().any(|r| &r["operation"] == operation
                && r["action"]["command"] == completed_command
                && r["disposition"] == "applied"));
        }
    }

    #[test]
    fn paste_and_verified_operations_keep_file_and_guitar_baselines_separate() {
        let mut editor = VariaxEditor::new(&super::super::EditorDefaults {
            artwork: Default::default(),
            preferences: None,
            startup_panel: None,
        });
        let mut bundle = BundleFile::new_default_bundle().unwrap();
        let model = bundle.banks()[0].presets()[0].clone();
        let mut other = model.clone();
        other.rename("Edited").unwrap();
        bundle.replace(0, 1, &other).unwrap();
        let tab = verified_tab();
        editor.observe_device(Some(&tab));
        editor
            .adopt_startup_library(
                bundle,
                LibraryOrigin::AttachedDownload(SystemTime::UNIX_EPOCH, tab.device.key),
            )
            .unwrap();
        let doc = editor.document.as_mut().unwrap();
        doc.copy_to_slot_buffer(SlotBuffer::ModelClipboard).unwrap();
        doc.paste_into_guitar_position().unwrap();
        assert!(doc.slot_is_unsent(0, 0));
        assert!(!doc.is_dirty());
        doc.undo();
        assert!(!doc.slot_is_unsent(0, 0));
        doc.redo();
        doc.select(0, 1).unwrap();
        doc.paste_into_guitar_position().unwrap();
        assert_eq!(editor.modified_guitar_positions(), [(0, 0), (0, 1)]);

        assert_eq!(editor.pending_changes().len(), 2);
        editor.finish_device_sync(
            Action::WriteSelected,
            Report {
                store_unknown: true,
                error: Some("No verified read-back".into()),
                ..Default::default()
            },
        );
        assert_eq!(editor.pending_changes().len(), 2);

        editor.finish_device_sync(
            Action::WriteSelected,
            Report {
                verified: vec![(0, 0, model)],
                ..Default::default()
            },
        );
        assert_eq!(editor.modified_guitar_positions(), [(0, 1)]);
        assert!(editor.dirty());
        assert_eq!(editor.pending_changes().len(), 1);
        let stored = editor.document.as_ref().unwrap().preset().clone();
        editor.finish_device_sync(
            Action::WriteSelected,
            Report {
                verified: vec![(0, 1, stored)],
                ..Default::default()
            },
        );
        assert!(editor.pending_changes().is_empty());
        assert!(
            editor.dirty(),
            "a verified store leaves the independent file baseline intact"
        );

        editor.finish_device_sync(
            Action::ReadUnmodified,
            Report {
                verified: vec![(0, 1, other)],
                ..Default::default()
            },
        );
        assert!(editor.modified_guitar_positions().is_empty());
        assert!(!editor.dirty());
        editor.undo();
        assert_eq!(editor.modified_guitar_positions(), [(0, 1)]);
    }

    #[test]
    fn write_and_sync_switches_stay_closed_separately() {
        assert!(!Action::WriteSelected.permitted());
        assert!(!Action::Sync.permitted());
        assert!(Action::ReadUnmodified.permitted());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn retained_download_does_not_admit_preset_actions_for_the_historical_library() {
        use crate::editor::registry::DEVICE_PROFILES;

        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        let mut rig = verified_rig();
        let first = verified_tab_for(&mut rig);
        editor.observe_device(Some(&first));
        download(editor, &ctx);
        editor.change(|preset| preset.rename("Keep this edit"));
        let document = editor.document.as_ref().unwrap();
        let position = document.selection().unwrap();
        let before = document.as_bytes().to_vec();
        assert_eq!(editor.modified_guitar_positions(), [position]);

        editor.confirm_position_action(Action::ReadUnmodified, position, diagnostics::begin());
        assert!(editor.device_sync.prompting());
        rig.report_guitar_disconnect(&first.device.key, DEVICE_PROFILES)
            .unwrap();
        assert!(rig.queue_guitar_refresh(&first.device.key.attachment, false));
        let replacement = verified_tab_for(&mut rig);
        assert_eq!(
            first.device.key.attachment,
            replacement.device.key.attachment
        );
        assert_ne!(first.device.key, replacement.device.key);
        editor.observe_device(Some(&replacement));
        assert!(!editor.device_sync.prompting());
        download_and_keep(editor, &ctx);

        assert!(editor.has_historical_guitar_library());
        assert!(editor.modified_guitar_positions().is_empty());
        for action in [Action::ReadUnmodified, Action::WriteSelected, Action::Sync] {
            assert!(!editor.sync_ready(action));
            editor.confirm_position_action(action, position, diagnostics::begin());
            assert!(!editor.device_sync.prompting());
            assert!(
                editor
                    .start_device_sync(action, &[position], diagnostics::begin())
                    .is_err()
            );
        }
        assert!(!editor.device_sync.busy());
        let document = editor.document.as_ref().unwrap();
        assert!(document.as_bytes() == before);
        assert!(document.is_dirty() && document.can_undo());
        assert!(document.slot_is_unsent(position.0, position.1));

        editor.open_download();
        assert!(editor.has_current_guitar_library());
        assert!(editor.sync_ready(Action::ReadUnmodified));
        assert!(!editor.sync_ready(Action::WriteSelected));
        assert!(!editor.sync_ready(Action::Sync));
        assert!(!editor.device_sync.prompting());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn read_confirmation_cancels_on_escape_and_on_follow_disconnect() {
        let (ctx, mut app) = app();
        let editor = app.variax_mut();
        attach(editor);
        download(editor, &ctx);
        editor.change(|preset| preset.rename("Keep this edit"));
        let document = editor.document.as_ref().unwrap();
        let position = document.selection().unwrap();
        let before = document.as_bytes().to_vec();

        editor.confirm_position_action(Action::ReadUnmodified, position, diagnostics::begin());
        assert!(editor.device_sync.prompting());
        let _ = ctx.run(Default::default(), |ctx| editor.sync_dialog(ctx));
        let _ = ctx.run(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| editor.sync_dialog(ctx),
        );
        assert!(!editor.device_sync.prompting());
        assert!(!editor.device_sync.busy());
        assert_eq!(editor.modified_guitar_positions(), [position]);
        assert!(editor.document.as_ref().unwrap().as_bytes() == before);

        editor.confirm_position_action(Action::ReadUnmodified, position, diagnostics::begin());
        assert!(editor.device_sync.prompting());
        editor.follow.queue_disconnect(&ctx);
        FamilyTab::poll(editor, &ctx);
        assert!(!editor.sync_ready(Action::ReadUnmodified));
        assert!(!editor.device_sync.prompting());
        assert!(!editor.blocking_prompt());
        assert!(!editor.device_sync.busy());
        let document = editor.document.as_ref().unwrap();
        assert!(document.as_bytes() == before);
        assert!(document.is_dirty() && document.can_undo());
        assert!(document.slot_is_unsent(position.0, position.1));
    }
}
