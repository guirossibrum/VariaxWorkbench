//! Admission and tempo calculation shared by the live panel and the CLI.
use crate::hardware_gates::{Gate, PodxtEditorWrite, is_locked, run_if_unlocked};
use line6_devices::gate::{GatePolicy, Operation};
use std::time::Duration;

const WHOLE_TONE_SEND_APPROVED: bool = false;
const AUTOMATIC_DRAFT_REPLAY_APPROVED: bool = false;

pub const WHOLE_TONE_LOCK_REASON: &str = "The separate #222 owner run is awaiting approval.";
pub const DRAFT_REPLAY_LOCK_REASON: &str =
    "PODxt session draft replay awaits separate owner approval.";

pub fn whole_tone_admission(replay: bool) -> Result<(), &'static str> {
    if !WHOLE_TONE_SEND_APPROVED {
        Err(WHOLE_TONE_LOCK_REASON)
    } else if replay && !AUTOMATIC_DRAFT_REPLAY_APPROVED {
        Err(DRAFT_REPLAY_LOCK_REASON)
    } else {
        Ok(())
    }
}

pub fn tapped_bpm(interval: Duration) -> Option<f64> {
    let bpm = 60.0 / interval.as_secs_f64();
    (30.0..=240.0).contains(&bpm).then_some(bpm)
}

pub struct WholeToneWrite;

impl WholeToneWrite {
    pub fn run<T>(operation: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        PodxtEditorWrite::run(|| run_if_unlocked(Gate::FullBackupRead, operation))
    }
}

impl GatePolicy for WholeToneWrite {
    fn allows(&self, operation: Operation) -> bool {
        if operation == Operation::PodxtLibraryRead {
            !is_locked(Gate::FullBackupRead)
        } else {
            PodxtEditorWrite.allows(operation)
        }
    }
}
