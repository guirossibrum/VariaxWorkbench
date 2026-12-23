//! Step 5.1 (#258): save the starting preset's own bytes back to its slot.
//!
//! The verified sequence from #177 and #238 4c, through the shared library:
//! check the slot against the 3.4 backup, show the save notice and require
//! the typed confirmation, send the full program (`0x43`), wait 100 ms, send
//! one store (`0x61`), wait at most 15 s for one `0x71`, then read the slot
//! back (35 chunks) and compare it with what was sent. A save is never
//! repeated. A missing confirmation follows the silent-timeout procedure:
//! no more MIDI, the rig kept untouched for 2 minutes, then instructions.

use super::catalogue::{SaveEffect, SaveNotice, StepId};
use super::diagnostics::{self, Choice, Procedure, Prompt, Status};
use super::differences::{self, Severity};
use super::practice::{Program, flash_index, packed, preset_label, program_name};
use super::procedures::{
    VARIAX_IDENTITY, VARIAX_SELECT, program_bytes, program_progress, variax_read_preset,
    with_variax_progress,
};
use super::runner::{Ctx, NOT_APPLICABLE, Progress, SKIPPED};
use line6_devices::family::variax::{
    Preset,
    procedures::{
        self as shared_variax, SILENT_STORE_WAIT, SaveIdentity, StoreWait, VerifiedStoreError,
    },
    write,
};
use line6_devices::gate::Operation;

pub(super) const OWN_BYTES_STEP: StepId = StepId(5, 1);
pub(super) const RETRYABLE_IDENTITY_FAILURE: &str = "No complete Variax identity reply in the initial save check. No program was uploaded or stored.";

pub const VARIAX_SAVE: &[Operation] = &[
    Operation::VariaxIdentity,
    Operation::VariaxRead,
    Operation::VariaxPresetSwitch,
    Operation::VariaxStoreRestore,
];
pub const SPARE_WARNING: &str =
    "Do not save any slot in flash 40-59 until spare sector 62 is known blank (#177).";

pub fn confirmation(preset: Preset) -> String {
    format!("STORE VARIAX {}", preset_label(preset))
}

/// The slot step 5.1 saves: the starting preset, outside flash 40-59.
pub fn slot(start: Preset) -> Result<Preset, String> {
    if (40..60).contains(&flash_index(start)) {
        return Err(format!(
            "{NOT_APPLICABLE}The starting preset {} is flash slot {}. {SPARE_WARNING}",
            preset_label(start),
            flash_index(start)
        ));
    }
    Ok(start)
}

fn store_progress(progress: &dyn Fn(Progress), wait: StoreWait<'_>) {
    let text = match wait {
        StoreWait::Confirmation => "Waiting for the guitar to confirm, up to 15 s",
        StoreWait::Silent { .. } => {
            "The guitar did not confirm. Leave the rig powered and connected. Rig Check is waiting two more minutes before you check the guitar."
        }
        StoreWait::ReadBack => "Reading back the saved program",
    };
    progress(wait.limit().map_or_else(
        || Progress::action(text),
        |limit| Progress::waiting(text, limit, false),
    ));
}

