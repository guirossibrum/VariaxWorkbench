//! Observe shell invocations and the shared picker without affecting dispatch.
use super::{FamilyTab, Workbench};
use crate::editor::{FileFilter, PickRequest, PickerAction, workbench_hd_panel::WorkbenchHdTab};
use eframe::egui;
use variax_workbench::session_log::{Control, Endpoint, Operation, SessionLog, UiAction};
pub(super) use variax_workbench::session_log::{Disposition, ShellAction, ShellInput};
use variax_workbench::{HistoryAction, workbench_hd_preview::FileKind};

#[derive(Clone)]
pub(in crate::editor) struct ShellInvocation {
    pub(super) operation: Operation,
    action: UiAction,
}

pub(super) fn endpoint(family: &str) -> Endpoint {
    match family {
        "variax" => Endpoint::Variax,
        "podxt" => Endpoint::Podxt,
        "hd500x" => Endpoint::Hd500x,
        _ => Endpoint::Workbench,
    }
}

impl ShellInvocation {
    pub(super) fn new(
        log: Option<&SessionLog>,
        endpoint: Endpoint,
        id: ShellAction,
        input: ShellInput,
    ) -> Self {
        Self {
            operation: log.map_or_else(
                || Operation::begin(endpoint),
                |log| Operation::with_log(log, endpoint),
            ),
            action: UiAction::ShellCommand { id, input },
        }
    }

    pub(super) fn connection(
        &self,
        route: variax_workbench::session_log::ConnectionRoute,
        stage: variax_workbench::session_log::ConnectionStage,
        outcome: variax_workbench::session_log::ConnectionOutcome,
    ) {
        self.operation.connection(route, stage, outcome);
    }

    pub(in crate::editor) fn record(&self, disposition: Disposition) {
        self.operation
            .ui(Control::ShellCommand, self.action, disposition);
    }

    pub(in crate::editor) fn record_file_result(&self, disposition: Disposition) {
        self.record(disposition);
        if matches!(disposition, Disposition::Applied | Disposition::Failed) {
            self.operation.finished(disposition == Disposition::Applied);
        }
    }
}

impl Workbench {
    pub(super) fn shell_invocation(
        &self,
        id: ShellAction,
        input: ShellInput,
        family: &str,
    ) -> ShellInvocation {
        ShellInvocation::new(self.session_log_panel.log(), endpoint(family), id, input)
    }

    pub(super) fn shell_button(&self, id: ShellAction, family: &str, disposition: Disposition) {
        self.shell_invocation(id, ShellInput::Button, family)
            .record(disposition);
    }

    /// Called only after a command that already checked the slot or used Picker::start.
    pub(super) fn observe_shell_picker(&mut self, invocation: ShellInvocation) {
        if self.picker.is_open() {
            invocation.record(Disposition::Queued);
            self.shell_picker = Some(invocation);
        } else {
            invocation.record(Disposition::Accepted);
        }
    }

