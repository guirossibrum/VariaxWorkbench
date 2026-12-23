//! Owner-controlled per-step availability for real devices.
//! Switch reason: Rig Check device and guided steps were released on 2026-11-25 (#267).
//!
//! The owner released device and guided steps in #267. Under #449, community
//! members with supported equipment may use the test cards with the project's
//! disclaimer. Audio remains unavailable. Each step also requires open gates
//! and the person's Run choice; saves require every applicable earlier step to
//! pass and a separate typed confirmation. Practice uses simulated devices.

use super::catalogue::{self, StepId};
use crate::hardware_gates::{self, Gate};

// Switch path: Rig Check 1.1 — Find the rig on USB
pub const APPROVED_STEP_1_1: bool = true;
// Switch path: Rig Check 1.2 — Open and give back the guitar interface
pub const APPROVED_STEP_1_2: bool = true;
// Switch path: Rig Check 2.1 — PODxt Live identity and firmware
pub const APPROVED_STEP_2_1: bool = true;
// Switch path: Rig Check 2.2 — PODxt Live current tone
pub const APPROVED_STEP_2_2: bool = true;
// Switch path: Rig Check 2.3 — PODxt Live one stored channel
pub const APPROVED_STEP_2_3: bool = true;
// Switch path: Rig Check 2.5 — PODxt Live full library backup
pub const APPROVED_STEP_2_5: bool = true;
// Switch path: Rig Check 2.6 — PODxt Live editor Get, packs and globals
pub const APPROVED_STEP_2_6: bool = true;
// Switch path: Rig Check 2.7 — PODxt Live compatibility check for other firmware versions
// Rig Check compares the PODxt Live identity already read in step 2.1 (#277).
pub const APPROVED_PODXT_EVIDENCE: bool = true;
// Switch path: Rig Check 3.1 — Variax identity, model and firmware
pub const APPROVED_STEP_3_1: bool = true;
// Switch path: Rig Check 3.2 — Variax current settings
pub const APPROVED_STEP_3_2: bool = true;
// Switch path: Rig Check 3.3 — Variax full current program (35 reads)
pub const APPROVED_STEP_3_3: bool = true;
// Switch path: Rig Check 3.4 — Variax all 60 presets (backup), and back
pub const APPROVED_STEP_3_4: bool = true;
// Switch path: Rig Check 3.5 — Editor: Read unmodified from device
pub const APPROVED_STEP_3_5: bool = true;
// Switch path: Rig Check 3.7 — Variax compatibility check for other firmware versions
pub const APPROVED_VARIAX_EVIDENCE: bool = true;
// Switch path: Rig Check 4.1 — PODxt Live: change one control, read back, undo
pub const APPROVED_STEP_4_1: bool = true;
// Switch path: Rig Check 4.2 — Variax: send the current preset's own bytes to the working buffer
pub const APPROVED_STEP_4_2: bool = true;
// Switch path: Rig Check 4.3 — Variax: listen to a test model, then return
pub const APPROVED_STEP_4_3: bool = true;
// Switch path: Rig Check 4.4 — Variax: change output trim and return
pub const APPROVED_STEP_4_4: bool = true;
// Switch path: Rig Check 4.5 — Variax: change alternate tuning and return
pub const APPROVED_STEP_4_5: bool = true;
// Switch path: Rig Check 4.6 — PODxt Live: send the playing tone's own bytes
pub const APPROVED_STEP_4_6: bool = true;
// Switch path: Rig Check 4.7 — PODxt Live: recall another channel and return
pub const APPROVED_STEP_4_7: bool = true;
// Switch path: Rig Check 4.8 — PODxt Live: tuner on, read, then off
pub const APPROVED_STEP_4_8: bool = true;
// Switch path: Rig Check 4.9 — Variax: preview and restore String Volume
// Switch reason: the new String Volume check awaits owner approval (#684).
pub const APPROVED_STEP_4_9: bool = false;
// Switch path: Rig Check 5.1 — Variax: save a preset's own bytes back to its slot
pub const APPROVED_STEP_5_1: bool = true;
// Switch path: Rig Check 5.2 — PODxt Live: save a channel's own bytes back to it
pub const APPROVED_STEP_5_2: bool = true;
// Switch path: Rig Check 5.3 — Variax: save a temporary output trim and restore it
pub const APPROVED_STEP_5_3: bool = true;
// Switch path: Rig Check 5.4 — Variax: Sync two presets' own bytes
pub const APPROVED_STEP_5_4: bool = true;
// Switch path: Rig Check 5.5 — Variax: save the bank's own name
// Switch reason: the new bank-name store check awaits owner approval (#684).
pub const APPROVED_STEP_5_5: bool = false;
// Switch path: Rig Check 6.1 — VDI cable unplug and replug noticed
pub const APPROVED_STEP_6_1: bool = true;
// Switch path: Rig Check 6.2 — Rig back to its starting state and connections released
pub const APPROVED_STEP_6_2: bool = true;
// Switch path: Rig Check 7.1 — Turn the Variax selector to a named preset
pub const APPROVED_STEP_7_1: bool = true;
// Switch path: Rig Check 7.2 — Sweep the Variax volume and tone knobs
pub const APPROVED_STEP_7_2: bool = true;
// Switch path: Rig Check 7.3 — Switch the PODxt Live to a named channel
pub const APPROVED_STEP_7_3: bool = true;
// Switch path: Rig Check 7.4 — Move the PODxt Live pedal
pub const APPROVED_STEP_7_4: bool = true;
// Switch path: Rig Check 7.5 — Sweep the six PODxt Live tone knobs
pub const APPROVED_STEP_7_5: bool = true;
// Switch path: Rig Check 8.2 — Play a test tone
// Audio stays closed because it is outside this version of Rig Check.
pub const APPROVED_STEP_8_2: bool = false;
// Switch path: Rig Check 8.3 — Record 10 seconds while you strum
// Audio stays closed because it is outside this version of Rig Check.
pub const APPROVED_STEP_8_3: bool = false;
// Switch path: Rig Check 8.4 — Measure latency
// Audio stays closed because it is outside this version of Rig Check.
pub const APPROVED_STEP_8_4: bool = false;
// Switch path: Rig Check 8.5 — Record each test model
// Audio stays closed because it is outside this version of Rig Check.
pub const APPROVED_STEP_8_5: bool = false;
// Switch path: Opening any audio stream
/// Opening any audio stream needs the owner's separate approval (AGENTS.md).
pub const AUDIO_STREAMS_APPROVED: bool = false;