fn check_save_identity(ctx: &mut Ctx<'_>) -> Result<(), String> {
    let check_identity = super::procedures::variax_identity_check(ctx);
    let identity = with_variax_progress(ctx, VARIAX_IDENTITY, |session, stopping, _| {
        shared_variax::identify_for_save_preflight(session, stopping, check_identity)
    });
    let identity = match identity {
        Err(reason)
            if reason == shared_variax::SAVE_PREFLIGHT_NO_IDENTITY
                && ctx.port.direct_usb()
                && ctx.port.variax_claimed()
                && !ctx.stopping() =>
        {
            release_failed_identity_link(ctx)?;
            return Err(RETRYABLE_IDENTITY_FAILURE.into());
        }
        result => result?,
    };
    if identity == SaveIdentity::Verified {
        return Ok(());
    }
    const DAMAGED: &str =
        "The second Variax identity request received only an orphan F7 after initial silence.";
    ctx.rec.note(DAMAGED);
    if !ctx.port.direct_usb() || !ctx.port.variax_claimed() || ctx.stopping() {
        return Err(DAMAGED.into());
    }
    let cleanup = super::port::checked_variax_release(ctx.port)?;
    if ctx.port.variax_claimed() || ctx.port.direct_usb_release_failed() {
        return Err("The Variax USB interface could not be verified released.".into());
    }
    for line in cleanup {
        ctx.rec.note(line);
    }
    let check_identity = super::procedures::variax_identity_check(ctx);
    let retry = with_variax_progress(ctx, VARIAX_IDENTITY, |session, stopping, _| {
        shared_variax::identify_after_save_preflight_reopen(session, stopping, check_identity)
    });
    diagnostics::result(Procedure::SaveReopen, &retry);
    if retry
        .as_ref()
        .is_err_and(|error| error == shared_variax::SAVE_PREFLIGHT_REOPEN_EXHAUSTED)
    {
        release_failed_identity_link(ctx)?;
    }
    retry
}

fn release_failed_identity_link(ctx: &mut Ctx<'_>) -> Result<(), String> {
    for line in super::port::checked_variax_release(ctx.port)? {
        ctx.rec.note(line);
    }
    if ctx.port.variax_claimed() || ctx.port.direct_usb_release_failed() {
        return Err("Variax USB release could not be verified after the identity check.".into());
    }
    ctx.rec
        .show("No program was uploaded or stored. Check the VDI cable before trying again.");
    Ok(())
}

