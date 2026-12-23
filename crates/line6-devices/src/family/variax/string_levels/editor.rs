//! Workbench 1.75 String Volume dialog traffic. The owner evidence procedure
//! lives in the parent module and uses its own RAM backup and read-back.

use super::*;

// Switch path: Variax String Volume Setup Piezo checkbox
// Both shipped Workbench layouts omit the Piezo checkbox (V08).
pub const APPROVED_STRING_LEVEL_PIEZO: bool = false;

/// The open dialog retains the six starting levels and their polarity in memory.
pub struct EditorDialog<'s, 'p, L: Link> {
    session: &'s mut Session<'p, L>,
    original: Levels,
    piezo_active: bool,
}

impl<L: Link> EditorDialog<'_, '_, L> {
    /// Send the six slider positions, in low-E to high-E order.
    pub fn preview(&mut self, values: [f32; 6]) -> Result<(), String> {
        let levels = self.original.with_workbench_levels(values)?;
        Trace::StringLevelsEdit.event().send(
            self.session,
            LevelRequest::Set(levels),
            Reason::SendFailed,
        )
    }

    pub fn cancel(&mut self) -> Result<(), String> {
        // The original re-encodes the starting fractions with SetStringVolumes.
        self.preview(self.original.workbench_levels())
    }

    /// Workbench 1.75 String Volume OK calls L6VariaxDevice.WriteStringVolumes once.
    pub fn request_store(&mut self) -> Result<(), String> {
        if !APPROVED_STRING_LEVEL_STORE {
            return Err("Variax string-level storage is disabled in this build.".into());
        }

        Trace::StringLevelsStore
            .event()
            .send(self.session, LevelRequest::Store, Reason::SendFailed)
            .map_err(|error| format!("String-level store request delivery is uncertain: {error}"))
    }

    /// The original action exists behind a checkbox omitted from the shipped dialog.
    pub fn set_piezo(&mut self, listen: bool) -> Result<(), String> {
        if !APPROVED_STRING_LEVEL_PIEZO {
            return Err(
                "Piezo listening is outside the shipped String Volume Setup workflow.".into(),
            );
        }
        self.set_piezo_on(listen)
    }

    pub(super) fn set_piezo_on(&mut self, listen: bool) -> Result<(), String> {
        // A failed bypass send can still reach the device. Track it for release.
        self.piezo_active = listen;
        let (trace, reason) = if listen {
            (Trace::DspBypass, Reason::SendFailed)
        } else {
            (Trace::DspRestore, Reason::CleanupFailed)
        };
        trace
            .event()
            .send(self.session, LevelRequest::Piezo(listen), reason)?;
        self.piezo_active = listen;
        Ok(())
    }

    fn initialize_sliders(&mut self) -> Result<[f32; 6], String> {
        let mut values = [0.0; 6];
        for (index, original) in self.original.workbench_levels().into_iter().enumerate() {
            // StringVolSlider.SetPos changes the Swing model only for a nonzero tick.
            let tick = (original * 1000.0) as u16;
            if tick != 0 {
                values[index] = f32::from(tick) / 1000.0;
                self.preview(values)?;
            }
        }
        Ok(values)
    }
}

pub fn with_editor_dialog<L: Link, T>(
    session: &mut Session<L>,
    run: impl FnOnce(&mut EditorDialog<'_, '_, L>, [f32; 6]) -> Result<T, String>,
) -> Result<T, String> {
    with_editor_dialog_checked(session, procedures::check_identity, run)
}

/// Run the shared dialog after checking the caller's approved identity profile.
pub fn with_editor_dialog_checked<L: Link, T>(
    session: &mut Session<L>,
    check_identity: impl FnOnce(&crate::identity::Identity) -> Result<(), String>,
    run: impl FnOnce(&mut EditorDialog<'_, '_, L>, [f32; 6]) -> Result<T, String>,
) -> Result<T, String> {
    if !APPROVED_STRING_LEVEL_READ || !APPROVED_STRING_LEVEL_EDIT {
        return Err("Variax string-level editing requires enabled read and edit paths.".into());
    }
    with_editor_dialog_on(session, check_identity, run)
}

pub(super) fn with_editor_dialog_on<L: Link, T>(
    session: &mut Session<L>,
    check_identity: impl FnOnce(&crate::identity::Identity) -> Result<(), String>,
    run: impl FnOnce(&mut EditorDialog<'_, '_, L>, [f32; 6]) -> Result<T, String>,
) -> Result<T, String> {
    check_policy(session, &[Operation::VariaxIdentity, READ, EDIT])?;
    procedures::identify_checked(session, check_identity)?;
    with_bridged_read_session(session, BRIDGE_SETTLE, |session| {
        let original = read_editor_levels(session)?;
        let mut dialog = EditorDialog {
            session,
            original,
            piezo_active: false,
        };
        let values = dialog.initialize_sliders()?;
        let result = run(&mut dialog, values);
        if dialog.piezo_active
            && let Err(cleanup) = dialog.set_piezo_on(false)
        {
            return Err(match result {
                Ok(_) => format!("Could not restore modeled output: {cleanup}"),
                Err(error) => format!("{error} Could not restore modeled output: {cleanup}"),
            });
        }
        result
    })
}

fn read_editor_levels<L: Link>(session: &mut Session<L>) -> Result<Levels, String> {
    let event = Trace::StringLevelsRead.event().reply(Reply::StringLevels);
    event.send(session, LevelRequest::Read, Reason::SendFailed)?;
    let mut deadline = session.link.elapsed() + READ_WINDOW;
    while session.link.elapsed() < deadline {
        let remaining = deadline.saturating_sub(session.link.elapsed());
        if let Some(events) = session.poll(remaining.min(POLL))? {
            for event_received in events {
                let Event::Sysex(reply) = event_received else {
                    continue;
                };
                if reply.len() == 44 && is_reply(&reply, 0x57) {
                    let levels = decode_reply(&reply)?;
                    event.record(session, Outcome::Reply);
                    return Ok(levels);
                }
                // Each unrelated SysEx starts a new WaitForSysexData window.
                deadline = session.link.elapsed() + READ_WINDOW;
            }
        }
    }
    event
        .reason(Reason::Incomplete)
        .record(session, Outcome::Timeout);
    Err("Failed to read string volumes from the guitar.".into())
}
