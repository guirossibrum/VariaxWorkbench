use super::podxt_edit::parse_target;
use crate::{
    pod_preset::{PodBundleLibrary, load_complete_podxt_backup, read_podxt_file},
    podxt_live_drafts::{self, Drafts, LockerDrafts},
    session_log::{self, Disposition, Endpoint, Operation, PodxtAction, PodxtCommandInput},
};
use line6_devices::family::podxt::{BankKind, LiveTarget, Location};
use std::{
    ffi::OsString,
    io::{self, BufRead, BufReader, Write},
    path::Path,
};

pub const HELP: &str = "One command per line. Use quotes for paths and # for comments.
  stage CONTROL VALUE [CONTROL VALUE ...]
  apply --yes --confirm | apply --cancel
  undo --yes --confirm | undo --cancel
  locker-stage BUNDLE VERIFIED_BACKUP
  pending
  discard staged|drafts|locker --confirm
  discard locker-slot SLOT --confirm
  quit
Use device edit --help for control names and values.
Discard drops local work. Undo restores the playing buffer.
Use Ctrl+C during device activity to stop and allow checked release.";

#[derive(Clone, Copy)]
pub(super) enum Send {
    Apply,
    Undo,
}

impl Send {
    fn action(self) -> PodxtAction {
        match self {
            Self::Apply => PodxtAction::ApplyStagedEdits,
            Self::Undo => PodxtAction::UndoLiveEdits,
        }
    }
}

#[derive(Default)]
pub(super) struct Session {
    pub(super) targets: Vec<LiveTarget>,
    pub(super) drafts: Drafts,
    locker: LockerDrafts,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    pub(super) playing: Option<super::workflow::podxt_session::Playing>,
}

type CommandError = (Disposition, String);

fn blocked(message: impl Into<String>) -> CommandError {
    (Disposition::Blocked, message.into())
}

pub fn run(args: &[OsString]) -> Result<(), String> {
    let usage = || {
        format!(
            "Usage: variax-workbench {}",
            crate::cli_actions::WorkbenchCommand::DevicePodxtSession
                .spec()
                .usage()
        )
    };
    let [family, rest @ ..] = args else {
        return Err(usage());
    };
    if family != "podxt" {
        return Err(usage());
    }
    let (unit, files) = match rest {
        [flag, unit, files @ ..] if flag == "--unit" => (
            Some(
                unit.to_str()
                    .filter(|id| !id.is_empty() && !id.starts_with('-'))
                    .ok_or_else(usage)?,
            ),
            files,
        ),
        _ => (None, rest),
    };
    let script = match files {
        [] => None,
        [path] if !path.as_encoded_bytes().starts_with(b"-") => Some(BufReader::new(
            crate::open_regular_file(Path::new(path)).map_err(|e| e.to_string())?,
        )),
        _ => return Err(usage()),
    };
    let _guard = session_log::start(session_log::default_data_root());
    let mut execute = |session: &mut Session, send, trace: &Operation| {
        #[cfg(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        ))]
        return super::workflow::podxt_session::send(
            session,
            send,
            unit,
            trace,
            super::system_inventory,
            &super::native::Native,
        );
        #[cfg(not(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        )))]
        {
            let _ = (session, send, unit, trace);
            Err(blocked(
                "PODxt Live Apply and Undo require a supported USB build.",
            ))
        }
    };
    let mut session = Session::default();
    let trace = Operation::begin(Endpoint::Podxt);
    let output = io::stdout().lock();
    let errors = io::stderr().lock();
    if let Some(input) = script {
        session.run(input, output, errors, &trace, &mut execute)
    } else {
        session.run(io::stdin().lock(), output, errors, &trace, &mut execute)
    }
}

impl Session {
    fn pending(&self) -> Vec<String> {
        podxt_live_drafts::pending_changes(
            !self.locker.slots.is_empty(),
            !self.targets.is_empty(),
            self.drafts.counts(),
        )
    }

