//! Workbench 1.75 librarian exchanges. Device Check's verified backup
//! and return procedure lives in the backup module.

use super::{
    BANK_REPLY_WINDOW, BANKS, BankName, PRESETS_PER_BANK, Preset, PresetMetadata, VariaxRequest,
    backup::LoadedVariax,
    diagnostic::{Operation as Trace, Reason},
    is_bank_name_reply, procedures, select_preset, with_bridged_read_session_reporting_cleanup,
    write::{Program, editor_library_dsp, editor_play_buffer},
};
use crate::session::{Link, Outcome, Session, Wait};
use std::cell::Cell;

#[derive(Clone, Copy)]
pub enum Task<'a> {
    Refresh {
        name: &'a str,
        working: &'a Program<'a>,
    },
    ConnectionRefresh {
        name: &'a str,
        working: Option<&'a Program<'a>>,
    },
    SaveBackupBundle,
}

impl<'a> Task<'a> {
    fn refresh(self) -> Option<(&'a str, Option<&'a Program<'a>>)> {
        match self {
            Self::Refresh { name, working } => Some((name, Some(working))),
            Self::ConnectionRefresh { name, working } => Some((name, working)),
            Self::SaveBackupBundle => None,
        }
    }
}

fn refresh_position(name_match: Option<Preset>) -> Preset {
    // LocationToProgramNumber(-1, -1) yields PC 55.
    name_match.unwrap_or_else(|| Preset::new(11, 4).expect("program 55"))
}

fn recall<L: Link>(session: &mut Session<L>, working: Option<&Program<'_>>) -> Result<(), String> {
    working.map_or(Ok(()), |program| editor_play_buffer(session, program))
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
) -> Result<Option<(LoadedVariax, Option<Preset>)>, String> {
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
            if let Some((name, _)) = task.refresh()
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
            if task.refresh().is_some() {
                return Ok(None);
            }
            presets.truncate(bank_start);
            continue;
        }
        if let Some(name) = request_bank_name(session)? {
            bank_names.push((bank, name));
        }
        if let Some((_, working)) = task.refresh()
            && stopping()
        {
            select_preset(session, refresh_position(name_match))?;
            // RecallPatchAfterRefresh re-sends the working buffer after Stop.
            recall(session, working)?;
            return Ok(None);
        }
    }
    Ok(Some((
        LoadedVariax {
            original: None,
            presets,
            bank_names,
        },
        name_match,
    )))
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
    let working = task.refresh().and_then(|(_, working)| working);
    let cleanup_failed = Cell::new(false);
    let result = with_bridged_read_session_reporting_cleanup(
        session,
        super::span_read::BRIDGE_SETTLE,
        |session| {
            let sweep = with_refresh_dsp(
                session,
                task.refresh().is_some(),
                &cleanup_failed,
                |session| request_bundle(session, task, &stopping, progress),
            )?;
            let Some((library, _)) = sweep else {
                return Ok(None);
            };
            let completed = complete(library)?;
            let recall = recall(session, working);
            let post_task = if stopping() {
                Ok(())
            } else {
                playback.send(session)
            };
            recall.and(post_task)?;
            Ok(Some(completed))
        },
        || cleanup_failed.set(true),
    );
    (result, cleanup_failed.get())
}

#[derive(Debug)]
pub enum PlaybackFailure {
    Select(String),
    Recall(String),
    PostTask(String),
}

pub struct ConnectionLibrary {
    pub library: LoadedVariax,
    pub position: Preset,
    pub used_fallback: bool,
    /// The selected library slot is still active when only its PC was sent.
    pub stored_preset_recalled: bool,
    pub playback_failure: Option<PlaybackFailure>,
}

