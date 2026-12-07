//! Offline Workbench HD dialog exchanges. No native transport is admitted here.

use crate::session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent};
use line6_devices::family::workbench_hd::dialog_frames;

/// Presentation navigation, shared by the desktop and offline CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewAction {
    Pickups,
    Strings,
    Levels,
    Tunings,
    Close,
}

impl ViewAction {
    pub fn record(self, operation: &Operation, input: WidgetInput) {
        let intent = match self {
            Self::Pickups => WorkbenchHdIntent::ViewPickups,
            Self::Strings => WorkbenchHdIntent::ViewStrings,
            Self::Levels => WorkbenchHdIntent::OpenStringLevels,
            Self::Tunings => WorkbenchHdIntent::OpenAltTunings,
            Self::Close => WorkbenchHdIntent::CloseHdDialog,
        };
        operation.workbench_hd_editor(input, intent, Disposition::Applied);
    }
}

/// Convert an HD global level in dB to its 24-bit fractional word.
/// Uses the same pinned software power as the HD program writer.
pub fn level_word(db: f32) -> Result<u32, &'static str> {
    if !db.is_finite() || !(-18.0..=0.0).contains(&db) {
        return Err("global string level must be between -18 and 0 dB");
    }
    let linear = crate::math::engine_wb2_pow10(f64::from(db) / 20.0) as f32;
    Ok(((f64::from(linear.clamp(-1.0, 1.0)) * 8_388_607.0 + 0.5) as u32) & 0xff_ffff)
}

/// Display conversion from an HD fractional word. Zero and out-of-range
/// results display as zero, as in the original read callback.
pub fn level_db(word: u32) -> Result<f32, &'static str> {
    if word > 0xff_ffff {
        return Err("VXWORD exceeds 24 bits");
    }
    if word == 0 {
        return Ok(0.0);
    }
    let signed = ((word << 8) as i32) >> 8;
    let fraction = signed as f32 / 8_388_607.0;
    let db = 20.0 * libm::log10f(fraction);
    Ok(if (-18.0..=0.0).contains(&db) { db } else { 0.0 })
}

/// A synthetic global-level exchange. The caller supplies the read response;
/// messages accumulate locally and never open a device.
#[derive(Debug)]
pub struct Levels {
    original: Option<[f32; 6]>,
    current: Option<[f32; 6]>,
    transcript: Vec<Vec<u8>>,
    closed: bool,
}

impl Levels {
    /// Start with the read request used by the original dialog.
    pub fn new() -> Self {
        Self {
            original: None,
            current: None,
            transcript: vec![dialog_frames::read_levels()],
            closed: false,
        }
    }

    /// Supply one complete synthetic response. A failed response does not
    /// permit edits or stores.
    pub fn accept_reply(&mut self, reply: &[u8]) -> Result<(), &'static str> {
        if self.closed || self.original.is_some() {
            return Err("level read is no longer pending");
        }
        let words = dialog_frames::decode_levels(reply)?;
        let mut values = [0.0; 6];
        for (value, word) in values.iter_mut().zip(words) {
            *value = level_db(word)?;
        }
        self.original = Some(values);
        self.current = Some(values);
        Ok(())
    }

    pub fn values(&self) -> Option<[f32; 6]> {
        self.current
    }

    /// Preview a complete set of levels in dB.
    pub fn preview(&mut self, values: [f32; 6]) -> Result<(), &'static str> {
        self.require_open()?;
        let message = encode_levels(values)?;
        self.current = Some(values);
        self.transcript.push(message);
        Ok(())
    }

    /// Cancel restores the initial levels; OK stores the current levels.
    pub fn finish(&mut self, store: bool) -> Result<(), &'static str> {
        self.require_open()?;
        let message = if store {
            dialog_frames::store_levels()
        } else {
            encode_levels(self.original.expect("open levels have a reply"))?
        };
        self.transcript.push(message);
        self.closed = true;
        Ok(())
    }

    pub fn transcript(&self) -> &[Vec<u8>] {
        &self.transcript
    }

    fn require_open(&self) -> Result<(), &'static str> {
        if self.closed || self.original.is_none() {
            Err("level dialog has no active read")
        } else {
            Ok(())
        }
    }
}

