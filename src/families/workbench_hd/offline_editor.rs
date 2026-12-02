//! Local edits to the source parameters used by Workbench HD's program writer.

mod drafts;
pub use drafts::{Drafts, PresetSlot};

use super::{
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

/// Owns the loaded parameter records. History captures the source settings,
/// including float bits and ordering, so restores can be rendered with the
/// same caller-supplied assets as the original.
pub struct Document {
    info: PresetInfo,
    name: Option<Vec<u8>>,
    parameters: Vec<PresetParameter>,
    history: History<Vec<PresetParameter>>,
    saved: Option<Vec<PresetParameter>>,
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        Ok(Self::new(Wb2Preset::parse(bytes)?))
    }

    pub fn new(preset: Wb2Preset<'_>) -> Self {
        Self {
            info: preset.info,
            name: preset.name.map(<[u8]>::to_vec),
            history: History::new(preset.parameters.clone()),
            parameters: preset.parameters,
            saved: None,
        }
    }

    pub fn parameter(&self, key: ParameterKey) -> Option<&PresetParameter> {
        self.parameters.iter().rfind(|p| key.matches(p))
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
        &self.parameters
    }

    pub fn is_dirty(&self) -> bool {
        &self.parameters
            != self
                .saved
                .as_ref()
                .unwrap_or_else(|| self.history.original())
    }

    pub(super) fn mark_saved(&mut self) {
        self.end_gesture();
        self.saved = (&self.parameters != self.history.original()).then(|| self.parameters.clone());
    }

    pub fn can_restore(&self, action: HistoryAction) -> bool {
        self.history
            .target(action, &self.parameters, Vec::eq)
            .is_some()
    }

    /// Bracket a single continuous editor control gesture. CLI edits are
    /// discrete actions and use the same dispatch without a gesture.
    pub fn begin_gesture(&mut self) {
        self.history.begin_gesture(&self.parameters);
    }

    pub fn end_gesture(&mut self) {
        self.history.end_gesture(&self.parameters, Vec::eq);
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
                Ok(self.history.apply(action, &mut self.parameters, Vec::eq)),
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
                info: self.info,
                name: self.name.as_deref(),
                parameters: self.parameters.clone(),
            },
            models,
            default_eq,
        )
    }

    fn set_parameter(&mut self, key: ParameterKey, value: ParameterValue) -> Result<bool, String> {
        // The program writer uses the last PARM when an address occurs twice.
        let index = self
            .parameters
            .iter()
            .rposition(|p| key.matches(p))
            .ok_or_else(|| key.missing())?;
        let current = self.parameters[index];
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
        self.history.record(self.parameters.clone());
        self.parameters[index] = replacement;
        Ok(true)
    }
}