/// Refresh a newly connected guitar. The starting metadata supplies the
/// working model and name; a name match supplies a PC, never proof that the
/// starting model was synchronized to that slot.
pub fn download_on_connect<L: Link>(
    session: &mut Session<L>,
    prepare: Option<impl FnOnce(PresetMetadata) -> Result<procedures::Image, String>>,
    stopping: impl Fn() -> bool,
    progress: impl FnMut(Preset),
) -> (Result<Option<ConnectionLibrary>, String>, bool) {
    let cleanup_failed = Cell::new(false);
    let result = with_bridged_read_session_reporting_cleanup(
        session,
        super::span_read::BRIDGE_SETTLE,
        |session| {
            if stopping() {
                return Ok(None);
            }
            let starting = procedures::read_editor_patch(session, None, &stopping)?;
            let name = starting.name.clone();
            let playback_requested = prepare.is_some();
            let image = prepare.map(|prepare| prepare(starting)).transpose();
            let working = match &image {
                Ok(Some(image)) => Program::new(&name, image).map(Some),
                Ok(None) => Ok(None),
                Err(error) => Err(error.clone()),
            };
            let task = Task::ConnectionRefresh {
                name: &name,
                working: working.as_ref().ok().and_then(Option::as_ref),
            };
            let event = Trace::LibrarySweep.event();
            event.record(session, Outcome::Started);
            let sweep = with_refresh_dsp(session, true, &cleanup_failed, |session| {
                request_bundle(session, task, &stopping, progress)
            });
            let (library, name_match) = match sweep {
                Ok(Some((library, name_match))) => {
                    event
                        .counts(library.presets.len(), library.bank_names.len())
                        .record(session, Outcome::Succeeded);
                    (library, name_match)
                }
                Ok(None) => {
                    event
                        .reason(Reason::Cancelled)
                        .record(session, Outcome::Failed);
                    return Ok(None);
                }
                Err(error) => {
                    let reason = if cleanup_failed.get() {
                        Reason::CleanupFailed
                    } else {
                        Reason::ReadFailed
                    };
                    event.reason(reason).record(session, Outcome::Failed);
                    return Err(error);
                }
            };
            let position = refresh_position(name_match);
            let playback_failure = (|| {
                // For Refresh, successful return means the PC was sent. There is
                // no metadata read-back after reselection.
                let selected = select_preset(session, position);
                Trace::PresetReturn
                    .event()
                    .preset(position)
                    .result(session, selected, Reason::SendFailed)
                    .map_err(PlaybackFailure::Select)?;
                if let Some(program) = working.map_err(PlaybackFailure::Recall)? {
                    let recalled = recall(session, Some(&program)).map_err(PlaybackFailure::Recall);
                    let post_task = if stopping() {
                        Ok(())
                    } else {
                        Playback::Working(&program)
                            .send(session)
                            .map_err(PlaybackFailure::PostTask)
                    };
                    recalled.and(post_task)?;
                }
                Ok(())
            })()
            .err();
            Ok(Some(ConnectionLibrary {
                library,
                position,
                used_fallback: name_match.is_none(),
                stored_preset_recalled: !playback_requested && playback_failure.is_none(),
                playback_failure,
            }))
        },
        || cleanup_failed.set(true),
    );
    (result, cleanup_failed.get())
}

pub(super) fn with_refresh_dsp<L: Link, T>(
    session: &mut Session<L>,
    bypass: bool,
    cleanup_failed: &Cell<bool>,
    read: impl FnOnce(&mut Session<L>) -> Result<Option<T>, String>,
) -> Result<Option<T>, String> {
    if !bypass {
        return read(session);
    }
    let result = editor_library_dsp(session, false)
        .and_then(|()| read(session))
        .and_then(|result| {
            if result.is_some() {
                editor_library_dsp(session, true)?;
            }
            Ok(result)
        });
    if matches!(result, Ok(Some(_))) {
        return result;
    }
    // Checked release restores DSP even if bypass failed partway or normal End failed.
    match editor_library_dsp(session, true) {
        Ok(()) => result,
        Err(error) => {
            cleanup_failed.set(true);
            let cleanup = format!("Variax DSP restore failed: {error}");
            Err(match result {
                Ok(_) => cleanup,
                Err(error) => format!("{error} {cleanup}"),
            })
        }
    }
}