pub fn save_own_bytes(ctx: &mut Ctx<'_>) -> Result<(), String> {
    require_evidence(ctx)?;
    let start = ctx
        .data
        .start_preset
        .ok_or("The starting preset is unknown (3.4).")?;
    let preset = slot(start)?;
    let backup: Program = ctx
        .data
        .variax_library
        .iter()
        .find(|(p, _)| *p == preset)
        .map(|(_, w)| *w)
        .ok_or("The slot is not in the 3.4 backup.")?;
    let bytes = packed(&backup);
    if shared_variax::expected_stored_image(&bytes) != bytes {
        return Err(format!(
            "{NOT_APPLICABLE}{} would change when stamped by the firmware. Its original bytes cannot be preserved by this save test.",
            preset_label(preset)
        ));
    }
    let backup_hash = super::record::sha256_hex(&program_bytes(&backup));
    // Pre-check: the slot still holds what the backup says.
    let identity = check_save_identity(ctx);
    diagnostics::result(Procedure::SavePreflight, &identity);
    identity?;
    let before = with_variax_progress(ctx, VARIAX_SELECT, |session, stopping, progress| {
        variax_read_preset(
            session,
            preset,
            stopping,
            progress,
            "Checking the save target",
        )
    })?;
    if !differences::program(
        ctx.rec,
        "Variax store preflight",
        &backup,
        &before.words,
        Severity::Stop,
        true,
    ) {
        return Err(format!(
            "{} no longer matches the 3.4 backup. Nothing was saved.",
            preset_label(preset)
        ));
    }
    ctx.rec.note(format!(
        "Pre-check: {} matches the 3.4 backup (SHA-256 {}).",
        preset_label(preset),
        &backup_hash[..16]
    ));
    let notice = SaveNotice {
        device: "Variax",
        effect: SaveEffect::OwnBytes,
        slot: format!(
            "{} (flash slot {})",
            preset_label(preset),
            flash_index(preset)
        ),
        backup_step: StepId(3, 4),
        backup_file: format!(
            "{}/{:02}-{}.bin",
            backup_folder(ctx),
            flash_index(preset),
            super::evidence::file_name(&preset_label(preset))
        ),
        backup_sha256: backup_hash.clone(),
        confirmation: confirmation(preset),
    };
    match log_save_confirmation(ctx, &notice) {
        Some(typed) if typed == notice.confirmation => {
            ctx.rec
                .answers
                .push((format!("Type {} to save", notice.confirmation), typed));
        }
        Some(typed) => {
            ctx.rec
                .answers
                .push((format!("Type {} to save", notice.confirmation), typed));
            return Err(format!(
                "{SKIPPED}The typed confirmation did not match. Nothing was saved."
            ));
        }
        None => return Err(format!("{SKIPPED}You skipped the save. Nothing was saved.")),
    }
    let name = program_name(&backup);
    let program = write::Program::new(&name, &bytes)?;
    // Recheck after the typed notice. The one reclaim budget belongs only to
    // the earlier read-only preflight.
    let check_identity = super::procedures::variax_identity_check(ctx);
    with_variax_progress(ctx, VARIAX_IDENTITY, |session, stopping, _| {
        match shared_variax::identify_for_save_preflight(session, stopping, check_identity)? {
            SaveIdentity::Verified => Ok(()),
            SaveIdentity::SilenceThenOrphan => {
                Err("Could not verify Variax identity after the save confirmation.".into())
            }
        }
    })?;
    if ctx.stopping() {
        return Err("Stopped before uploading the Variax program.".into());
    }
    ctx.record_possible_save_send()?;
    let mut unknown = false;
    let acknowledged = with_variax_progress(ctx, VARIAX_SAVE, |session, stopping, progress| {
        let timeout_notice = format!(
            "No 0x71. Keeping the rig untouched for {} s; no more MIDI is sent. {SPARE_WARNING}",
            SILENT_STORE_WAIT.as_secs()
        );
        progress(Progress::action(format!(
            "Sending {} to the guitar",
            preset_label(preset)
        )));
        let result = shared_variax::store_once_observing(
            session,
            preset,
            &program,
            stopping,
            &timeout_notice,
            |wait| store_progress(progress, wait),
        );
        match result {
            Ok(()) => {
                diagnostics::fact(Procedure::SaveCommit, Status::Passed);
                Ok(true)
            }
            Err(VerifiedStoreError::SilentTimeout) => {
                diagnostics::fact(Procedure::SaveCommit, Status::TimedOut);
                unknown = true;
                Ok(false)
            }
            Err(VerifiedStoreError::BeforeCommit(error)) => Err(error),
            Err(error) => {
                diagnostics::fact(Procedure::SaveCommit, Status::Failed);
                unknown = true;
                Err(error.to_string())
            }
        }
    });
    ctx.data.store_state_unknown |= unknown;
    let acknowledged = acknowledged?;
    ctx.rec
        .note("The store command (0x61) was sent once. It is never repeated.");
    if !acknowledged {
        ctx.op.instruct(
            ctx.rec.id,
            "Keep the rig powered and untouched. Rig Check waited 2 minutes.",
            "Nothing: no more messages are sent.",
        );
        return Err(format!(
            "Timed out waiting for the Variax store reply. Slot state is unknown. Check whether the guitar responds to a preset change. If it responds, run Rig Check again and compare a new 3.4 backup with this one (evidence folder). If it does not respond, report before powering off. {SPARE_WARNING}"
        ));
    }
    ctx.rec.note("Received the store confirmation (0x71).");
    // Verification is not interrupted by Stop once the store was sent.
    let after = with_variax_progress(ctx, VARIAX_SAVE, |session, _, progress| {
        variax_read_preset(
            session,
            preset,
            &|| false,
            progress,
            "Verifying the saved program",
        )
    })?;
    let after_hash = ctx.rec.checksum(
        "Variax slot after save (read back)",
        &program_bytes(&after.words),
    );
    if !differences::program(
        ctx.rec,
        "Variax stored read-back",
        &backup,
        &after.words,
        Severity::Stop,
        true,
    ) {
        return Err(format!(
            "The read-back of {} differs from the bytes that were saved. Keep the evidence folder.",
            preset_label(preset)
        ));
    }
    ctx.rec.note(format!(
        "Read-back: all 1,092 words match the saved program and the 3.4 backup (SHA-256 {}). The guitar plays {} again.",
        &after_hash[..16],
        preset_label(preset)
    ));
    ctx.rec.result.push(format!(
        "Saved and verified {}. The read-back matches the backup.",
        preset_label(preset)
    ));
    Ok(())
}