    pub(super) fn active_family(&self) -> Option<&'static str> {
        self.tabs
            .active
            .and_then(|id| self.tabs.index(id))
            .map(|index| self.tabs.entries[index].family.info().id)
    }

    pub(super) fn new_offline_command(
        &mut self,
        family: &'static dyn super::ProductFamily,
        action: ShellAction,
    ) {
        self.new_tab(family);
        self.shell_button(
            action,
            family.info().id,
            if self.shell_error.is_none() {
                Disposition::Applied
            } else {
                Disposition::Failed
            },
        );
    }

    pub(super) fn request_editor_open(&mut self, ctx: &egui::Context, input: ShellInput) {
        let family = self.active_family().unwrap_or_default();
        let invocation = self.shell_invocation(ShellAction::OpenInEditor, input, family);
        let operation = self
            .session_log_panel
            .log()
            .is_some()
            .then(|| invocation.operation.clone());
        let mut handled = false;
        let mut admitted = false;
        self.with_active(|entry, services| {
            let enabled = !services.picker.is_open()
                && !entry.editor.busy()
                && !entry.editor.blocking_prompt();
            if !enabled && !services.picker.is_open() && !entry.editor.blocking_prompt() {
                entry.editor.wait_for_live_send();
            }
            let editor = &mut *entry.editor as &mut dyn std::any::Any;
            if enabled {
                services.operation = operation;
            }
            if let Some(editor) = editor.downcast_mut::<super::VariaxEditor>() {
                handled = true;
                if enabled {
                    if let Some(trace) = services.operation.clone() {
                        super::VariaxEditor::with_operation(&trace, || {
                            editor.open_dialog(ctx, services)
                        });
                    } else {
                        editor.open_dialog(ctx, services);
                    }
                    admitted = true;
                }
            } else if let Some(editor) = editor.downcast_mut::<super::podxt_panel::PodxtEditor>() {
                handled = true;
                if enabled {
                    editor.open_dialog(ctx, services);
                    admitted = true;
                }
            }
        });
        if handled {
            if admitted {
                self.observe_shell_picker(invocation);
            } else {
                invocation.record(Disposition::Blocked);
            }
        } else {
            self.open_file_command(ctx, input);
        }
    }

    pub(super) fn request_editor_save(
        &mut self,
        ctx: &egui::Context,
        action: ShellAction,
        input: ShellInput,
        enabled: bool,
    ) {
        let family = self.active_family().unwrap_or_default();
        if family == "workbench-hd" {
            self.request_wb2_save(ctx, action, input, enabled);
            return;
        }
        let invocation = self.shell_invocation(action, input, family);
        let operation = self
            .session_log_panel
            .log()
            .is_some()
            .then(|| invocation.operation.clone());
        let mut admitted = false;
        if enabled {
            self.with_active(|entry, services| {
                if !entry.editor.can_save()
                    || services.picker.is_open()
                    || entry.editor.file_menu_busy()
                    || entry.editor.blocking_prompt()
                {
                    return;
                }
                services.operation = operation.clone();
                if let Some(editor) = (&mut *entry.editor as &mut dyn std::any::Any)
                    .downcast_mut::<super::VariaxEditor>()
                {
                    let mut save = || {
                        if matches!(action, ShellAction::Save) {
                            editor.save_file(ctx, services, false);
                        } else {
                            editor.save_copy(ctx, services);
                        }
                    };
                    if let Some(trace) = operation {
                        super::VariaxEditor::with_operation(&trace, save);
                    } else {
                        save();
                    }
                } else if let Some(editor) = (&mut *entry.editor as &mut dyn std::any::Any)
                    .downcast_mut::<super::podxt_panel::PodxtEditor>()
                {
                    editor.save_stage_command(ctx, services, !matches!(action, ShellAction::Save));
                } else {
                    entry.editor.save_copy(ctx, services);
                }
                admitted = true;
            });
        }
        if admitted {
            self.observe_shell_picker(invocation);
        } else {
            invocation.record(Disposition::Blocked);
        }
    }

    pub(super) fn request_wb2_open(
        &mut self,
        ctx: &egui::Context,
        kind: FileKind,
        input: ShellInput,
    ) {
        let invocation = self.shell_invocation(kind.open_action(), input, "workbench-hd");
        let extensions = match kind {
            FileKind::Preset => &["whd"],
            FileKind::Bank => &["bnk"],
            FileKind::Bundle => &["bun"],
        };
        let request = PickRequest::OpenEditorFile(vec![FileFilter {
            name: kind.label(),
            extensions,
        }]);
        if self.request_picker(ctx, request, PickerAction::OpenWorkbenchHd(kind)) {
            self.observe_shell_picker(invocation);
        } else {
            invocation.record(Disposition::Blocked);
        }
    }

    fn request_wb2_save(
        &mut self,
        ctx: &egui::Context,
        action: ShellAction,
        input: ShellInput,
        enabled: bool,
    ) {
        let log = self.session_log_panel.log().cloned();
        self.with_active(|entry, services| {
            let editor = (entry.editor.as_mut() as &mut dyn std::any::Any)
                .downcast_mut::<WorkbenchHdTab>()
                .expect("Workbench HD owns its offline tab");
            let id = editor.file_kind().map_or(action, FileKind::save_action);
            let invocation = ShellInvocation::new(log.as_ref(), Endpoint::Workbench, id, input);
            if enabled
                && !services.picker.is_open()
                && editor.can_save()
                && !editor.menu_busy()
                && !editor.blocking_prompt()
            {
                editor.request_save_as(ctx, services, Some(invocation));
            } else {
                invocation.record(Disposition::Blocked);
            }
        });
    }

    pub(super) fn open_file_command(&mut self, ctx: &egui::Context, input: ShellInput) {
        let invocation = self.shell_invocation(ShellAction::OpenFile, input, "");
        if self.request_open_file(ctx) {
            self.observe_shell_picker(invocation);
        } else {
            invocation.record(Disposition::Blocked);
        }
    }

    pub(super) fn shell_shortcuts(&mut self, ctx: &egui::Context) {
        let wants_keyboard_input = ctx.wants_keyboard_input();
        let (open, save, save_as, undo, redo, help) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::O) && i.modifiers.command,
                i.key_pressed(egui::Key::S) && i.modifiers.command,
                i.modifiers.shift,
                i.key_pressed(egui::Key::Z) && i.modifiers.command && !i.modifiers.shift,
                i.key_pressed(egui::Key::Z) && i.modifiers.command && i.modifiers.shift,
                i.key_pressed(egui::Key::F1)
                    || (i.key_pressed(egui::Key::Questionmark) && !wants_keyboard_input),
            )
        });
        let editor_allowed = !self.close_blocks_active_editor() && !self.has_other_prompt();
        if open {
            if editor_allowed {
                self.request_editor_open(ctx, ShellInput::Shortcut);
            } else {
                let (action, family) = match self.active_family() {
                    Some(family @ ("variax" | "podxt")) => (ShellAction::OpenInEditor, family),
                    _ => (ShellAction::OpenFile, ""),
                };
                self.shell_invocation(action, ShellInput::Shortcut, family)
                    .record(Disposition::Blocked);
            }
        }
        if save {
            let action = if save_as {
                ShellAction::SaveAs
            } else {
                ShellAction::Save
            };
            self.request_editor_save(ctx, action, ShellInput::Shortcut, editor_allowed);
        }
        if undo || redo {
            let action = if undo {
                HistoryAction::Undo
            } else {
                HistoryAction::Redo
            };
            // The focused text edit owns its keyboard history.
            let text_focused = ctx
                .memory(|memory| memory.focused())
                .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
            self.request_editor_history(
                action,
                ShellInput::Shortcut,
                editor_allowed && !text_focused,
            );
        }
        if help {
            self.open_editor_help();
            self.shell_invocation(ShellAction::Help, ShellInput::Shortcut, "")
                .record(Disposition::Applied);
        }
        self.shell_quit_input(ctx);
    }

    pub(super) fn editor_history_available(&self, action: HistoryAction) -> bool {
        !self.picker.is_open()
            && self
                .tabs
                .active
                .and_then(|id| self.tabs.index(id))
                .is_some_and(|index| {
                    let editor = &self.tabs.entries[index].editor;
                    (!editor.busy() || editor.history_while_busy(action))
                        && !editor.blocking_prompt()
                        && editor.history_available(action)
                })
    }

    pub(super) fn request_editor_history(
        &mut self,
        action: HistoryAction,
        input: ShellInput,
        editor_allowed: bool,
    ) {
        let invocation = self.shell_invocation(
            action.into(),
            input,
            self.active_family().unwrap_or_default(),
        );
        if editor_allowed && self.editor_history_available(action) {
            invocation.record(Disposition::Accepted);
            self.with_active(|entry, _| entry.editor.run_history(action, &invocation.operation));
        } else {
            invocation.record(Disposition::Blocked);
        }
    }

    pub(super) fn shell_quit_input(&mut self, ctx: &egui::Context) {
        let input = ctx.input(|i| {
            if i.key_pressed(egui::Key::Q) && i.modifiers.matches_exact(egui::Modifiers::CTRL) {
                Some(ShellInput::Shortcut)
            } else if i.viewport().close_requested() {
                Some(ShellInput::Window)
            } else {
                None
            }
        });
        if let Some(input) = input {
            let invocation = self.shell_invocation(ShellAction::Quit, input, "");
            self.request_close_with(ctx, invocation);
        }
    }
}
