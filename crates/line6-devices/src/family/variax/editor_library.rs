//! Workbench 1.75 librarian exchanges. Device Check's verified backup
//! and return procedure lives in the backup module.

use super::{
    BANK_REPLY_WINDOW, BANKS, BankName, PRESETS_PER_BANK, Preset, VariaxRequest,
    backup::LoadedVariax,
    is_bank_name_reply, procedures, select_preset, with_bridged_read_session_reporting_cleanup,
    write::{Program, editor_library_dsp, editor_play_buffer},
};
use crate::session::{Link, Session, Wait};
use std::cell::Cell;

#[derive(Clone, Copy)]
pub enum Task<'a> {
    Refresh {
        name: &'a str,
        working: &'a Program<'a>,
    },
    SaveBackupBundle,
}

/// The patch manager tracks a synchronized position separately from
/// the working model. An unsynchronized entry plays the working model.
#[derive(Clone, Copy)]
pub enum Playback<'a> {
    Stored(Preset),
    Working(&'a Program<'a>),
}

impl Playback<'_> {
    pub fn send<L: Link>(self, session: &mut Session<L>) -> Result<(), String> {
        match self {
            Self::Stored(position) => select_preset(session, position),
            Self::Working(program) => editor_play_buffer(session, program),
        }
    }
}

fn request_bank_name<L: Link>(session: &mut Session<L>) -> Result<Option<BankName>, String> {
    session.send_chunked_sysex(
        VariaxRequest::BankName,
        super::BRIDGE_CHUNK,
        Some(super::HEADER.len() + 1),
        || Ok(()),
    )?;
    loop {
        match session.wait_for(BANK_REPLY_WINDOW, |_| true, false)? {
            Wait::Found(reply) if is_bank_name_reply(&reply) => {
                return BankName::from_reply(reply).map(Some);
            }
            Wait::Found(_) => {}
            _ => return Ok(None),
        }
    }
}

fn request_bundle<L: Link>(
    session: &mut Session<L>,
    task: Task<'_>,
    stopping: &impl Fn() -> bool,
    mut progress: impl FnMut(Preset),
) -> Result<Option<LoadedVariax>, String> {
    let mut presets = Vec::new();
    let mut bank_names = Vec::new();
    let mut name_match = None;
    for bank in 0..BANKS.len() as u8 {
        let bank_start = presets.len();
        let mut finished_bank = true;
        for slot in 0..PRESETS_PER_BANK {
            let position = Preset::new(bank, slot).expect("device topology");
            // RequestDeviceBank checks for stop after RequestDevicePatch.
            let metadata = procedures::read_editor_patch(session, Some(position), || false)?;
            if stopping() {
                finished_bank = false;
                break;
            }
            if let Task::Refresh { name, .. } = task
                && metadata.name == name
            {
                name_match = Some(position);
            }
            presets.push((position, metadata));
            progress(position);
        }
        if !finished_bank {
            // A stopped Refresh discards the partial bank. RequestBundle
            // continues with the next bank.
            if matches!(task, Task::Refresh { .. }) {
                return Ok(None);
            }
            presets.truncate(bank_start);
            continue;
        }
        if let Some(name) = request_bank_name(session)? {
            bank_names.push((bank, name));
        }
        if let Task::Refresh { working, .. } = task
            && stopping()
        {
            // LocationToProgramNumber(-1, -1) sends 55 if no name matched.
            let fallback = Preset::new(11, 4).expect("program 55");
            select_preset(session, name_match.unwrap_or(fallback))?;
            // RecallPatchAfterRefresh re-sends the working buffer after Stop.
            editor_play_buffer(session, working)?;
            return Ok(None);
        }
    }
    Ok(Some(LoadedVariax {
        original: None,
        presets,
        bank_names,
    }))
}

/// RequestBundle leaves DSP active. RefreshBundle bypasses DSP around the
/// reads, then RecallPatchAfterRefresh uploads the current working program.
/// DeviceTask calls OnPostDeviceTask after successful, non-cancelled work.
/// A save job publishes its file inside that task, ahead of playback.
/// A stopped Refresh returns no completed bundle.
pub fn download<L: Link, T>(
    session: &mut Session<L>,
    task: Task<'_>,
    playback: Playback<'_>,
    stopping: impl Fn() -> bool,
    progress: impl FnMut(Preset),
    complete: impl FnOnce(LoadedVariax) -> Result<T, String>,
) -> (Result<Option<T>, String>, bool) {
    let working = match task {
        Task::Refresh { working, .. } => Some(working),
        Task::SaveBackupBundle => None,
    };
    let cleanup_failed = Cell::new(false);
    let result = with_bridged_read_session_reporting_cleanup(
        session,
        super::span_read::BRIDGE_SETTLE,
        |session| {
            let mut restore_dsp = working.is_some();
            let result = (|| {
                if restore_dsp {
                    editor_library_dsp(session, false)?;
                }
                let Some(library) = request_bundle(session, task, &stopping, progress)? else {
                    return Ok(None);
                };
                if restore_dsp {
                    editor_library_dsp(session, true)?;
                    restore_dsp = false;
                }
                let completed = complete(library)?;
                let recall = working.map_or(Ok(()), |working| editor_play_buffer(session, working));
                let post_task = if stopping() {
                    Ok(())
                } else {
                    playback.send(session)
                };
                recall.and(post_task)?;
                Ok(Some(completed))
            })();
            // Checked release restores DSP while the guitar session and
            // bridge are still open, even if bypass failed partway.
            if restore_dsp && let Err(error) = editor_library_dsp(session, true) {
                cleanup_failed.set(true);
                let cleanup = format!("Variax DSP restore failed: {error}");
                return match result {
                    Ok(_) => Err(cleanup),
                    Err(error) => Err(format!("{error} {cleanup}")),
                };
            }
            result
        },
        || cleanup_failed.set(true),
    );
    (result, cleanup_failed.get())
}