fn encode_levels(values: [f32; 6]) -> Result<Vec<u8>, &'static str> {
    let mut words = [0; 6];
    for (word, value) in words.iter_mut().zip(values) {
        *word = level_word(value)?;
    }
    dialog_frames::set_levels(words)
}

impl Default for Levels {
    fn default() -> Self {
        Self::new()
    }
}

/// Offline knob-tuning request and write messages. Button bindings remain
/// outside this type until their exchange behavior is verified.
#[derive(Debug, Default)]
pub struct Tunings {
    transcript: Vec<Vec<u8>>,
}

impl Tunings {
    pub fn request(&mut self, index: u8) {
        self.transcript.push(dialog_frames::read_tuning(index));
    }

    pub fn write(&mut self, index: u8, pitches: [u32; 6], name: &[u8]) -> Result<(), &'static str> {
        self.transcript
            .push(dialog_frames::write_tuning(index, pitches, name)?);
        Ok(())
    }

    pub fn transcript(&self) -> &[Vec<u8>] {
        &self.transcript
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_level_cancel_and_store_follow_the_original_order() {
        let original = [0x7fffff; 6];
        let mut reply = dialog_frames::set_levels(original).unwrap();
        reply[6] = 0x57;
        let changed = [-6.0; 6];
        for store in [false, true] {
            let mut levels = Levels::new();
            assert!(levels.preview(changed).is_err());
            assert!(levels.accept_reply(&reply[..43]).is_err());
            levels.accept_reply(&reply).unwrap();
            levels.preview(changed).unwrap();
            levels.finish(store).unwrap();
            assert!(levels.finish(store).is_err());
            assert_eq!(levels.transcript()[0], dialog_frames::read_levels());
            assert_eq!(levels.transcript()[1], encode_levels(changed).unwrap());
            assert_eq!(
                levels.transcript()[2],
                if store {
                    dialog_frames::store_levels()
                } else {
                    dialog_frames::set_levels(original).unwrap()
                }
            );
        }
    }

    #[test]
    fn tuning_transcript_contains_only_explicit_requests_and_writes() {
        let mut tuning = Tunings::default();
        tuning.request(0);
        assert!(tuning.write(0, [0x1000000; 6], b"bad").is_err());
        tuning.write(1, [0; 6], b"Test").unwrap();
        assert_eq!(tuning.transcript().len(), 2);
        assert_eq!(tuning.transcript()[0], dialog_frames::read_tuning(0));
        assert_eq!(
            tuning.transcript()[1],
            dialog_frames::write_tuning(1, [0; 6], b"Test").unwrap()
        );
    }

    #[test]
    fn level_math_covers_host_clamp_and_known_vectors() {
        assert_eq!(level_word(0.0), Ok(0x7fffff));
        assert_eq!(level_word(-6.0), Ok(0x4026e6));
        assert_eq!(level_db(0), Ok(0.0));
        assert_eq!(level_db(0xffffff), Ok(0.0));
        assert!((level_db(0x4026e6).unwrap() + 6.0).abs() < 0.0001);
        assert!(level_word(f32::NAN).is_err());
        assert!(level_word(1.0).is_err());
    }

    #[test]
    fn cancel_reencodes_the_displayed_starting_levels() {
        let mut reply = dialog_frames::set_levels([1, 0x4026e6, 0, 0xffffff, 0x7fffff, 1]).unwrap();
        reply[6] = 0x57;
        let mut levels = Levels::new();
        levels.accept_reply(&reply).unwrap();
        let restored = levels.values().unwrap();
        assert_eq!(restored[0], 0.0);
        assert!((restored[1] + 6.0).abs() < 0.0001);
        levels.preview([-12.0; 6]).unwrap();
        levels.finish(false).unwrap();
        assert_eq!(levels.transcript()[2], encode_levels(restored).unwrap());
    }
}
