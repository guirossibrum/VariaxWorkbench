//! Gated checks for global Variax settings with verified starting evidence.

use super::{
    catalogue::{SaveEffect, SaveNotice, StepId},
    procedures::{variax_identity_check, variax_read_preset, with_variax, with_variax_progress},
    record::{Mode, sha256_hex},
    runner::{Ctx, SKIPPED},
    variax_save::{backup_folder, log_save_confirmation, require_evidence},
};
use line6_devices::{
    family::variax::{procedures, string_levels, write},
    gate::Operation,
};
use std::cell::Cell;

const STRING_LEVELS: &[Operation] = &[
    Operation::VariaxIdentity,
    Operation::VariaxRead,
    Operation::VariaxEditBufferWrite,
];

const BANK_NAME: &[Operation] = &[
    Operation::VariaxIdentity,
    Operation::VariaxRead,
    Operation::VariaxPresetSwitch,
    Operation::VariaxBankNameRead,
    Operation::VariaxStoreRestore,
];

pub(super) fn preview_levels(ctx: &mut Ctx<'_>) -> Result<(), String> {
    let root = match (ctx.data.evidence_dir.clone(), ctx.mode) {
        (Some(root), _) => root,
        (None, Mode::Practice) => {
            if ctx.data.practice_scratch.is_none() {
                ctx.data.practice_scratch =
                    Some(tempfile::tempdir().map_err(|error| error.to_string())?);
            }
            ctx.data
                .practice_scratch
                .as_ref()
                .expect("practice folder")
                .path()
                .to_owned()
        }
        (None, Mode::Real) => {
            return Err("Choose an evidence folder before previewing string levels.".into());
        }
    };
    let folder = ctx.rec.evidence_folder("variax-string-levels");
    let check_identity = variax_identity_check(ctx);
    let attempted = Cell::new(false);
    let recovered = Cell::new(false);
    let result = with_variax(ctx, STRING_LEVELS, |session, stopping| {
        string_levels::with_temporary_edit_checked(
            session,
            &root,
            &folder,
            check_identity,
            |edit| {
                let original = edit.original();
                crate::string_volume::verify_ram_backup(edit.backup_folder(), original)?;
                if stopping() {
                    return Err("Stopped before changing string levels.".into());
                }
                let mut sliders = original.workbench_levels();
                sliders[0] = if sliders[0] > 0.5 { 0.25 } else { 0.75 };
                let target = original.with_workbench_levels(sliders)?;
                attempted.set(true);
                let preview = edit.set_ram(target);
                let restore = edit.restore_ram();
                recovered.set(restore.is_ok());
                match (preview, restore) {
                    (Ok(_), Ok(())) => {}
                    (Err(error), Ok(())) | (Ok(_), Err(error)) => return Err(error),
                    (Err(error), Err(restore)) => return Err(format!("{error} {restore}")),
                }
                Ok(sha256_hex(&original.backup_bytes()))
            },
        )
    });
    let backup = root.join(&folder).join(string_levels::BACKUP_FILE);
    if backup.is_file() {
        ctx.rec.note(format!(
            "Starting RAM backup: {folder}/{}.",
            string_levels::BACKUP_FILE
        ));
    }
    if attempted.get() {
        ctx.rec.note("String-level RAM edit attempted.");
    }
    if recovered.get() {
        ctx.rec
            .note("Verified restoration of all six original RAM words.");
    }
    let checksum = result?;
    ctx.rec
        .checksums
        .push(("Starting string-level RAM".into(), checksum));
    ctx.rec
        .show("Previewed the low E string level and verified all six original RAM words.");
    Ok(())
}

pub(super) fn bank_backup_name(bank: u8) -> String {
    format!("bank-{:02}-name.syx", bank + 1)
}

