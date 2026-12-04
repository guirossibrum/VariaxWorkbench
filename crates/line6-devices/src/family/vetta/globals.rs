//! Offline globals read based on Line 6 Edit 3.06 L6VettaDevice.UpdateGlobals.

use super::{HEADER, Model};
use std::time::Duration;

const REQUEST: [u8; 8] = [0xf0, 0x00, 0x01, 0x0c, 0x03, 0x0c, 0x00, 0xf7];
const REPLY_WAIT: Duration = Duration::from_secs(1);

/// Fields decoded from the 20 data bytes of a Vetta II globals reply.
/// Selectors remain wire values. The gain conversion has no verified unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Globals {
    pub model: Model,
    pub air_active: bool,
    pub air_model: u8,
    pub wide_mode_enabled: bool,
    pub wide_mode_trim_raw: u8,
    pub speakers_enabled: bool,
    pub cabinet_mode: u8,
    pub stereo_enabled: bool,
    pub digital_out_format: u8,
    pub digital_out_source: u8,
    pub digital_out_jack: u8,
    pub digital_out_gain_raw: [u8; 2],
    pub variax_in_enabled: bool,
    pub digital_in_source: u8,
    pub analog_in_enabled: bool,
    pub variax_control_enabled: bool,
    pub variax_wl: bool,
    pub loudness: bool,
    pub presence: bool,
    pub favorite_switch_function: u8,
}

impl Globals {
    pub fn wide_mode_trim(&self) -> f32 {
        f32::from(self.wide_mode_trim_raw) / 96.0
    }

    pub fn digital_out_gain(&self) -> i16 {
        let [flag, value] = self.digital_out_gain_raw;
        i16::from(value) - if flag == 0 { 0 } else { 16 }
    }

    fn decode(model: Model, frame: &[u8]) -> Option<Self> {
        let fields = frame
            .strip_prefix(&HEADER)?
            .strip_prefix(&[0x0d])?
            .strip_suffix(&[0xf7])?;
        let &[
            air_active,
            air_model,
            wide_mode,
            trim,
            speakers,
            cabinet_mode,
            stereo,
            digital_out_format,
            digital_out_source,
            digital_out_jack,
            gain_flag,
            gain_value,
            variax_in,
            digital_in_source,
            analog_in,
            variax_control,
            variax_wl,
            loudness,
            presence,
            favorite_switch_function,
        ] = fields
        else {
            return None;
        };
        if fields.iter().any(|byte| *byte > 0x7f) {
            return None;
        }
        Some(Self {
            model,
            air_active: air_active != 0,
            air_model,
            wide_mode_enabled: wide_mode != 0,
            wide_mode_trim_raw: trim,
            speakers_enabled: speakers != 0,
            cabinet_mode,
            stereo_enabled: stereo == 0,
            digital_out_format,
            digital_out_source,
            digital_out_jack,
            digital_out_gain_raw: [gain_flag, gain_value],
            variax_in_enabled: variax_in != 0,
            digital_in_source,
            analog_in_enabled: analog_in != 0,
            variax_control_enabled: variax_control != 0,
            variax_wl: variax_wl != 0,
            loudness: loudness != 0,
            presence: presence != 0,
            favorite_switch_function,
        })
    }
}

/// Complete SysEx frames from an offline transport. A native route needs its
/// own verified identity, gates, framing and checked release before admission.
pub trait OfflineTransport {
    fn send(&mut self, request: &[u8]) -> Result<(), String>;
    fn receive_sysex(&mut self, wait: Duration) -> Result<Option<Vec<u8>>, String>;
    fn release(self) -> Result<(), String>;
}

/// Send one globals query for a known editor product and release the transport
/// on every outcome. A timeout returns `Ok(None)`; each ignored frame starts
/// a new one-second wait, matching the original request loop.
pub fn read(
    mut transport: impl OfflineTransport,
    editor_id: u32,
) -> Result<Option<Globals>, String> {
    let result = (|| {
        let model = Model::from_editor_id(editor_id)
            .ok_or_else(|| "Unsupported Vetta II editor product ID.".to_owned())?;
        transport.send(&REQUEST)?;
        while let Some(frame) = transport.receive_sysex(REPLY_WAIT)? {
            if let Some(globals) = Globals::decode(model, &frame) {
                return Ok(Some(globals));
            }
        }
        Ok(None)
    })();
    match transport.release() {
        Ok(()) => result,
        Err(release) => Err(match result {
            Ok(_) => format!("Checked release failed: {release}"),
            Err(error) => format!("{error} Checked release also failed: {release}"),
        }),
    }
}

#[cfg(test)]
mod tests;