pub fn edit_and_restore(ctx: &mut Ctx<'_>) -> Result<(), String> {
    require_evidence(ctx)?;
    use super::variax_live::{AuditionEdit, edit_images};
    let start = slot(
        ctx.data
            .start_preset
            .ok_or("The starting preset is unknown.")?,
    )?;
    let backup = saved_program(ctx, start)?;
    let (edited, _) = edit_images(ctx, &backup, AuditionEdit::Trim)?;
    preflight(ctx, start, &backup)?;
    confirm_batch(
        ctx,
        &[(start, backup)],
        "EDIT AND RESTORE VARIAX",
        SaveEffect::TemporaryTrimThenRestore,
    )?;
    let name = program_name(&backup);
    save_image(ctx, start, &name, &edited, true)?;
    ctx.rec.show(format!(
        "Saved and verified the changed output trim for {}.",
        preset_label(start)
    ));
    // Once the temporary store is verified, finish the approved restoration
    // even if Stop was pressed during its acknowledged transaction.
    save_image(ctx, start, &name, &packed(&backup), false)?;
    ctx.rec.show(format!(
        "Back on {} with the original backup verified.",
        preset_label(start)
    ));
    Ok(())
}

pub fn sync_own_bytes(ctx: &mut Ctx<'_>) -> Result<(), String> {
    require_evidence(ctx)?;
    let start = slot(
        ctx.data
            .start_preset
            .ok_or("The starting preset is unknown.")?,
    )?;
    let other = slot(super::variax_reads::other_preset(start))?;
    let original = saved_program(ctx, start)?;
    let targets = [(start, original), (other, saved_program(ctx, other)?)];
    confirm_batch(ctx, &targets, "SYNC VARIAX", SaveEffect::OwnBytes)?;
    let result = (|| {
        for (index, (preset, words)) in targets.into_iter().enumerate() {
            ctx.op.progress(Progress::counted(
                format!("Checking and saving {}", preset_label(preset)),
                index,
                targets.len(),
                "slots",
            ));
            preflight(ctx, preset, &words)?;
            save_image(ctx, preset, &program_name(&words), &packed(&words), true)?;
            ctx.rec
                .show(format!("Synced and verified {}.", preset_label(preset)));
        }
        Ok::<(), String>(())
    })();
    if ctx.data.store_state_unknown {
        diagnostics::result(Procedure::Sync, &result);
        return result;
    }
    if result.is_ok() {
        ctx.op.progress(Progress::counted(
            format!("Returning to {}", preset_label(start)),
            targets.len(),
            targets.len(),
            "slots",
        ));
    }
    let returned = with_variax_progress(ctx, VARIAX_SAVE, |session, _, progress| {
        variax_read_preset(
            session,
            start,
            &|| false,
            progress,
            "Verifying the return to your starting preset",
        )
    })
    .and_then(|actual| {
        if differences::program(
            ctx.rec,
            "Variax Sync return",
            &original,
            &actual.words,
            Severity::Stop,
            false,
        ) {
            Ok(())
        } else {
            Err("The starting slot differs from its verified backup.".into())
        }
    });
    diagnostics::result(Procedure::Sync, &result);
    diagnostics::result(Procedure::Restore, &returned);
    match (result, returned) {
        (Ok(()), Ok(())) => {
            ctx.rec
                .show(format!("Back on {}, verified.", preset_label(start)));
            Ok(())
        }
        (Err(error), Ok(())) => Err(format!("{error} The starting preset was restored.")),
        (Ok(()), Err(error)) => Err(format!("Could not verify the return: {error}")),
        (Err(error), Err(restore)) => Err(format!("{error} Return also failed: {restore}")),
    }
}

