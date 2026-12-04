//! Local edits to the source parameters used by Workbench HD's program writer.

mod drafts;
pub use drafts::{Drafts, LibrarianAction, PresetSlot, VerifiedGuitar};

use std::{borrow::Cow, sync::Arc};

use super::{
    bank_bundle::Wb2PresetRecord,
    preset::{PresetInfo, PresetParameter, Wb2Preset},
    program::{DEFAULT_EQ_WORDS, PROGRAM_WORDS, render_program},
};
use crate::{
    session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent},
    shared::history::{History, HistoryAction},
    workbench_asset::CallerSuppliedDecodedModel,
};

pub use super::program::ParameterKey;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterValue {
    Integer(u32),
    Float(f32),
}

impl ParameterValue {
    fn encoded(self) -> (u32, u32) {
        match self {
            Self::Integer(value) => (0, value),
            Self::Float(value) => (1, value.to_bits()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    SetParameter {
        key: ParameterKey,
        value: ParameterValue,
    },
    History(HistoryAction),
}

struct PresetSource {
    info: PresetInfo,
    name: Option<Vec<u8>>,
    display_name: String,
    bytes: Option<Box<[u8]>>,
}

/// History and clipboard snapshots share the source record and parameter
/// words. Editing a parameter takes a private copy of those words.
#[derive(Clone)]
struct Revision {
    source: Arc<PresetSource>,
    parameters: Arc<Vec<PresetParameter>>,
}

impl Revision {
    fn encoded(&self) -> Result<Cow<'_, [u8]>, String> {
        let bytes = self
            .source
            .bytes
            .as_deref()
            .ok_or("Missing source WB2P record.")?;
        Wb2PresetRecord::parse(bytes)?.with_parameters(&self.parameters)
    }

    fn same_as(&self, other: &Self) -> bool {
        if self.parameters != other.parameters {
            return false;
        }
        if Arc::ptr_eq(&self.source, &other.source) {
            return true;
        }
        if self.source.info != other.source.info || self.source.name != other.source.name {
            return false;
        }
        match (&self.source.bytes, &other.source.bytes) {
            (Some(_), Some(_)) => {
                matches!((self.encoded(), other.encoded()), (Ok(left), Ok(right)) if left == right)
            }
            (None, None) => true,
            _ => false,
        }
    }
}

/// Keeps the loaded original, file checkpoint and history for one slot.
pub struct Document {
    current: Revision,
    history: History<Revision>,
    saved: Option<Revision>,
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        Ok(Self::from_record(&Wb2PresetRecord::parse(bytes)?))
    }

    pub fn new(preset: Wb2Preset<'_>) -> Self {
        Self::from_preset(preset, None)
    }

    fn from_record(record: &Wb2PresetRecord<'_>) -> Self {
        Self::from_preset(record.preset().clone(), Some(record.as_bytes().into()))
    }

    fn from_preset(preset: Wb2Preset<'_>, bytes: Option<Box<[u8]>>) -> Self {
        let current = Revision {
            source: Arc::new(PresetSource {
                info: preset.info,
                name: preset.name.map(<[u8]>::to_vec),
                display_name: super::preview::preset_name(preset.name).into_owned(),
                bytes,
            }),
            parameters: Arc::new(preset.parameters),
        };
        Self {
            history: History::new(current.clone()),
            current,
            saved: None,
        }
    }

    fn name(&self) -> &str {
        &self.current.source.display_name
    }

    fn is_modified(&self) -> bool {
        !self.current.same_as(self.history.original())
    }

    fn replace(&mut self, replacement: &Revision) -> bool {
        self.end_gesture();
        if self.current.same_as(replacement) {
            return false;
        }
        self.history
            .record(std::mem::replace(&mut self.current, replacement.clone()));
        true
    }

    pub fn parameter(&self, key: ParameterKey) -> Option<&PresetParameter> {
        self.current.parameters.iter().rfind(|p| key.matches(p))
    }

    pub fn value(&self, key: ParameterKey) -> Option<ParameterValue> {
        let parameter = self.parameter(key)?;
        match parameter.type_tag {
            0 => Some(ParameterValue::Integer(parameter.value_bits)),
            1 => {
                let value = f32::from_bits(parameter.value_bits);
                value.is_finite().then_some(ParameterValue::Float(value))
            }
            _ => None,
        }
    }

    pub fn parameters(&self) -> &[PresetParameter] {
        &self.current.parameters
    }

    pub fn is_dirty(&self) -> bool {
        !self.current.same_as(
            self.saved
                .as_ref()
                .unwrap_or_else(|| self.history.original()),
        )
    }

    pub(super) fn mark_saved(&mut self) {
        self.end_gesture();
        self.saved = self.is_modified().then(|| self.current.clone());
    }

    pub fn can_restore(&self, action: HistoryAction) -> bool {
        self.history
            .target(action, &self.current, Revision::same_as)
            .is_some()
    }

    /// Bracket a single continuous editor control gesture. CLI edits are
    /// discrete actions and use the same dispatch without a gesture.
    pub fn begin_gesture(&mut self) {
        self.history.begin_gesture(&self.current);
    }

    pub fn end_gesture(&mut self) {
        self.history.end_gesture(&self.current, Revision::same_as);
    }

    /// Shared dispatch for desktop controls and offline CLI actions.
    pub fn apply(
        &mut self,
        action: Action,
        input: WidgetInput,
        operation: &Operation,
    ) -> Result<Disposition, String> {
        let (intent, result) = match action {
            Action::SetParameter { key, value } => (
                WorkbenchHdIntent::SetParameter { key },
                self.set_parameter(key, value),
            ),
            Action::History(action) => (
                match action {
                    HistoryAction::Undo => WorkbenchHdIntent::Undo,
                    HistoryAction::Redo => WorkbenchHdIntent::Redo,
                    HistoryAction::RevertToOriginal => WorkbenchHdIntent::RevertToOriginal,
                },
                Ok(self
                    .history
                    .apply(action, &mut self.current, Revision::same_as)),
            ),
        };
        let result = result.map(|changed| {
            if changed {
                Disposition::Applied
            } else {
                Disposition::NoOp
            }
        });
        operation.workbench_hd_editor(
            input,
            intent,
            result.as_ref().copied().unwrap_or(Disposition::Failed),
        );
        result
    }

    pub fn render(
        &self,
        models: &[CallerSuppliedDecodedModel<'_>],
        default_eq: &[u32; DEFAULT_EQ_WORDS],
    ) -> Result<[u32; PROGRAM_WORDS], String> {
        render_program(
            &Wb2Preset {
                info: self.current.source.info,
                name: self.current.source.name.as_deref(),
                parameters: self.parameters().to_vec(),
            },
            models,
            default_eq,
        )
    }

    fn set_parameter(&mut self, key: ParameterKey, value: ParameterValue) -> Result<bool, String> {
        // The program writer uses the last PARM when an address occurs twice.
        let index = self
            .current
            .parameters
            .iter()
            .rposition(|p| key.matches(p))
            .ok_or_else(|| key.missing())?;
        let current = self.current.parameters[index];
        let (type_tag, value_bits) = value.encoded();
        let replacement = PresetParameter {
            type_tag,
            value_bits,
            ..current
        };
        key.validate(&replacement)?;
        if type_tag != current.type_tag {
            return Err("WB2P parameter edit would change the original PARM type.".into());
        }
        if current == replacement {
            return Ok(false);
        }
        self.history.record(self.current.clone());
        Arc::make_mut(&mut self.current.parameters)[index] = replacement;
        Ok(true)
    }
}