// Switch path: Rig Check Variax 500/700 device steps
/// Closed pending owner authorization for real runs (#682).
pub const VARIAX_500_RIG_CHECK_LOCKED: bool = true;

pub const NOT_AUTHORIZED: &str = "not yet authorized by the owner (#267)";

/// The owner's approval for one step. Computer steps need none.
pub const fn approved(id: StepId) -> bool {
    match (id.0, id.1) {
        (1, 1) => APPROVED_STEP_1_1,
        (1, 2) => APPROVED_STEP_1_2,
        (2, 1) => APPROVED_STEP_2_1,
        (2, 2) => APPROVED_STEP_2_2,
        (2, 3) => APPROVED_STEP_2_3,
        (2, 5) => APPROVED_STEP_2_5,
        (2, 6) => APPROVED_STEP_2_6,
        (2, 7) => APPROVED_PODXT_EVIDENCE,
        (3, 1) => APPROVED_STEP_3_1,
        (3, 2) => APPROVED_STEP_3_2,
        (3, 3) => APPROVED_STEP_3_3,
        (3, 4) => APPROVED_STEP_3_4,
        (3, 5) => APPROVED_STEP_3_5,
        (3, 7) => APPROVED_VARIAX_EVIDENCE,
        (4, 1) => APPROVED_STEP_4_1,
        (4, 2) => APPROVED_STEP_4_2,
        (4, 3) => APPROVED_STEP_4_3,
        (4, 4) => APPROVED_STEP_4_4,
        (4, 5) => APPROVED_STEP_4_5,
        (4, 6) => APPROVED_STEP_4_6,
        (4, 7) => APPROVED_STEP_4_7,
        (4, 8) => APPROVED_STEP_4_8,
        (4, 9) => APPROVED_STEP_4_9,
        (5, 1) => APPROVED_STEP_5_1,
        (5, 2) => APPROVED_STEP_5_2,
        (5, 3) => APPROVED_STEP_5_3,
        (5, 4) => APPROVED_STEP_5_4,
        (5, 5) => APPROVED_STEP_5_5,
        (6, 1) => APPROVED_STEP_6_1,
        (6, 2) => APPROVED_STEP_6_2,
        (7, 1) => APPROVED_STEP_7_1,
        (7, 2) => APPROVED_STEP_7_2,
        (7, 3) => APPROVED_STEP_7_3,
        (7, 4) => APPROVED_STEP_7_4,
        (7, 5) => APPROVED_STEP_7_5,
        (8, 2) => APPROVED_STEP_8_2 && AUDIO_STREAMS_APPROVED,
        (8, 3) => APPROVED_STEP_8_3 && AUDIO_STREAMS_APPROVED,
        (8, 4) => APPROVED_STEP_8_4 && AUDIO_STREAMS_APPROVED,
        (8, 5) => APPROVED_STEP_8_5 && AUDIO_STREAMS_APPROVED,
        _ => false,
    }
}

