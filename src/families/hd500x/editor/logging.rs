use super::*;
use variax_workbench::ui::interaction::ValueChange;

pub(super) fn record_hd(
    operation: &Operation,
    input: WidgetInput,
    intent: Hd500xIntent,
    disposition: Disposition,
) {
    operation.ui(
        Control::Hd500xEditor,
        UiAction::Hd500xEditor { input, intent },
        disposition,
    );
}

pub(super) fn record_hd_file(
    operation: &Operation,
    input: WidgetInput,
    command: Hd500xFileCommand,
    phase: Hd500xFilePhase,
    disposition: Disposition,
) {
    record_hd(
        operation,
        input,
        Hd500xIntent::File { command, phase },
        disposition,
    );
}

pub(super) fn hd_edit(
    edit: Hd500xEdit,
    field: Hd500xField,
    old: Option<Hd500xValue>,
    new: Option<Hd500xValue>,
) -> Hd500xIntent {
    Hd500xIntent::Edit {
        edit,
        surface: Hd500xSurface::Editor,
        field,
        old,
        new,
    }
}

pub(super) fn hd_catalog_index<T: PartialEq>(catalog: &[T], value: T) -> u16 {
    let index = catalog
        .iter()
        .position(|entry| *entry == value)
        .expect("HD editor selections come from the admitted catalog");
    u16::try_from(index).expect("HD editor catalogs have at most 364 controls")
}

pub(super) fn hd_library_index(index: usize) -> Option<Hd500xValue> {
    u32::try_from(index).ok().map(Hd500xValue::Index)
}

pub(super) fn hd_option<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    selected: &mut T,
    value: T,
    label: impl Into<egui::WidgetText>,
) -> ValueOutput<T> {
    let old = *selected;
    let response = ui.selectable_value(selected, value, label);
    let change = interaction::button_input(&response).map(|input| ValueChange {
        old,
        new: *selected,
        input,
    });
    ValueOutput { response, change }
}

pub(super) fn close_key(choice: PendingChoice) -> egui::Id {
    let (kind, slot, control) = match choice {
        PendingChoice::Type8(p) => (8, p.slot, ""),
        PendingChoice::Type9(p) => (9, p.slot, ""),
        PendingChoice::Type10(p) => (10, p.slot, ""),
        PendingChoice::Type11(p) => (11, p.slot, p.control.label()),
        PendingChoice::Type12(p) => (12, p.slot, p.control.label()),
        PendingChoice::Type13(p) => (13, p.slot, p.control.label()),
        PendingChoice::Type19(p) => (19, p.slot, p.control.label()),
    };
    egui::Id::new((
        "hd-staged",
        kind,
        choice.file_index(),
        slot.index(),
        control,
    ))
}

impl HdEditor {
    pub(super) fn record_hd(
        &self,
        input: WidgetInput,
        intent: Hd500xIntent,
        disposition: Disposition,
    ) {
        record_hd(&self.log_operation(), input, intent, disposition);
    }

    pub(super) fn resolve_hd_choice(
        &mut self,
        input: WidgetInput,
        pending: PendingChoice,
        decision: ChoiceDecision,
        surface: Hd500xSurface,
    ) {
        let (intent, disposition) = self.document.resolve_hd_choice(pending, decision, surface);
        if let Some(intent) = intent {
            self.record_hd(input, intent, disposition);
        }
    }

    pub(super) fn record_hd_mutation(
        &self,
        input: WidgetInput,
        intent: Hd500xIntent,
        index: usize,
        before: &HdEditFile,
        applied: bool,
    ) {
        let disposition = if !applied {
            Disposition::Failed
        } else if self.hd_library.file(index) == Some(before) {
            Disposition::NoOp
        } else {
            Disposition::Applied
        };
        self.record_hd(input, intent, disposition);
    }

    pub(super) fn record_hd_model_replacement(
        &self,
        input: WidgetInput,
        group: Hd500xDefaultGroup,
        target: u32,
        disposition: Disposition,
    ) {
        let octave_fuzz =
            pod_preset::HdType1Control::OctaveFuzz(pod_preset::OctaveFuzzControl::Drive);
        self.record_hd(
            input,
            hd_edit(
                Hd500xEdit::Apply,
                Hd500xField::DefaultModel {
                    group,
                    slot: self.hd_effect_slot as u8,
                },
                Some(Hd500xValue::Model(octave_fuzz.model_id())),
                Some(Hd500xValue::Model(target)),
            ),
            disposition,
        );
    }

    pub(super) fn record_hd_option<T>(
        &self,
        output: &ValueOutput<T>,
        edit: Hd500xEdit,
        field: Hd500xField,
        encode: impl Fn(T) -> Option<Hd500xValue>,
    ) where
        T: Copy + PartialEq,
    {
        if let Some(change) = output.change {
            self.record_hd(
                change.input,
                hd_edit(edit, field, encode(change.old), encode(change.new)),
                if change.old == change.new {
                    Disposition::NoOp
                } else if matches!(edit, Hd500xEdit::Stage) {
                    Disposition::Accepted
                } else {
                    Disposition::Applied
                },
            );
        }
    }

    pub(super) fn record_hd_menu(&self, response: &egui::Response, field: Hd500xField, open: bool) {
        if let Some(input) = interaction::button_input(response) {
            self.record_hd(
                input,
                hd_edit(
                    Hd500xEdit::ToggleMenu,
                    field,
                    Some(Hd500xValue::Toggle(!open)),
                    Some(Hd500xValue::Toggle(open)),
                ),
                Disposition::Applied,
            );
        }
    }

    pub(super) fn record_hd_slider<T: Copy>(
        &mut self,
        output: &ValueOutput<T>,
        field: Hd500xField,
        encode: impl Fn(T) -> Hd500xValue,
    ) {
        let dragged = output.response.dragged();
        let same_drag = self
            .hd_slider_drag
            .as_ref()
            .filter(|(id, _)| *id == output.response.id);
        let operation = same_drag.map(|(_, operation)| operation.clone());
        if !dragged && same_drag.is_some() {
            self.hd_slider_drag = None;
        }
        if let Some(change) = output.change {
            let operation = operation.unwrap_or_else(|| self.log_operation());
            record_hd(
                &operation,
                change.input,
                hd_edit(
                    Hd500xEdit::Adjust,
                    field,
                    Some(encode(change.old)),
                    Some(encode(change.new)),
                ),
                Disposition::Applied,
            );
            if dragged {
                self.hd_slider_drag = Some((output.response.id, operation));
            }
        }
    }
}
