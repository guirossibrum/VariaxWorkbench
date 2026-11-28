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

#[derive(Clone, Copy)]
pub(super) enum PendingChoice {
    Type8(PendingHdType8Choice),
    Type9(PendingHdType9Choice),
    Type10(PendingHdType10Choice),
    Type11(PendingHdType11Choice),
    Type12(PendingHdType12Choice),
    Type13(PendingHdType13Choice),
    Type19(PendingHdType19Choice),
}

impl PendingChoice {
    pub(super) fn close_key(self) -> egui::Id {
        let (kind, slot, control) = match self {
            Self::Type8(p) => (8, p.slot, ""),
            Self::Type9(p) => (9, p.slot, ""),
            Self::Type10(p) => (10, p.slot, ""),
            Self::Type11(p) => (11, p.slot, p.control.label()),
            Self::Type12(p) => (12, p.slot, p.control.label()),
            Self::Type13(p) => (13, p.slot, p.control.label()),
            Self::Type19(p) => (19, p.slot, p.control.label()),
        };
        egui::Id::new(("hd-staged", kind, self.file_index(), slot.index(), control))
    }

    fn file_index(self) -> usize {
        match self {
            Self::Type8(pending) => pending.file_index,
            Self::Type9(pending) => pending.file_index,
            Self::Type10(pending) => pending.file_index,
            Self::Type11(pending) => pending.file_index,
            Self::Type12(pending) => pending.file_index,
            Self::Type13(pending) => pending.file_index,
            Self::Type19(pending) => pending.file_index,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ChoiceDecision {
    Apply,
    Discard,
    KeepEditing,
}

impl ChoiceDecision {
    fn edit(self) -> Hd500xEdit {
        match self {
            Self::Apply => Hd500xEdit::Apply,
            Self::Discard => Hd500xEdit::Discard,
            Self::KeepEditing => Hd500xEdit::KeepEditing,
        }
    }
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

    fn hd_choice_intent(
        &self,
        pending: PendingChoice,
        decision: ChoiceDecision,
        surface: Hd500xSurface,
    ) -> Option<Hd500xIntent> {
        let HdEditFile::H5ep(preset) = self.hd_library.file(pending.file_index())? else {
            return None;
        };
        let (slot, model, key, choices, staged, stored) = match pending {
            PendingChoice::Type8(p) => (
                p.slot,
                p.model_id,
                pod_preset::hd_type8_choice_key(p.model_id)?,
                Hd500xChoices::Type8,
                p.choice.index(),
                match preset.hd_type8_choice_value(p.slot) {
                    pod_preset::HdType8ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
            PendingChoice::Type9(p) => (
                p.slot,
                p.model_id,
                pod_preset::hd_type9_choice_key(p.model_id)?,
                Hd500xChoices::Type9,
                p.choice.index(),
                match preset.hd_type9_choice_value(p.slot) {
                    pod_preset::HdType9ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
            PendingChoice::Type10(p) => (
                p.slot,
                p.model_id,
                pod_preset::hd_type10_choice_key(p.model_id)?,
                Hd500xChoices::Type10,
                p.choice.index(),
                match preset.hd_type10_choice_value(p.slot) {
                    pod_preset::HdType10ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
            PendingChoice::Type11(p) => (
                p.slot,
                p.model_id,
                p.control.key(),
                Hd500xChoices::Type11,
                p.choice.index(),
                match preset.hd_type11_choice_value(p.slot, p.control) {
                    pod_preset::HdType11ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
            PendingChoice::Type12(p) => (
                p.slot,
                p.model_id,
                p.control.key(),
                Hd500xChoices::Type12,
                p.choice.index(),
                match preset.hd_type12_choice_value(p.slot, p.control) {
                    pod_preset::HdType12ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
            PendingChoice::Type13(p) => (
                p.slot,
                p.model_id,
                p.control.key(),
                Hd500xChoices::Type13,
                p.choice.index(),
                match preset.hd_type13_choice_value(p.slot, p.control) {
                    pod_preset::HdType13ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
            PendingChoice::Type19(p) => (
                p.slot,
                p.model_id,
                p.control.key(),
                Hd500xChoices::Type19,
                p.choice.index(),
                match preset.hd_type19_choice_value(p.slot, p.control) {
                    pod_preset::HdType19ChoiceValue::Choice(choice) => Some(choice.index()),
                    _ => None,
                },
            ),
        };
        let staged = Some(Hd500xValue::Choice(staged));
        let stored = stored.map(Hd500xValue::Choice);
        let (old, new) = match decision {
            ChoiceDecision::Apply => (stored, staged),
            ChoiceDecision::Discard => (staged, stored),
            ChoiceDecision::KeepEditing => (staged, staged),
        };
        Some(Hd500xIntent::Edit {
            edit: decision.edit(),
            surface,
            field: Hd500xField::Choice {
                slot: slot.index() as u8,
                model,
                key,
                choices,
            },
            old,
            new,
        })
    }

    pub(super) fn resolve_hd_choice(
        &mut self,
        input: WidgetInput,
        pending: PendingChoice,
        decision: ChoiceDecision,
        surface: Hd500xSurface,
    ) {
        let intent = self.hd_choice_intent(pending, decision, surface);
        let disposition = match decision {
            ChoiceDecision::Apply => match pending {
                PendingChoice::Type8(p) => {
                    self.apply_hd_type8_choice(p.file_index, p.slot, p.model_id, p.choice)
                }
                PendingChoice::Type9(p) => {
                    self.apply_hd_type9_choice(p.file_index, p.slot, p.model_id, p.choice)
                }
                PendingChoice::Type10(p) => {
                    self.apply_hd_type10_choice(p.file_index, p.slot, p.model_id, p.choice)
                }
                PendingChoice::Type11(p) => self.apply_hd_type11_choice(p),
                PendingChoice::Type12(p) => self.apply_hd_type12_choice(p),
                PendingChoice::Type13(p) => self.apply_hd_type13_choice(p),
                PendingChoice::Type19(p) => self.apply_hd_type19_choice(p),
            },
            ChoiceDecision::Discard => {
                self.discard_hd_choice(pending);
                Disposition::Applied
            }
            ChoiceDecision::KeepEditing => Disposition::Cancelled,
        };
        if let Some(intent) = intent {
            let disposition = match (intent, disposition) {
                (
                    Hd500xIntent::Edit {
                        edit: Hd500xEdit::Apply,
                        old,
                        new,
                        ..
                    },
                    Disposition::Applied,
                ) if old == new => Disposition::NoOp,
                _ => disposition,
            };
            self.record_hd(input, intent, disposition);
        }
    }

    fn discard_hd_choice(&mut self, pending: PendingChoice) {
        self.hd_message = match pending {
            PendingChoice::Type8(_) => {
                self.hd_type8_pending = None;
                "Discarded the staged HD type-8 choice.".into()
            }
            PendingChoice::Type9(_) => {
                self.hd_type9_pending = None;
                "Discarded the staged HD type-9 choice.".into()
            }
            PendingChoice::Type10(_) => {
                self.hd_type10_pending = None;
                "Discarded the staged type-10 choice.".into()
            }
            PendingChoice::Type11(p) => {
                self.hd_type11_pending
                    .remove(&(p.file_index, p.slot, p.control));
                format!("Discarded the staged {} choice.", p.control.label())
            }
            PendingChoice::Type12(p) => {
                self.hd_type12_pending
                    .remove(&(p.file_index, p.slot, p.control));
                "Discarded the staged type-12 choice.".into()
            }
            PendingChoice::Type13(p) => {
                self.hd_type13_pending
                    .remove(&(p.file_index, p.slot, p.control));
                "Discarded the staged type-0x0D choice.".into()
            }
            PendingChoice::Type19(p) => {
                self.hd_type19_pending
                    .remove(&(p.file_index, p.slot, p.control));
                "Discarded the staged type-0x13 choice.".into()
            }
        };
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
