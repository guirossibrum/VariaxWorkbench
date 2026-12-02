use super::{
    EditorDefaults, EditorServices, FamilyInfo, FamilyTab, ProductFamily, TabSource, egui,
};
use crate::editor::tabs::CloseResult;
use variax_workbench::{
    HistoryAction,
    session_log::{Endpoint, Operation, WidgetInput},
    ui::{
        chrome,
        interaction::{ValueOutput, button_input},
    },
    workbench_hd_editor::{Action, Drafts, ParameterKey, ParameterValue, PresetSlot},
    workbench_hd_preview::{FILE_BYTES_CEILING, FileKind},
};

mod layout;
#[cfg(test)]
pub(super) mod tests;

pub(super) struct Family;

pub(super) const FAMILY: Family = Family;

impl ProductFamily for Family {
    fn info(&self) -> FamilyInfo {
        FamilyInfo {
            id: "workbench-hd",
            title: "Workbench HD",
            new_label: "Workbench HD",
            ceiling: FILE_BYTES_CEILING,
            extensions: &["whd", "bnk", "bun"],
        }
    }

    fn claims(&self, bytes: &[u8]) -> bool {
        FileKind::identify(bytes).is_some()
    }

    fn open(
        &self,
        _defaults: &EditorDefaults,
        source: TabSource,
    ) -> Result<Box<dyn FamilyTab>, String> {
        let drafts = match source {
            TabSource::New => Drafts::default(),
            TabSource::File(_, bytes) => Drafts::parse(&bytes)?,
        };
        Ok(Box::new(WorkbenchHdTab {
            drafts,
            gesture: None,
            error: None,
            #[cfg(test)]
            volume_rect: None,
        }))
    }
}

struct WorkbenchHdTab {
    // #527's lossless file document reads parameter_edits() and calls
    // mark_saved() only after it publishes and adopts the new file.
    drafts: Drafts,
    gesture: Option<ParameterKey>,
    error: Option<String>,
    #[cfg(test)]
    volume_rect: Option<egui::Rect>,
}

impl WorkbenchHdTab {
    fn finish_gesture(&mut self) {
        if self.gesture.take().is_some()
            && let Some(document) = self.drafts.active_mut()
        {
            document.end_gesture();
        }
    }

    fn select(&mut self, slot: PresetSlot, input: WidgetInput) {
        self.finish_gesture();
        self.error = self
            .drafts
            .select(slot, input, &Operation::begin(Endpoint::WorkbenchHd))
            .err();
    }

    fn apply(&mut self, action: Action, input: WidgetInput, operation: &Operation) {
        if let Some(document) = self.drafts.active_mut() {
            self.error = document.apply(action, input, operation).err();
        }
    }

    fn local_history(&mut self, action: HistoryAction, input: WidgetInput, operation: &Operation) {
        self.finish_gesture();
        self.apply(Action::History(action), input, operation);
    }

    fn control<T>(
        &mut self,
        key: ParameterKey,
        output: ValueOutput<T>,
        value: impl FnOnce(T) -> ParameterValue,
    ) {
        let held = output.response.is_pointer_button_down_on();
        if let Some(change) = output.change {
            if self.gesture != Some(key) {
                self.finish_gesture();
                if held
                    && change.input == WidgetInput::Pointer
                    && let Some(document) = self.drafts.active_mut()
                {
                    document.begin_gesture();
                    self.gesture = Some(key);
                }
            }
            self.apply(
                Action::SetParameter {
                    key,
                    value: value(change.new),
                },
                change.input,
                &Operation::begin(Endpoint::WorkbenchHd),
            );
        }
        if self.gesture == Some(key) && (output.response.drag_stopped() || !held) {
            self.finish_gesture();
        }
    }
}

impl FamilyTab for WorkbenchHdTab {
    fn show(&mut self, ui: &mut egui::Ui, _services: &mut EditorServices<'_>) {
        layout::show(ui, self);
        if self.gesture.is_some()
            && !ui.input(|input| input.focused && input.pointer.primary_down())
        {
            self.finish_gesture();
        }
    }

    fn pending_changes(&self) -> Vec<String> {
        self.drafts.dirty_entries().map(str::to_owned).collect()
    }

    fn close_prompt(&mut self, ui: &mut egui::Ui, services: &mut EditorServices<'_>) {
        let buttons = chrome::close_buttons(
            ui,
            (!self.can_save()).then_some("Workbench HD file saving is unavailable."),
        );
        #[cfg(test)]
        {
            services
                .prompt_buttons
                .insert("cancel", buttons.keep_editing.rect);
            services
                .prompt_buttons
                .insert("discard", buttons.discard.rect);
        }
        if button_input(&buttons.keep_editing).is_some() {
            services.close = CloseResult::Cancelled;
        } else if button_input(&buttons.discard).is_some() {
            // The shell applies this approval only after all quit prompts
            // succeed. This tab is then removed along with its draft.
            services.defer_discard::<Self>(egui::Id::new("workbench-hd-draft"), |_| {});
            services.finish_close_if(true);
        } else if button_input(&buttons.save).is_some() {
            self.save_copy(ui.ctx(), services);
        }
    }

    fn status(&self) -> (&str, Option<&str>) {
        if let Some(error) = self.error.as_deref() {
            return (error, None);
        }
        let status = if self.drafts.active().is_none() {
            "Open a Workbench HD preset, bank, or bundle"
        } else if self.drafts.dirty_entries().next().is_some() {
            "Workbench HD offline draft · Unsaved"
        } else {
            "Workbench HD offline editor"
        };
        (status, None)
    }

    fn can_save(&self) -> bool {
        false
    }

    fn save_copy(&mut self, _ctx: &egui::Context, _services: &mut EditorServices<'_>) {}

    fn history_available(&self, action: HistoryAction) -> bool {
        self.drafts
            .active()
            .is_some_and(|document| document.can_restore(action))
    }

    fn run_history(&mut self, action: HistoryAction, trace: &Operation) {
        self.local_history(
            action,
            WidgetInput::Other,
            &trace.child(Endpoint::WorkbenchHd),
        );
    }
}
