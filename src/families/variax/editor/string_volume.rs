use super::diagnostics::{
    self, Command as UiCommand, Decision, Dialog, Disposition, EditorAction, Operation, WidgetInput,
};
use super::{FamilyTab, VariaxEditor, egui, live_attachment::Attachment};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use variax_workbench::string_volume::{
    EDIT_UNAVAILABLE, STORE_UNAVAILABLE, editing_approved, store_approved,
};
use variax_workbench::ui::interaction::button_input;

enum Command {
    Preview([f32; 6], Operation),
    Finish(Exit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exit {
    Cancel,
    Store,
}

struct WorkerIo {
    commands: Receiver<Command>,
    ready: Sender<[f32; 6]>,
    stop: Arc<AtomicBool>,
}

impl WorkerIo {
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

type Preview<'a> = dyn FnMut([f32; 6]) -> Result<(), String> + 'a;

fn run_dialog(
    io: &WorkerIo,
    values: [f32; 6],
    preview: &mut Preview<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Exit, String> {
    let _ = io.ready.send(values);
    while !io.cancelled() && !cancelled() {
        let command = match io.commands.recv_timeout(Duration::from_millis(20)) {
            Ok(command) => command,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if io.cancelled() || cancelled() {
            break;
        }
        match command {
            Command::Preview(values, trace) => {
                trace.variax_editor(EditorAction::StringPreview, Disposition::Accepted);
                let result = trace.observe_device(|| preview(values));
                trace.variax_editor(
                    EditorAction::StringPreview,
                    if result.is_ok() {
                        Disposition::Applied
                    } else {
                        Disposition::Failed
                    },
                );
                result?;
            }
            Command::Finish(exit) => return Ok(exit),
        }
    }
    Ok(Exit::Cancel)
}

struct Worker {
    commands: Option<Sender<Command>>,
    ready: Receiver<[f32; 6]>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<Exit, String>>>,
    values: Option<[f32; 6]>,
    can_store: bool,
}

impl Worker {
    fn spawn(
        can_store: bool,
        run: impl FnOnce(WorkerIo) -> Result<Exit, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (commands, receive) = mpsc::channel();
        let (ready, updates) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let io = WorkerIo {
            commands: receive,
            ready,
            stop: stop.clone(),
        };
        let thread = thread::Builder::new()
            .name("variax-string-volume".into())
            .spawn(move || run(io))
            .map_err(|error| format!("Could not start String Volume Setup: {error}"))?;
        Ok(Self {
            commands: Some(commands),
            ready: updates,
            stop,
            thread: Some(thread),
            values: None,
            can_store,
        })
    }

    fn disconnect(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.commands = None;
    }

    fn finish(&mut self, exit: Exit) {
        if (exit == Exit::Cancel || self.can_store)
            && let Some(commands) = self.commands.take()
        {
            let _ = commands.send(Command::Finish(exit));
        }
    }

    fn poll(&mut self) -> Option<Result<Exit, String>> {
        if let Ok(values) = self.ready.try_recv() {
            self.values = Some(values);
        }
        if self
            .thread
            .as_ref()
            .is_some_and(|thread| thread.is_finished())
        {
            return self.thread.take().map(|thread| {
                thread.join().unwrap_or_else(|_| {
                    Err("String Volume Setup worker stopped unexpectedly.".into())
                })
            });
        }
        None
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.disconnect();
        if let Some(thread) = self.thread.take() {
            crate::editor::worker_release::defer(thread);
        }
    }
}

#[derive(Default)]
pub(super) struct Setup {
    #[cfg(test)]
    pub(super) string_level_slider: Option<egui::Rect>,
    attachment: Option<Attachment>,
    waiting_for_follow: bool,
    trace: Option<Operation>,
    worker: Option<Worker>,
}

impl Setup {
    pub(super) fn active(&self) -> bool {
        self.waiting_for_follow || self.worker.is_some()
    }

    pub(super) fn observe(&mut self, attachment: Option<Attachment>) {
        if self.attachment != attachment {
            self.cancel();
            self.attachment = attachment;
        }
    }

    fn complete(&mut self, outcome: Disposition) {
        if let Some(trace) = self.trace.take() {
            trace.variax_editor(
                EditorAction::Command {
                    command: UiCommand::StringVolume,
                    input: WidgetInput::Other,
                },
                outcome,
            );
        }
    }

    pub(super) fn cancel(&mut self) {
        if std::mem::take(&mut self.waiting_for_follow) {
            self.complete(Disposition::Cancelled);
        }
        if let Some(worker) = &mut self.worker {
            worker.disconnect();
        }
    }

    fn cancel_dialog(&mut self) {
        if let Some(worker) = &mut self.worker {
            worker.finish(Exit::Cancel);
        } else {
            self.cancel();
        }
    }
}

impl VariaxEditor {
    pub(super) fn string_volume_button(&mut self, ui: &mut egui::Ui) {
        if self.connection_status.is_none() {
            return;
        }
        let ready = cfg!(all(
            feature = "usb",
            any(
                target_os = "linux",
                target_os = "macos",
                target_os = "windows"
            )
        )) && editing_approved()
            && self
                .string_volume
                .attachment
                .as_ref()
                .is_some_and(|attachment| {
                    variax_workbench::string_volume::route_supported(attachment.route_class())
                })
            && !self.follow.disconnected()
            && !self.device_sync.stopped_after_store()
            && !self.is_reading()
            && !self.live_edit.shows_operation_progress()
            && !self.blocking_prompt();
        let setup = ui
            .add_enabled(ready, egui::Button::new("String Volume Setup…"))
            .on_disabled_hover_text(EDIT_UNAVAILABLE);
        if let Some(input) = button_input(&setup) {
            if self.wait_for_live_send() {
                diagnostics::action(
                    EditorAction::Command {
                        command: UiCommand::StringVolume,
                        input,
                    },
                    Disposition::Blocked,
                );
                ui.close();
                return;
            }
            self.string_volume.trace = Some(diagnostics::action(
                EditorAction::Command {
                    command: UiCommand::StringVolume,
                    input,
                },
                Disposition::Accepted,
            ));
            self.error = None;
            self.follow.stop();
            self.string_volume.waiting_for_follow = true;
            ui.close();
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn poll_string_volume(&mut self, ctx: &egui::Context) {
        if self.string_volume.waiting_for_follow && !self.follow.busy() {
            self.string_volume.waiting_for_follow = false;
            if let Some(attachment) = self.string_volume.attachment.clone()
                && !self.follow.disconnected()
            {
                let trace = self
                    .string_volume
                    .trace
                    .clone()
                    .unwrap_or_else(diagnostics::begin);
                match Worker::spawn(store_approved(), move |io| {
                    trace.observe_device(|| edit_attached(attachment, io))
                }) {
                    Ok(worker) => self.string_volume.worker = Some(worker),
                    Err(error) => {
                        self.string_volume.complete(Disposition::Failed);
                        self.error = Some(error);
                    }
                }
            } else {
                self.string_volume.complete(Disposition::Blocked);
            }
        }
        if let Some(worker) = &mut self.string_volume.worker
            && let Some(result) = worker.poll()
        {
            let outcome = match result {
                Ok(Exit::Store) => {
                    self.status =
                        "String-level store request sent. Flash persistence is unverified.".into();
                    Disposition::Applied
                }
                Ok(Exit::Cancel) => {
                    self.status = "String Volume Setup cancelled.".into();
                    Disposition::Cancelled
                }
                Err(_) => Disposition::Failed,
            };
            self.error = result.err();
            self.string_volume.worker = None;
            self.string_volume.complete(outcome);
        }
        if self.string_volume.active() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(super) fn string_volume_dialog(&mut self, ctx: &egui::Context) {
        if !self.string_volume.active() {
            return;
        }
        let trace = self
            .string_volume
            .trace
            .clone()
            .unwrap_or_else(diagnostics::begin);
        let record = |decision, input, disposition| {
            trace.variax_editor(
                EditorAction::Decision {
                    dialog: Dialog::StringVolume,
                    decision,
                    input,
                },
                disposition,
            )
        };
        let modal = egui::Modal::new(egui::Id::new("variax-string-volume")).show(ctx, |ui| {
            ui.heading("String Volume");
            let Some(worker) = &mut self.string_volume.worker else {
                ui.label("Waiting for Guitar Follow to release the connection…");
                return button_input(&ui.button("Cancel"));
            };
            let Some(commands) = &worker.commands else {
                ui.spinner();
                ui.label("Finishing String Volume Setup…");
                return None;
            };
            let Some(values) = &mut worker.values else {
                ui.spinner();
                ui.label("Reading the six string levels…");
                return button_input(&ui.button("Cancel"));
            };
            ui.label("These levels affect every model. OK saves them to flash. Cancel restores the starting levels.");
            ui.horizontal(|ui| {
                for (index, label) in ["E", "A", "D", "G", "B", "E"].into_iter().enumerate() {
                    ui.vertical_centered(|ui| {
                        ui.set_width(52.0);
                        ui.label(format!("{:.2}", values[index]));
                        let old = values[index];
                        let response = variax_workbench::ui::global_string_levels::slider(
                            ui, &mut values[index], 0.0..=1.0, 0.001,
                        );
                        if old != values[index] {
                            let preview = trace.child(diagnostics::Endpoint::Variax);
                            preview.variax_editor(EditorAction::StringLevel {
                                string: index as u8,
                                old: f64::from(old),
                                new: f64::from(values[index]),
                                input: diagnostics::input(&response),
                            }, Disposition::Queued);
                            if commands.send(Command::Preview(*values, preview.clone())).is_err() {
                                preview.variax_editor(EditorAction::StringPreview, Disposition::Failed);
                            }
                        }
                        #[cfg(test)]
                        if index == 0 {
                            self.string_volume.string_level_slider = Some(response.rect);
                        }
                        ui.label(label);
                    });
                }
            });
            ui.horizontal(|ui| {
                let cancel = button_input(&ui.button("Cancel"));
                let ok = ui
                    .add_enabled(worker.can_store, egui::Button::new("OK"))
                    .on_disabled_hover_text(STORE_UNAVAILABLE);
                if let Some(input) = button_input(&ok) {
                    record(Decision::Confirm, input, Disposition::Accepted);
                    worker.finish(Exit::Store);
                }
                cancel
            }).inner
        });
        if let Some(input) = modal.inner {
            record(Decision::Cancel, input, Disposition::Cancelled);
            self.string_volume.cancel_dialog();
        }
    }
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", target_os = "windows"),
    not(test)
))]
fn edit_attached(attachment: Attachment, io: WorkerIo) -> Result<Exit, String> {
    use crate::editor::detection::variax_companion::{Completed, Operation as CompanionOperation};
    use line6_devices::device_lock::DeviceLock;
    use variax_workbench::string_volume::check_edit_approval;

    check_edit_approval()?;
    if !variax_workbench::string_volume::route_supported(attachment.route_class()) {
        return Err("String Volume Setup is unavailable on this connection.".into());
    }
    if io.cancelled() {
        return Ok(Exit::Cancel);
    }
    if let Some(companion) = attachment.companion.clone() {
        let stop = Arc::clone(&io.stop);
        let request = attachment.clone();
        let received = companion.submit(
            &attachment.key.attachment,
            Some(&attachment.key),
            CompanionOperation::Foreground,
            stop,
            attachment.command_trace.clone(),
            move |rig, _, cancelled| edit_on_rig(rig, &request, &io, cancelled, false),
        )?;
        return received
            .ok_or_else(|| "The paired Variax companion is not available.".to_owned())?
            .recv()
            .map_err(|_| "The paired Variax operation was cancelled.".to_owned())?;
    }
    let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
    let Completed { result, .. } = edit_on_rig(&rig, &attachment, &io, &|| io.cancelled(), true);
    result
}

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", target_os = "windows"),
    not(test)
))]
fn edit_on_rig(
    rig: &line6_devices::device_lock::DeviceLock,
    attachment: &Attachment,
    io: &WorkerIo,
    cancelled: &dyn Fn() -> bool,
    direct: bool,
) -> crate::editor::detection::variax_companion::Completed<Result<Exit, String>> {
    use crate::editor::detection::variax_companion::Completed;
    use line6_devices::{
        family::variax::string_levels::with_editor_dialog_checked,
        session::{Quiet, Session},
    };
    use variax_workbench::{
        hardware_gates::{Gate, run_if_unlocked},
        string_volume::{StringVolumePolicy, check_editor_identity},
    };
    if cancelled() {
        return Completed {
            result: Ok(Exit::Cancel),
            cleanup_failed: false,
            retired_diagnostic: false,
        };
    }
    let link = if direct {
        attachment.open_direct_checked(rig, cancelled)
    } else {
        attachment.open_checked(rig, cancelled)
    };
    let link = match link {
        Ok(link) => link,
        Err(error) => {
            return Completed {
                result: Err(error.message),
                cleanup_failed: error.cleanup_uncertain,
                retired_diagnostic: false,
            };
        }
    };
    let mut log = Quiet;
    let mut session = Session::new(link, &StringVolumePolicy, &mut log);
    session.log_packets = false;
    let result = with_editor_dialog_checked(
        &mut session,
        |identity| check_editor_identity(identity, Some(attachment.variax_500)),
        |dialog, values| {
            let exit = run_dialog(io, values, &mut |values| dialog.preview(values), cancelled)?;
            match exit {
                Exit::Cancel => dialog.cancel()?,
                Exit::Store => run_if_unlocked(Gate::StoreRestore, || dialog.request_store())?,
            }
            Ok(exit)
        },
    );
    let release = session.link.finish();
    let cleanup_failed = release.is_err();
    let result = match (result, release) {
        (Ok(exit), Ok(())) => Ok(exit),
        (Ok(_), Err(error)) | (Err(error), Ok(())) => Err(error),
        (Err(error), Err(cleanup)) => Err(format!("{error} {cleanup}")),
    };
    Completed {
        result,
        cleanup_failed,
        retired_diagnostic: false,
    }
}

#[cfg(not(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", target_os = "windows"),
    not(test)
)))]
fn edit_attached(_: Attachment, _: WorkerIo) -> Result<Exit, String> {
    Err("This build cannot open a USB link for String Volume Setup.".into())
}

#[cfg(test)]
mod tests;