pub(super) fn require_evidence(ctx: &Ctx<'_>) -> Result<(), String> {
    if ctx.mode == super::record::Mode::Real {
        let root = ctx
            .data
            .evidence_dir
            .as_ref()
            .ok_or("The raw evidence folder is missing. No store is offered.")?;
        line6_devices::backup::verify_manifest(&root.join(backup_folder(ctx)))?;
    }
    Ok(())
}

pub(super) fn backup_folder<'ctx>(ctx: &'ctx Ctx<'_>) -> &'ctx str {
    ctx.data
        .variax_backup_folder
        .as_deref()
        .unwrap_or("variax-library")
}

fn saved_program(ctx: &Ctx<'_>, preset: Preset) -> Result<Program, String> {
    let words = ctx
        .data
        .variax_library
        .iter()
        .find(|(p, _)| *p == preset)
        .map(|(_, words)| *words)
        .ok_or("The preset is missing from the 3.4 backup.")?;
    let bytes = packed(&words);
    if shared_variax::expected_stored_image(&bytes) != bytes {
        return Err(format!(
            "{NOT_APPLICABLE}The backup for {} would change when stamped by the firmware. Nothing was saved.",
            preset_label(preset)
        ));
    }
    Ok(words)
}

fn preflight(ctx: &mut Ctx<'_>, preset: Preset, expected: &Program) -> Result<(), String> {
    let check_identity = super::procedures::variax_identity_check(ctx);
    let actual = with_variax_progress(ctx, VARIAX_SAVE, |session, stopping, progress| {
        shared_variax::identify_checked(session, check_identity)?;
        variax_read_preset(
            session,
            preset,
            stopping,
            progress,
            "Checking the saved slot against the backup",
        )
    })?;
    if differences::program(
        ctx.rec,
        "Stored slot before save",
        expected,
        &actual.words,
        Severity::Stop,
        false,
    ) {
        Ok(())
    } else {
        Err("The stored slot differs from its backup. Nothing was saved.".into())
    }
}

pub(super) fn log_save_confirmation(ctx: &mut Ctx<'_>, notice: &SaveNotice) -> Option<String> {
    let answer = ctx.op.confirm_save(notice);
    let choice = match &answer {
        Some(text) if text == &notice.confirmation => Choice::Accept,
        Some(_) => Choice::Mismatch,
        None => Choice::Skip,
    };
    diagnostics::operator_decision(ctx.op, Prompt::Save, choice);
    answer
}

fn confirm_batch(
    ctx: &mut Ctx<'_>,
    targets: &[(Preset, Program)],
    action: &str,
    effect: SaveEffect,
) -> Result<(), String> {
    let label = targets
        .iter()
        .map(|(preset, _)| preset_label(*preset))
        .collect::<Vec<_>>()
        .join(" and ");
    let backup = targets
        .iter()
        .flat_map(|(_, words)| packed(words))
        .collect::<Vec<_>>();
    let notice = SaveNotice {
        device: "Variax",
        effect,
        slot: label.clone(),
        backup_step: StepId(3, 4),
        backup_file: format!("{} backup for these slots", backup_folder(ctx)),
        backup_sha256: super::record::sha256_hex(&backup),
        confirmation: format!("{action} {label}"),
    };
    let answer = log_save_confirmation(ctx, &notice)
        .ok_or_else(|| format!("{SKIPPED}You skipped the save."))?;
    ctx.rec.answers.push((
        format!("Type {} to save", notice.confirmation),
        answer.clone(),
    ));
    if answer != notice.confirmation {
        return Err(format!(
            "{SKIPPED}The typed confirmation did not match. Nothing was saved."
        ));
    }
    Ok(())
}

