//! Restore snapshots through the ordinary PODxt controller encoder.

use super::direct::{Edit, working_tone};
use crate::pod_preset::PodControl;
use line6_devices::{
    family::podxt::{EditorBuffer, controls::direct_edit, linked_variax::ElectricControl},
    session::{Link, Session},
};

type Value = (&'static str, u32);

pub fn same_tone(left: &EditorBuffer, right: &EditorBuffer) -> bool {
    left.channel == right.channel && left.tone.raw[7..167] == right.tone.raw[7..167]
}

pub struct Restore {
    before: EditorBuffer,
    target: EditorBuffer,
    models: Vec<Value>,
    values: Vec<Value>,
}

impl Restore {
    pub fn prepare(before: &EditorBuffer, target: &EditorBuffer) -> Result<Self, String> {
        direct_edit::admission()?;
        if before.channel != target.channel || before.packs.0 != target.packs.0 {
            return Err("The PODxt channel or installed packs changed.".into());
        }

        let tone = working_tone(target)?;
        let (models, values): (Vec<_>, Vec<_>) = tone
            .table_controls(target.packs.0)
            .into_iter()
            .filter(|row| {
                row.direct_parameter().is_some()
                    || ElectricControl::new(&row.parameter.key).is_some()
            })
            .filter_map(|row| row.bits.map(|bits| (row, bits)))
            .partition(|(row, _)| row.parameter.catalog.is_some());
        let values_from = |rows: Vec<(PodControl<'static>, u32)>| -> Vec<Value> {
            rows.into_iter()
                .map(|(row, bits)| (row.parameter.key.as_str(), bits))
                .collect()
        };
        let mut models = values_from(models);
        // The cab model and its microphone choices depend on the amp.
        models.sort_by_key(|(key, _)| match *key {
            "AMP_MODEL" => 0,
            "CAB_MODEL" => 1,
            _ => 2,
        });
        let mut values = values_from(values);
        values.sort_by_key(|(key, _)| match *key {
            "TEMPO" => 0,
            "MOD_NOTE" | "DELAY_NOTE" => 1,
            _ => 2,
        });
        let restore = Self {
            before: before.clone(),
            target: target.clone(),
            models,
            values,
        };

        // Refuse a snapshot that needs an unsupported message before touching the link.
        let mut projected = before.clone();
        for value in &restore.models {
            if let Some(edit) = changed(&projected, *value)? {
                projected = edit.into_projection();
            }
        }
        restore.controls(&projected)?;
        Ok(restore)
    }

    fn controls(&self, before: &EditorBuffer) -> Result<Vec<Edit>, String> {
        let mut projected = before.clone();
        let mut edits = Vec::new();
        for &value in &self.values {
            if let Some(edit) = changed(&projected, value)? {
                projected = edit.projection().clone();
                edits.push(edit);
            }
        }
        if !same_tone(&projected, &self.target) {
            return Err(
                "Some changes in this snapshot cannot be restored through live controls.".into(),
            );
        }
        Ok(edits)
    }

    pub fn send<L: Link>(
        &self,
        session: &mut Session<L>,
        outstanding: &mut bool,
    ) -> Result<EditorBuffer, String> {
        let mut buffer = self.before.clone();
        for &value in &self.models {
            if let Some(edit) = changed(&buffer, value)? {
                // Each model uses its ordinary merge. Disable amp defaults
                // so changing the model does not intentionally reset the amp.
                buffer = edit.send(session, false, outstanding)?;
            }
        }
        for edit in self.controls(&buffer)? {
            buffer = edit.send(session, false, outstanding)?;
        }
        Ok(buffer)
    }
}

fn changed(buffer: &EditorBuffer, (key, bits): Value) -> Result<Option<Edit>, String> {
    let current = working_tone(buffer)?;
    if current
        .editor_control(key, buffer.packs.0)
        .and_then(|row| row.bits)
        == Some(bits)
    {
        return Ok(None);
    }
    if let Some(control) = ElectricControl::new(key) {
        linked_variax_admission()?;
        return Edit::linked_variax(buffer, control, bits).map(Some);
    }
    Edit::parameters(buffer, &[(key, bits)]).map(Some)
}

fn linked_variax_admission() -> Result<(), String> {
    line6_devices::family::podxt::linked_variax::admission().map_err(str::to_owned)
}
