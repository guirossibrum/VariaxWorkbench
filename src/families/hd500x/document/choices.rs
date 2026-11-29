use super::*;
use crate::{
    pod_preset::HdFxSlot,
    session_log::{Hd500xChoices, Hd500xField},
};

impl PendingChoice {
    /// Resolve a CLI selector through the same typed choice catalogs used by the editor.
    pub fn parse(
        library: &HdEditorLibrary,
        file_index: usize,
        slot: HdFxSlot,
        model_id: u32,
        key: u32,
        kind: u8,
        index: u8,
    ) -> Result<Self, String> {
        let Some(HdEditFile::H5ep(preset)) = library.file(file_index) else {
            return Err("This action requires a standalone H5EP preset. Extract a child from a setlist or bundle first.".into());
        };
        if preset.effect_model_id(slot.index()) != Some(model_id) {
            return Err("Choice model does not match the selected FX slot.".into());
        }
        let wrong_key =
            || "Choice type and key do not match an admitted control for this model.".to_owned();
        match kind {
            8 if pod_preset::hd_type8_choice_key(model_id) == Some(key) => {
                Ok(Self::Type8(PendingHdType8Choice {
                    file_index,
                    slot,
                    model_id,
                    choice: pod_preset::HdType8Choice::from_index(index)
                        .map_err(|error| error.detail())?,
                }))
            }
            9 if pod_preset::hd_type9_choice_key(model_id) == Some(key) => {
                Ok(Self::Type9(PendingHdType9Choice {
                    file_index,
                    slot,
                    model_id,
                    choice: pod_preset::HdType9Choice::from_index(index)
                        .map_err(|error| error.detail())?,
                }))
            }
            10 if pod_preset::hd_type10_choice_key(model_id) == Some(key) => {
                Ok(Self::Type10(PendingHdType10Choice {
                    file_index,
                    slot,
                    model_id,
                    choice: pod_preset::HdType10Choice::from_index(index)
                        .map_err(|error| error.detail())?,
                }))
            }
            11 => Ok(Self::Type11(PendingHdType11Choice {
                file_index,
                slot,
                model_id,
                control: pod_preset::HdType11Control::for_model(model_id)
                    .iter()
                    .copied()
                    .find(|control| control.key() == key)
                    .ok_or_else(wrong_key)?,
                choice: pod_preset::HdType11Choice::from_index(index)
                    .map_err(|error| error.detail())?,
            })),
            12 => Ok(Self::Type12(PendingHdType12Choice {
                file_index,
                slot,
                model_id,
                control: pod_preset::HdType12Control::for_model(model_id)
                    .iter()
                    .copied()
                    .find(|control| control.key() == key)
                    .ok_or_else(wrong_key)?,
                choice: pod_preset::HdType12Choice::from_index(index)
                    .map_err(|error| error.detail())?,
            })),
            13 => Ok(Self::Type13(PendingHdType13Choice {
                file_index,
                slot,
                model_id,
                control: pod_preset::HdType13Control::for_model(model_id)
                    .iter()
                    .copied()
                    .find(|control| control.key() == key)
                    .ok_or_else(wrong_key)?,
                choice: pod_preset::HdType13Choice::from_index(index)
                    .map_err(|error| error.detail())?,
            })),
            19 => Ok(Self::Type19(PendingHdType19Choice {
                file_index,
                slot,
                model_id,
                control: pod_preset::HdType19Control::for_model(model_id)
                    .iter()
                    .copied()
                    .find(|control| control.key() == key)
                    .ok_or_else(wrong_key)?,
                choice: pod_preset::HdType19Choice::from_index(index)
                    .map_err(|error| error.detail())?,
            })),
            8..=10 => Err(wrong_key()),
            _ => Err("Choice type must be 8, 9, 10, 11, 12, 13 or 19.".into()),
        }
    }

    pub fn field(self) -> Option<Hd500xField> {
        let (slot, model, key, choices) = match self {
            Self::Type8(p) => (
                p.slot,
                p.model_id,
                pod_preset::hd_type8_choice_key(p.model_id)?,
                Hd500xChoices::Type8,
            ),
            Self::Type9(p) => (
                p.slot,
                p.model_id,
                pod_preset::hd_type9_choice_key(p.model_id)?,
                Hd500xChoices::Type9,
            ),
            Self::Type10(p) => (
                p.slot,
                p.model_id,
                pod_preset::hd_type10_choice_key(p.model_id)?,
                Hd500xChoices::Type10,
            ),
            Self::Type11(p) => (p.slot, p.model_id, p.control.key(), Hd500xChoices::Type11),
            Self::Type12(p) => (p.slot, p.model_id, p.control.key(), Hd500xChoices::Type12),
            Self::Type13(p) => (p.slot, p.model_id, p.control.key(), Hd500xChoices::Type13),
            Self::Type19(p) => (p.slot, p.model_id, p.control.key(), Hd500xChoices::Type19),
        };
        Some(Hd500xField::Choice {
            slot: slot.index() as u8,
            model,
            key,
            choices,
        })
    }

