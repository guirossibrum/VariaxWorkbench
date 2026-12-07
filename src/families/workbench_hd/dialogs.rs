//! Offline Workbench HD dialog exchanges. No native transport is admitted here.

use crate::session_log::{Disposition, Operation, WidgetInput, WorkbenchHdIntent};
use line6_devices::family::workbench_hd::dialog_frames;
use std::time::Duration;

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
        self.record_outcome(operation, input, Disposition::Applied);
    }

    pub fn record_outcome(
        self,
        operation: &Operation,
        input: WidgetInput,
        disposition: Disposition,
    ) {
        let intent = match self {
            Self::Pickups => WorkbenchHdIntent::ViewPickups,
            Self::Strings => WorkbenchHdIntent::ViewStrings,
            Self::Levels => WorkbenchHdIntent::OpenStringLevels,
            Self::Tunings => WorkbenchHdIntent::OpenAltTunings,
            Self::Close => WorkbenchHdIntent::CloseHdDialog,
        };
        operation.workbench_hd_editor(input, intent, disposition);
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
#[derive(Clone, Debug)]
pub struct Levels {
    original: Option<[f32; 6]>,
    current: Option<[f32; 6]>,
    transcript: Vec<Vec<u8>>,
    closed: bool,
}

/// Scriptable, in-memory link used only for offline dialog simulations.
/// It cannot enumerate, open, or submit bytes to any native transport.
#[derive(Debug)]
pub struct FakeLevelLink {
    reply: Vec<u8>,
    fail_write: Option<usize>,
    fail_release: bool,
    writes: Vec<Vec<u8>>,
    read_windows: Vec<Duration>,
    release_attempted: bool,
    released: bool,
}

impl FakeLevelLink {
    pub fn new(reply: Vec<u8>, fail_write: Option<usize>, fail_release: bool) -> Self {
        Self {
            reply,
            fail_write,
            fail_release,
            writes: Vec::new(),
            read_windows: Vec::new(),
            release_attempted: false,
            released: false,
        }
    }

    fn write(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        if self.release_attempted {
            return Err("fake link release already attempted".into());
        }
        self.writes.push(bytes);
        if self.fail_write == Some(self.writes.len()) {
            Err("synthetic write failed".into())
        } else {
            Ok(())
        }
    }

    fn release(&mut self) -> Result<(), String> {
        if self.release_attempted {
            return Err("fake link release already attempted".into());
        }
        self.release_attempted = true;
        if self.fail_release {
            Err("synthetic release failed".into())
        } else {
            self.released = true;
            Ok(())
        }
    }

    fn read(&mut self, timeout: Duration) -> Result<&[u8], String> {
        if self.release_attempted {
            return Err("fake link release already attempted".into());
        }
        self.read_windows.push(timeout);
        if self.reply.is_empty() {
            Err("synthetic read timed out".into())
        } else {
            Ok(&self.reply)
        }
    }

    pub fn writes(&self) -> &[Vec<u8>] {
        &self.writes
    }
    pub fn released(&self) -> bool {
        self.released
    }
    pub fn release_attempted(&self) -> bool {
        self.release_attempted
    }
    pub fn read_windows(&self) -> &[Duration] {
        &self.read_windows
    }
}

/// An offline level dialog using the concrete fake link, never a live adapter.
#[derive(Debug)]
pub struct FakeLevelDialog {
    link: FakeLevelLink,
    levels: Levels,
    active: bool,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum LevelAction {
    Set { string: u8, db: f32 },
    Store,
    Cancel,
}

impl FakeLevelDialog {
    /// Run the same typed synthetic action from GUI or CLI. No values are
    /// written to the session log.
    pub fn apply(
        &mut self,
        action: LevelAction,
        input: WidgetInput,
        operation: &Operation,
    ) -> Result<(), String> {
        let mut no_op = false;
        let (intent, result) = match action {
            LevelAction::Set { string, db } => {
                let intent = WorkbenchHdIntent::HdStringLevel { string };
                let result = match self.values() {
                    Some(mut values) if usize::from(string) < values.len() => {
                        if values[usize::from(string)] == db {
                            no_op = true;
                            Ok(())
                        } else {
                            values[usize::from(string)] = db;
                            self.preview(values)
                        }
                    }
                    _ => Err("invalid string or inactive synthetic dialog".into()),
                };
                (intent, result)
            }
            LevelAction::Store => (WorkbenchHdIntent::StoreHdStringLevels, self.finish(true)),
            LevelAction::Cancel => (WorkbenchHdIntent::CancelHdStringLevels, self.finish(false)),
        };
        operation.workbench_hd_editor(
            input,
            intent,
            if no_op {
                Disposition::NoOp
            } else if result.is_ok() {
                Disposition::Applied
            } else {
                Disposition::Failed
            },
        );
        result
    }
    pub fn open(mut link: FakeLevelLink) -> Self {
        let mut levels = Levels::new();
        let read = link
            .write(dialog_frames::read_levels())
            .and_then(|()| link.read(Duration::from_secs(5)))
            .and_then(|reply| levels.accept_reply(reply).map_err(str::to_owned));
        let error = read.err().map(|error| with_release(error, link.release()));
        Self {
            link,
            levels,
            active: error.is_none(),
            error,
        }
    }

    pub fn values(&self) -> Option<[f32; 6]> {
        self.active.then(|| self.levels.values()).flatten()
    }

    pub fn preview(&mut self, values: [f32; 6]) -> Result<(), String> {
        if !self.active {
            return Err("synthetic dialog is not active".into());
        }
        let mut candidate = self.levels.clone();
        candidate.preview(values).map_err(str::to_owned)?;
        let frame = candidate
            .transcript()
            .last()
            .expect("preview appends a frame")
            .clone();
        if let Err(error) = self.link.write(frame) {
            let error = with_release(error, self.link.release());
            self.active = false;
            self.error = Some(error.clone());
            return Err(error);
        }
        self.levels = candidate;
        Ok(())
    }

    pub fn finish(&mut self, store: bool) -> Result<(), String> {
        if !self.active {
            return Err("synthetic dialog is not active".into());
        }
        let mut candidate = self.levels.clone();
        candidate.finish(store).map_err(str::to_owned)?;
        let frame = candidate
            .transcript()
            .last()
            .expect("finish appends a frame")
            .clone();
        let operation = self.link.write(frame);
        let release = self.link.release();
        self.active = false;
        let result = match (operation, release) {
            (Ok(()), Ok(())) => {
                self.levels = candidate;
                Ok(())
            }
            (Err(error), release) => Err(with_release(error, release)),
            (Ok(()), Err(error)) => Err(error),
        };
        self.error = result.as_ref().err().cloned();
        result
    }

    pub fn link(&self) -> &FakeLevelLink {
        &self.link
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

fn with_release(error: String, release: Result<(), String>) -> String {
    match release {
        Ok(()) => error,
        Err(release) => format!("{error}; {release}"),
    }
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

    #[test]
    fn fake_level_dialog_checks_release_and_stops_after_failures() {
        let mut reply = dialog_frames::set_levels([0x7fffff; 6]).unwrap();
        reply[6] = 0x57;
        for store in [false, true] {
            let mut dialog = FakeLevelDialog::open(FakeLevelLink::new(reply.clone(), None, false));
            dialog.preview([-6.0; 6]).unwrap();
            dialog.finish(store).unwrap();
            assert!(dialog.link().released());
            assert_eq!(dialog.link().read_windows(), &[Duration::from_secs(5)]);
            assert_eq!(dialog.link().writes().len(), 3);
            assert_eq!(dialog.link().writes()[0], dialog_frames::read_levels());
            assert_eq!(dialog.link().writes()[1], encode_levels([-6.0; 6]).unwrap());
            assert_eq!(
                dialog.link().writes()[2],
                if store {
                    dialog_frames::store_levels()
                } else {
                    encode_levels([0.0; 6]).unwrap()
                }
            );
            assert!(dialog.preview([-3.0; 6]).is_err());
        }
        let bad_read = FakeLevelDialog::open(FakeLevelLink::new(vec![], None, true));
        assert_eq!(bad_read.link().read_windows(), &[Duration::from_secs(5)]);
        assert!(bad_read.link().release_attempted());
        assert!(!bad_read.link().released());
        assert!(
            bad_read
                .error()
                .unwrap()
                .contains("synthetic read timed out")
        );
        assert!(
            bad_read
                .error()
                .unwrap()
                .contains("synthetic release failed")
        );
        let failed_read = FakeLevelDialog::open(FakeLevelLink::new(reply.clone(), Some(1), false));
        assert!(failed_read.link().released());
        assert!(failed_read.link().read_windows().is_empty());
        assert!(
            failed_read
                .error()
                .unwrap()
                .contains("synthetic write failed")
        );
        let mut failed = FakeLevelDialog::open(FakeLevelLink::new(reply.clone(), Some(2), true));
        let error = failed.preview([-6.0; 6]).unwrap_err();
        assert!(error.contains("synthetic write failed"));
        assert!(error.contains("synthetic release failed"));
        assert!(failed.link().release_attempted());
        assert!(!failed.link().released());
        assert!(failed.finish(true).is_err());
        assert_eq!(failed.link().writes().len(), 2);
        let mut failed_store =
            FakeLevelDialog::open(FakeLevelLink::new(reply.clone(), Some(2), false));
        assert!(
            failed_store
                .finish(true)
                .unwrap_err()
                .contains("synthetic write failed")
        );
        assert!(failed_store.link().released());
        assert!(failed_store.finish(true).is_err());
        assert_eq!(failed_store.link().writes().len(), 2);
        let mut release = FakeLevelDialog::open(FakeLevelLink::new(reply, None, true));
        assert!(
            release
                .finish(true)
                .unwrap_err()
                .contains("synthetic release failed")
        );
        assert!(release.link().release_attempted());
        assert!(!release.link().released());
    }

    #[test]
    fn synthetic_action_rejects_invalid_string_and_skips_unchanged_values() {
        use crate::session_log::Endpoint;
        let mut reply = dialog_frames::set_levels([0x7fffff; 6]).unwrap();
        reply[6] = 0x57;
        let mut dialog = FakeLevelDialog::open(FakeLevelLink::new(reply, None, false));
        let operation = Operation::begin(Endpoint::WorkbenchHd);
        dialog
            .apply(
                LevelAction::Set { string: 0, db: 0.0 },
                WidgetInput::Other,
                &operation,
            )
            .unwrap();
        assert!(
            dialog
                .apply(
                    LevelAction::Set {
                        string: 6,
                        db: -6.0
                    },
                    WidgetInput::Other,
                    &operation
                )
                .is_err()
        );
        assert_eq!(dialog.link().writes().len(), 1);
        dialog
            .apply(LevelAction::Cancel, WidgetInput::Other, &operation)
            .unwrap();
        assert!(dialog.link().released());
    }

    #[test]
    fn synthetic_actions_log_typed_redacted_outcomes() {
        use crate::session_log::{Endpoint, SessionLog, Severity};
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Trace);
        let operation = Operation::with_log(&log, Endpoint::WorkbenchHd);
        let mut reply = dialog_frames::set_levels([0x7fffff; 6]).unwrap();
        reply[6] = 0x57;
        let mut dialog = FakeLevelDialog::open(FakeLevelLink::new(reply, None, false));
        dialog
            .apply(
                LevelAction::Set {
                    string: 2,
                    db: -7.3,
                },
                WidgetInput::Pointer,
                &operation,
            )
            .unwrap();
        dialog
            .apply(LevelAction::Cancel, WidgetInput::Keyboard, &operation)
            .unwrap();
        drop(guard);
        let text = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        let rows: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(
            rows.iter()
                .any(|row| row["action"]["intent"] == "hd_string_level"
                    && row["action"]["string"] == 2
                    && row["disposition"] == "applied")
        );
        assert!(
            rows.iter()
                .any(|row| row["action"]["intent"] == "cancel_hd_string_levels"
                    && row["disposition"] == "applied")
        );
        assert!(!text.contains("-7.3"));
        assert!(!text.contains("F0 00"));
    }
}