    fn run(
        &mut self,
        input: impl BufRead,
        mut output: impl Write,
        mut errors: impl Write,
        trace: &Operation,
        execute: &mut impl FnMut(&mut Self, Send, &Operation) -> Result<String, CommandError>,
    ) -> Result<(), String> {
        let mut failed = false;
        for (index, line) in input.lines().enumerate() {
            let line = line.map_err(|error| format!("Cannot read PODxt session: {error}"))?;
            let Some(words) = shlex::split(&line) else {
                writeln!(errors, "Line {}: invalid quoting.", index + 1)
                    .map_err(|e| e.to_string())?;
                failed = true;
                continue;
            };
            let words: Vec<_> = words.iter().map(String::as_str).collect();
            if words.is_empty() {
                continue;
            }
            if words == ["quit"] && self.pending().is_empty() {
                break;
            }
            match self.command(&words, trace, &mut *execute) {
                Ok(message) => writeln!(output, "{message}").map_err(|e| e.to_string())?,
                Err((_, error)) => {
                    writeln!(errors, "Line {}: {error}", index + 1).map_err(|e| e.to_string())?;
                    failed = true;
                }
            }
        }
        let pending = self.pending();
        if !pending.is_empty() {
            return Err(format!(
                "PODxt session input ended with unsaved work: {}. The session's local drafts were lost.",
                pending.join("; ")
            ));
        }
        if failed {
            return Err("One or more PODxt session commands stopped.".into());
        }
        Ok(())
    }

    pub(super) fn command(
        &mut self,
        words: &[&str],
        trace: &Operation,
        execute: impl FnOnce(&mut Self, Send, &Operation) -> Result<String, CommandError>,
    ) -> Result<String, CommandError> {
        match words {
            ["help"] => Ok(HELP.into()),
            ["pending"] => {
                let pending = self.pending();
                Ok(if pending.is_empty() {
                    "No pending PODxt changes.".into()
                } else {
                    pending.join("\n")
                })
            }
            ["stage", words @ ..] => {
                let (pairs, remainder) = words.as_chunks::<2>();
                if pairs.is_empty() || !remainder.is_empty() {
                    return Err(blocked("Use stage CONTROL VALUE [CONTROL VALUE ...]."));
                }
                let targets = pairs
                    .iter()
                    .map(|[control, value]| parse_target(control, value))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(blocked)?;
                let trace = trace.child(Endpoint::Podxt);
                for target in targets {
                    trace.podxt_control(
                        target.control(),
                        crate::session_log::UiAction::Button,
                        Disposition::Queued,
                    );
                    podxt_live_drafts::stage_control(&mut self.targets, target);
                }
                trace.finished(true);
                Ok(format!("{} PODxt controls staged.", self.targets.len()))
            }
            ["apply", flags @ ..] => self.send(Send::Apply, flags, trace, execute),
            ["undo", flags @ ..] => self.send(Send::Undo, flags, trace, execute),
            ["locker-stage", bundle, backup] => {
                let trace = trace.child(Endpoint::Podxt);
                let result = self.stage_locker(Path::new(bundle), Path::new(backup));
                record(&trace, PodxtAction::StageDeviceBundle, &result);
                result
            }
            ["discard", "locker-slot", slot, flags @ ..] => {
                self.discard("locker-slot", Some(slot), flags, trace)
            }
            ["discard", area, flags @ ..] => self.discard(area, None, flags, trace),
            ["quit"] => Err(blocked(format!(
                "Pending PODxt changes: {}. Use confirmed discard or Undo before quitting.",
                self.pending().join("; ")
            ))),
            _ => Err(blocked(
                "Unknown PODxt session command or arguments. Use help.",
            )),
        }
    }