    pub fn choice_index(self) -> u8 {
        match self {
            Self::Type8(p) => p.choice.index(),
            Self::Type9(p) => p.choice.index(),
            Self::Type10(p) => p.choice.index(),
            Self::Type11(p) => p.choice.index(),
            Self::Type12(p) => p.choice.index(),
            Self::Type13(p) => p.choice.index(),
            Self::Type19(p) => p.choice.index(),
        }
    }

    pub fn write(self, library: &mut HdEditorLibrary) -> Result<(), String> {
        self.write_entry(library, self.file_index())
    }

    fn write_entry(self, library: &mut HdEditorLibrary, entry: usize) -> Result<(), String> {
        let session = Session::extension(ProductProfile::PodHd500x)
            .map_err(|error| hd_rejection_text(&error))?;
        match self {
            Self::Type8(p) => session.set_hd_type8_choice(library, entry, p.slot, p.choice),
            Self::Type9(p) => session.set_hd_type9_choice(library, entry, p.slot, p.choice),
            Self::Type10(p) => session.set_hd_type10_choice(library, entry, p.slot, p.choice),
            Self::Type11(p) => {
                session.set_hd_type11_choice(library, entry, p.slot, p.control, p.choice)
            }
            Self::Type12(p) => {
                session.set_hd_type12_choice(library, entry, p.slot, p.control, p.choice)
            }
            Self::Type13(p) => {
                session.set_hd_type13_choice(library, entry, p.slot, p.control, p.choice)
            }
            Self::Type19(p) => {
                session.set_hd_type19_choice(library, entry, p.slot, p.control, p.choice)
            }
        }
        .map_err(|error| hd_rejection_text(&error))
    }
}

impl HdDocument {
    /// Validate against an isolated copy before staging. The draft and its save
    /// baseline stay intact until the choice is applied.
    pub fn stage_choice(
        &mut self,
        pending: PendingChoice,
    ) -> Result<(Hd500xIntent, Disposition), String> {
        let file = self
            .hd_library
            .file(pending.file_index())
            .ok_or("Select an HD Edit file first.")?;
        let mut preview = HdEditorLibrary::default();
        let entry = preview
            .import_bytes(file.as_bytes().to_vec())
            .map_err(|error| error.detail())?;
        pending.write_entry(&mut preview, entry)?;

        let field = pending.field().ok_or("The choice is unavailable.")?;
        let Some(Hd500xIntent::Edit {
            old: stored, new, ..
        }) = self.hd_choice_intent(pending, ChoiceDecision::Apply, Hd500xSurface::Editor)
        else {
            return Err("The choice is unavailable for this HD Edit file.".into());
        };
        let staged = self
            .staged_choices()
            .find(|staged| {
                staged.file_index() == pending.file_index() && staged.field() == Some(field)
            })
            .map(|staged| Hd500xValue::Choice(staged.choice_index()));
        let intent = Hd500xIntent::Edit {
            edit: Hd500xEdit::Stage,
            surface: Hd500xSurface::Editor,
            field,
            old: staged.or(stored),
            new,
        };
        if staged == new {
            return Ok((intent, Disposition::NoOp));
        }
        match pending {
            PendingChoice::Type8(p) => {
                self.stage_hd_type8_choice(p.file_index, p.slot, p.model_id, p.choice)
            }
            PendingChoice::Type9(p) => {
                self.stage_hd_type9_choice(p.file_index, p.slot, p.model_id, p.choice)
            }
            PendingChoice::Type10(p) => {
                self.stage_hd_type10_choice(p.file_index, p.slot, p.model_id, p.choice)
            }
            PendingChoice::Type11(p) => {
                self.stage_hd_type11_choice(p.file_index, p.slot, p.model_id, p.control, p.choice)
            }
            PendingChoice::Type12(p) => {
                self.stage_hd_type12_choice(p.file_index, p.slot, p.model_id, p.control, p.choice)
            }
            PendingChoice::Type13(p) => {
                self.stage_hd_type13_choice(p.file_index, p.slot, p.model_id, p.control, p.choice)
            }
            PendingChoice::Type19(p) => {
                self.stage_hd_type19_choice(p.file_index, p.slot, p.model_id, p.control, p.choice)
            }
        }
        Ok((intent, Disposition::Accepted))
    }
}