pub(super) fn store_bank_name(ctx: &mut Ctx<'_>) -> Result<(), String> {
    require_evidence(ctx)?;
    let start = ctx
        .data
        .start_preset
        .ok_or("The starting preset is unknown (3.4).")?;
    let original = ctx
        .data
        .variax_library
        .iter()
        .find(|(preset, _)| *preset == start)
        .map(|(_, words)| *words)
        .ok_or("The starting preset is missing from the backup.")?;
    let saved = ctx
        .data
        .variax_bank_names
        .iter()
        .find(|(bank, _)| *bank == start.bank())
        .map(|(_, reply)| reply.clone())
        .ok_or("The starting bank name is missing from the verified 3.4 backup.")?;
    let backup_file = format!("{}/{}", backup_folder(ctx), bank_backup_name(start.bank()));
    if ctx.mode == Mode::Real {
        let root = ctx
            .data
            .evidence_dir
            .as_ref()
            .ok_or("No evidence folder.")?;
        if std::fs::read(root.join(&backup_file)).map_err(|error| error.to_string())? != saved {
            return Err(
                "The bank-name backup no longer matches step 3.4. Nothing was saved.".into(),
            );
        }
    }
    let bank = start.bank() + 1;
    let notice = SaveNotice {
        device: "Variax",
        effect: SaveEffect::OwnBankName,
        slot: bank.to_string(),
        backup_step: StepId(3, 4),
        backup_file,
        backup_sha256: sha256_hex(&saved),
        confirmation: format!("STORE VARIAX BANK {bank}"),
    };
    if log_save_confirmation(ctx, &notice).as_deref() != Some(&notice.confirmation) {
        return Err(format!("{SKIPPED}The bank name save was not confirmed."));
    }
    let check_identity = variax_identity_check(ctx);
    let sent = Cell::new(false);
    let result = with_variax(ctx, BANK_NAME, |session, stopping| {
        procedures::identify_checked(session, check_identity)?;
        if stopping() {
            return Err("Stopped before checking the bank name.".into());
        }
        write::editor_patch_block(
            session,
            true,
            |session| {
                write::store_own_editor_bank_name(session, start.bank(), &saved, stopping, || {
                    sent.set(true)
                })
            },
            |_| Ok(()),
        )
    });
    if sent.get() && result.is_err() {
        ctx.data.store_state_unknown = true;
        ctx.rec.note(
            "No second bank-name store was sent. Check the saved name against the 3.4 backup.",
        );
    }
    result?;
    ctx.rec.show(format!(
        "Saved bank {bank}'s own name and matched its original bytes on read-back."
    ));
    let returned = with_variax_progress(ctx, BANK_NAME, |session, _, progress| {
        variax_read_preset(
            session,
            start,
            &|| false,
            progress,
            "Verifying return to the starting preset",
        )
    })?;
    if !super::procedures::same_program(&original, &returned.words) {
        return Err("The starting preset differs from the verified backup after return.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::rig_check::{
        catalogue::{BANK_NAME_STORE, STRING_VOLUME_PREVIEW},
        port::PracticePort,
        practice::{Faults, SimRig},
        record::Outcome,
        run_on,
        runner::{Decision, NoReport},
        steps::RunData,
        testing::Script,
    };

    #[test]
    fn new_global_steps_verify_original_bytes_on_relay_and_standalone() {
        for standalone in [false, true] {
            let rig = SimRig::shared(Faults {
                podxt_absent: standalone,
                ..Faults::default()
            });
            let (names, levels) = {
                let rig = rig.borrow();
                (rig.variax.bank_names, rig.variax.string_levels)
            };
            let mut port = PracticePort::new(rig.clone());
            if standalone {
                port.use_windows_standalone_interface();
            }
            let (run, _) = run_on(
                &mut port,
                &mut Script::run_all(),
                &mut NoReport,
                RunData::default(),
            );
            for id in [STRING_VOLUME_PREVIEW, BANK_NAME_STORE] {
                assert!(
                    run.step(id).outcome.passed(),
                    "{id}: {:?}",
                    run.step(id).outcome
                );
            }
            let rig = rig.borrow();
            assert_eq!(rig.variax.bank_names, names);
            assert_eq!(rig.variax.bank_name_stores, 1);
            assert_eq!(rig.variax.string_levels, levels);
            assert_eq!(rig.variax.string_level_writes, 2);
            assert!(
                !rig.written
                    .iter()
                    .any(|(_, message)| { message.starts_with(&[0xf0, 0, 1, 0x0c, 7, 0, 0x56]) })
            );
        }
    }

    #[test]
    fn failed_preview_restores_ram_and_prevents_the_bank_store() {
        let rig = SimRig::shared(Faults {
            wrong_string_level_readback: true,
            ..Faults::default()
        });
        let levels = rig.borrow().variax.string_levels;
        let mut port = PracticePort::new(rig.clone());
        let (run, _) = run_on(
            &mut port,
            &mut Script::run_all(),
            &mut NoReport,
            RunData::default(),
        );
        assert!(matches!(
            run.step(STRING_VOLUME_PREVIEW).outcome,
            Outcome::Failed(_)
        ));
        assert!(
            matches!(&run.step(BANK_NAME_STORE).outcome, Outcome::SkippedNeeds(reason)
            if reason.contains("read-only"))
        );
        let rig = rig.borrow();
        assert_eq!(rig.variax.string_levels, levels);
        assert_eq!(rig.variax.string_level_writes, 2);
        assert_eq!(rig.variax.bank_name_stores, 0);
    }

    #[test]
    fn skipped_preview_blocks_the_bank_store_and_bad_readback_never_retries() {
        for skipped in [true, false] {
            let rig = SimRig::shared(Faults {
                wrong_bank_name_readback: true,
                ..Faults::default()
            });
            let mut port = PracticePort::new(rig.clone());
            let mut script = Script::run_all();
            if skipped {
                script
                    .overrides
                    .push((STRING_VOLUME_PREVIEW, Decision::Skip));
            }
            let (run, data) = run_on(&mut port, &mut script, &mut NoReport, RunData::default());
            if skipped {
                assert!(matches!(
                    run.step(BANK_NAME_STORE).outcome,
                    Outcome::SkippedNeeds(_)
                ));
                assert_eq!(rig.borrow().variax.bank_name_stores, 0);
            } else {
                assert!(matches!(
                    run.step(BANK_NAME_STORE).outcome,
                    Outcome::Failed(_)
                ));
                assert!(data.store_state_unknown);
                assert_eq!(rig.borrow().variax.bank_name_stores, 1);
            }
        }
    }
}