/// Whether a step can run in real mode. Device steps require their
/// approval and every gate they name. The offline PODxt comparison also
/// has its own approval, separate from the library's addressed read.
pub fn real_device_check(id: StepId) -> Result<(), String> {
    device_check(id, super::port::device_notice())
}

fn device_check(id: StepId, offline_notice: Option<&str>) -> Result<(), String> {
    let Some(step) = catalogue::step(id) else {
        return Err(format!("Step {id} is not in the catalogue."));
    };
    if id == catalogue::PODXT_COMPATIBILITY && !approved(id) {
        return Err(format!("Step {id} is {NOT_AUTHORIZED}."));
    }
    if !step.needs_device_approval() {
        return Ok(());
    }
    if let Some(notice) = offline_notice {
        return Err(notice.into());
    }
    if !approved(id) {
        return Err(format!(
            "Step {id} is {NOT_AUTHORIZED}. Nothing was sent to any device."
        ));
    }
    if id == catalogue::VARIAX_EVIDENCE
        && !line6_devices::family::variax::firmware_read::APPROVED_FIRMWARE_READ
    {
        return Err(
            "The device crate's Variax firmware compatibility read is closed. Nothing was sent."
                .into(),
        );
    }
    check_gates(id, step.gates)
}

fn check_gates(id: StepId, gates: &[Gate]) -> Result<(), String> {
    for gate in gates {
        hardware_gates::run_if_unlocked(*gate, || Ok(()))
            .map_err(|error| format!("Step {id}: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig_check::catalogue::{Kind, STEPS};

    #[test]
    fn device_and_guided_steps_are_released() {
        for step in STEPS
            .iter()
            .filter(|step| matches!(step.kind, Kind::Device | Kind::Guided))
        {
            let new_closed = matches!(
                step.id,
                catalogue::STRING_VOLUME_PREVIEW | catalogue::BANK_NAME_STORE
            );
            assert_eq!(approved(step.id), !new_closed, "{}", step.id);
            let result = real_device_check(step.id);
            if let Some(notice) = crate::offline_device_notice() {
                assert_eq!(result, Err(notice.into()));
            } else if new_closed {
                assert!(result.unwrap_err().contains(NOT_AUTHORIZED), "{}", step.id);
            } else {
                assert!(result.is_ok(), "{}", step.id);
            }
        }
    }

    #[test]
    fn the_offline_podxt_comparison_has_its_own_enabled_approval() {
        let id = catalogue::PODXT_COMPATIBILITY;
        assert!(approved(id));
        assert!(!catalogue::step(id).unwrap().needs_device_approval());
        assert!(real_device_check(id).is_ok());
    }

    #[test]
    fn connected_build_uses_the_same_approvals_for_the_entire_catalogue() {
        for step in STEPS {
            let admitted = !step.needs_device_approval() || approved(step.id);
            assert_eq!(device_check(step.id, None).is_ok(), admitted, "{}", step.id);
        }
    }

    #[test]
    fn audio_streams_and_audio_steps_are_refused() {
        for step in STEPS.iter().filter(|step| step.kind == Kind::Audio) {
            assert!(!approved(step.id), "{}", step.id);
            let error = real_device_check(step.id).unwrap_err();
            if let Some(notice) = crate::offline_device_notice() {
                assert_eq!(error, notice);
            } else {
                assert!(error.contains("not yet authorized by the owner (#267)"));
                assert!(error.contains("Nothing was sent"));
            }
        }
    }
}