    fn stage_locker(&mut self, bundle: &Path, backup: &Path) -> Result<String, CommandError> {
        if !self.locker.slots.is_empty() {
            return Err(blocked("Discard the existing Tone Locker changes first."));
        }
        let bundle = read_podxt_file(bundle)
            .and_then(PodBundleLibrary::parse)
            .map_err(|error| blocked(error.detail()))?;
        let library = load_complete_podxt_backup(backup)
            .map_err(blocked)?
            .entries
            .into_iter()
            .map(|entry| (entry.location.address(), entry.tone))
            .collect();
        self.locker.slots = podxt_live_drafts::stage_bundle(&bundle, &library).map_err(blocked)?;
        Ok(format!(
            "{} Tone Locker slots staged.",
            self.locker.slots.len()
        ))
    }

    fn discard(
        &mut self,
        area: &str,
        slot: Option<&str>,
        flags: &[&str],
        trace: &Operation,
    ) -> Result<String, CommandError> {
        let action = match area {
            "staged" => PodxtAction::DiscardStagedEdits,
            "drafts" => PodxtAction::DiscardDraftsOnClose,
            "locker" => PodxtAction::RevertStagedSlots,
            "locker-slot" if slot.is_some() => PodxtAction::RevertSelectedSlot,
            _ => {
                return Err(blocked(
                    "Use discard staged|drafts|locker --confirm, or discard locker-slot SLOT --confirm.",
                ));
            }
        };
        let trace = trace.child(Endpoint::Podxt);
        let result = match flags {
            ["--cancel"] => Err((Disposition::Cancelled, "PODxt discard cancelled.".into())),
            ["--confirm"] if let Some(slot) = slot => {
                let location = Location::all(&BankKind::ALL)
                    .find(|location| location.slot_name().eq_ignore_ascii_case(slot));
                if location.is_some_and(|location| self.locker.discard_slot(location)) {
                    Ok("Staged Tone Locker slot discarded.".into())
                } else {
                    Err(blocked(
                        "Choose a staged Tone Locker slot such as 1A, 'AMP 1' or 'FX 1'.",
                    ))
                }
            }
            ["--confirm"] => {
                let message = match area {
                    "staged" => {
                        self.targets.clear();
                        "Staged controls discarded."
                    }
                    "drafts" => {
                        self.drafts.discard();
                        "Retained channel drafts discarded. The playing buffer was left as-is."
                    }
                    _ => {
                        self.locker.discard();
                        "Staged Tone Locker changes discarded."
                    }
                };
                Ok(message.into())
            }
            _ => Err(blocked("Discard requires --confirm.")),
        };
        if area == "locker" && result.is_ok() {
            trace.podxt_action(
                PodxtAction::DiscardLockerChangesOnClose,
                Disposition::Applied,
            );
        }
        record(&trace, action, &result);
        result
    }

    fn send(
        &mut self,
        send: Send,
        flags: &[&str],
        trace: &Operation,
        execute: impl FnOnce(&mut Self, Send, &Operation) -> Result<String, CommandError>,
    ) -> Result<String, CommandError> {
        let trace = trace.child(Endpoint::Podxt);
        let result = match flags {
            ["--cancel"] => Err((Disposition::Cancelled, "PODxt send cancelled.".into())),
            ["--yes", "--confirm"] | ["--confirm", "--yes"] => {
                if matches!(send, Send::Apply) && self.targets.is_empty() {
                    Err(blocked("Stage at least one control before Apply."))
                } else {
                    trace.podxt_command(
                        send.action(),
                        PodxtCommandInput::Other,
                        Disposition::Accepted,
                    );
                    execute(self, send, &trace)
                }
            }
            _ => Err(blocked("PODxt sends require both --yes and --confirm.")),
        };
        if matches!(send, Send::Undo) && matches!(&result, Err((Disposition::Cancelled, _))) {
            trace.podxt_action(PodxtAction::CancelLiveUndo, Disposition::Cancelled);
        }
        record(&trace, send.action(), &result);
        result
    }
}

fn record(trace: &Operation, action: PodxtAction, result: &Result<String, CommandError>) {
    trace.podxt_command(
        action,
        PodxtCommandInput::Other,
        result
            .as_ref()
            .map_or_else(|(disposition, _)| *disposition, |_| Disposition::Applied),
    );
    trace.finished(result.is_ok());
}