fn save_image(
    ctx: &mut Ctx<'_>,
    target: Preset,
    name: &str,
    bytes: &shared_variax::Image,
    allow_stop: bool,
) -> Result<(), String> {
    let warning = shared_variax::spare_warning(target);
    let program = write::Program::new(name, bytes)?;
    let mut stored = [0; super::practice::PROGRAM_WORDS];
    let mut replies = 0;
    let check_identity = super::procedures::variax_identity_check(ctx);
    let outcome = with_variax_progress(ctx, VARIAX_SAVE, |session, stopping, progress| {
        shared_variax::identify_checked(session, check_identity)?;
        progress(Progress::action(format!(
            "Sending {} to the guitar",
            preset_label(target)
        )));
        let action = format!("Verifying saved {}", preset_label(target));
        let mut advance = None;
        Ok(shared_variax::store_and_reload_observing(
            session,
            target,
            &program,
            || allow_stop && stopping(),
            |wait| store_progress(progress, wait),
            |reply| {
                let start = usize::from(reply.span.start());
                stored[start..start + reply.words.len()].copy_from_slice(&reply.words);
                replies += 1;
                advance.get_or_insert_with(|| program_progress(progress, &action))();
                Ok(())
            },
        ))
    })?;
    if replies == shared_variax::CHUNK_COUNT {
        let expected =
            super::procedures::unpack_program(&shared_variax::expected_stored_image(bytes));
        differences::program(
            ctx.rec,
            "Variax stored image",
            &expected,
            &stored,
            Severity::Stop,
            false,
        );
    }
    match outcome {
        Ok(()) => {
            ctx.rec.checksum(
                format!("Stored {}", preset_label(target)),
                &shared_variax::expected_stored_image(bytes),
            );
            Ok(())
        }
        Err(VerifiedStoreError::BeforeCommit(error)) => Err(error),
        Err(error) => {
            ctx.data.store_state_unknown = true;
            Err(format!("{error} {warning}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig_check::practice::{Faults, SimRig};
    use crate::rig_check::record::{Outcome, SavePhase};
    use crate::rig_check::run_practice;
    use crate::rig_check::runner::NoReport;
    use crate::rig_check::steps::RunData;
    use crate::rig_check::testing::{SaveTyping, Script};

    const STEP: StepId = StepId(5, 1);

    #[test]
    fn real_save_paths_refuse_without_g5_evidence_before_sending() {
        use crate::rig_check::{
            port::PracticePort,
            record::{Mode, StepRecord},
        };
        use std::{cell::RefCell, rc::Rc};

        let rig = Rc::new(RefCell::new(SimRig::new(Faults::default())));
        let mut port = PracticePort::new(Rc::clone(&rig));
        let mut person = Script::run_all();
        let mut data = RunData::default();
        for (id, save) in [
            (
                StepId(5, 1),
                save_own_bytes as fn(&mut Ctx<'_>) -> Result<(), String>,
            ),
            (StepId(5, 3), edit_and_restore),
            (StepId(5, 4), sync_own_bytes),
        ] {
            let mut record = StepRecord::new(id);
            let mut ctx = Ctx {
                mode: Mode::Real,
                port: &mut port,
                op: &mut person,
                data: &mut data,
                rec: &mut record,
                save_checkpoint: None,
            };
            assert_eq!(
                save(&mut ctx).unwrap_err(),
                "The raw evidence folder is missing. No store is offered."
            );
            assert!(record.messages.is_empty());
        }
        assert!(person.saves.is_empty());
        assert_eq!(rig.borrow().variax.stores, 0);
    }

    #[test]
    fn the_own_bytes_are_saved_once_and_read_back() {
        let mut person = Script::run_all();
        let (run, _, rig) = run_practice(
            Faults::default(),
            &mut person,
            &mut NoReport,
            RunData::default(),
        );
        let step = run.step(STEP);
        assert!(step.outcome.passed(), "{step:?}");
        assert!(
            person
                .saves
                .iter()
                .any(|n| n.contains("Spank 1 (flash slot 14)") && n.contains("3.4"))
        );
        let rig = rig.borrow();
        assert_eq!(rig.variax.stores, 5);
        assert_eq!(
            rig.variax.stored,
            SimRig::new(Faults::default()).variax.stored
        );
        let stores = step
            .messages
            .iter()
            .filter(|l| l.contains("OUT f0 00 01 0c 07 00 61"))
            .count();
        assert_eq!(stores, 1);
    }

    #[test]
    fn the_trim_notice_describes_the_change_and_confirmed_restore() {
        let id = StepId(5, 3);
        for typing in [SaveTyping::Exact, SaveTyping::Wrong, SaveTyping::Skip] {
            let mut person = Script::run_all();
            person.save_overrides.push((id, typing));
            let (run, _, rig) = run_practice(
                Faults::default(),
                &mut person,
                &mut NoReport,
                RunData::default(),
            );
            let notice = person
                .saves
                .iter()
                .find(|notice| notice.contains("EDIT AND RESTORE VARIAX Spank 1"))
                .expect("5.3 must ask for the exact confirmation");
            assert!(notice.contains("temporarily changes the saved output level in slot Spank 1"));
            assert!(notice.contains("restores the original program from the backup"));
            assert!(notice.contains("backup taken in step 3.4"));
            assert!(!notice.contains("with the bytes it already holds"));

            let step = run.step(id);
            let stores = step
                .messages
                .iter()
                .filter(|line| line.contains("OUT f0 00 01 0c 07 00 61"))
                .count();
            if typing == SaveTyping::Exact {
                assert!(step.outcome.passed(), "{step:?}");
                assert_eq!(stores, 2);
                assert!(
                    step.result
                        .iter()
                        .any(|line| line.contains("verified the changed output trim"))
                );
                assert!(
                    step.result
                        .iter()
                        .any(|line| line.contains("original backup verified"))
                );
            } else {
                assert_eq!(step.outcome, Outcome::SkippedByPerson);
                assert_eq!(stores, 0);
            }
            assert_eq!(
                rig.borrow().variax.stored,
                SimRig::new(Faults::default()).variax.stored
            );
        }
    }

    #[test]
    fn a_silent_store_is_never_repeated_and_waits_two_minutes() {
        let mut person = Script::run_all();
        let faults = Faults {
            silent_variax_store: true,
            ..Faults::default()
        };
        let (run, _, rig) = run_practice(faults, &mut person, &mut NoReport, RunData::default());
        let step = run.step(STEP);
        assert_eq!(step.save_phase, Some(SavePhase::SendPossible));
        match &step.outcome {
            Outcome::Failed(reason) => assert!(reason.contains("Slot state is unknown")),
            other => panic!("{other:?}"),
        }
        assert!(
            step.messages
                .iter()
                .any(|l| l.contains("Keeping the rig untouched for 120 s"))
        );
        assert_eq!(rig.borrow().variax.stores, 1, "sent once, never repeated");
        assert!(rig.borrow().clock >= SILENT_STORE_WAIT);
    }

    #[test]
    fn a_wrong_or_missing_confirmation_saves_nothing() {
        for typing in [SaveTyping::Wrong, SaveTyping::Skip] {
            let mut person = Script::run_all();
            person.save_typing = typing;
            let (run, _, rig) = run_practice(
                Faults::default(),
                &mut person,
                &mut NoReport,
                RunData::default(),
            );
            assert_eq!(run.step(STEP).outcome, Outcome::SkippedByPerson);
            assert_eq!(run.step(STEP).save_phase, Some(SavePhase::PreSend));
            assert_eq!(rig.borrow().variax.stores, 0);
        }
    }

    #[test]
    fn slots_in_flash_40_to_59_are_refused() {
        let reso = Preset::new(10, 4).unwrap();
        assert_eq!(flash_index(reso), 50);
        assert!(slot(reso).unwrap_err().contains("spare sector 62"));
        assert!(slot(Preset::new(2, 0).unwrap()).is_ok());
    }
}
