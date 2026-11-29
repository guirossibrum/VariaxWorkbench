//! Terminal interface for a checked editor read and its progress stream.
use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
};

use serde::Serialize;

use super::{CONSENT, CommandError, DeviceFamily, Envelope, Status, WorkbenchCommand, family_id};
use crate::session_log::{
    Control, Disposition, Endpoint, Operation, ShellAction, ShellInput, UiAction,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    VariaxLibrary,
    EditBuffer,
    ToneBank,
    PodxtLibrary,
    StartupTone,
    RetryGuitar,
    RecoverDriver,
}

impl Kind {
    fn has_document(self) -> bool {
        !matches!(self, Self::RetryGuitar | Self::RecoverDriver)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Decline,
    Yes,
    Skip,
    Cancel,
}

pub(super) struct Request {
    pub(super) family: DeviceFamily,
    pub(super) kind: Kind,
    pub(super) unit: Option<String>,
    pub(super) retry: bool,
    choice: Choice,
    json: bool,
    output: Option<PathBuf>,
}

impl Request {
    pub(super) fn parse(args: &[OsString]) -> Result<Self, String> {
        let usage = || {
            format!(
                "Usage: variax-workbench {}",
                WorkbenchCommand::DeviceDownload.spec().usage()
            )
        };
        let [family, args @ ..] = args else {
            return Err(usage());
        };
        let (family, default_kind) = match family.to_str() {
            Some("variax") => (DeviceFamily::VariaxWorkbench, Kind::VariaxLibrary),
            Some("podxt") => (DeviceFamily::PodXt, Kind::ToneBank),
            _ => return Err(usage()),
        };
        let mut request = Self {
            family,
            kind: default_kind,
            unit: None,
            retry: false,
            choice: Choice::Decline,
            json: false,
            output: None,
        };
        let mut kind = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--yes" | "--skip" | "--cancel") if request.choice == Choice::Decline => {
                    request.choice = match arg.to_str() {
                        Some("--yes") => Choice::Yes,
                        Some("--skip") => Choice::Skip,
                        _ => Choice::Cancel,
                    };
                }
                Some("--json") if !request.json => request.json = true,
                Some("--retry") if !request.retry => request.retry = true,
                Some("--unit") if request.unit.is_none() => {
                    request.unit = Some(
                        args.next()
                            .and_then(|id| id.to_str())
                            .filter(|id| !id.is_empty() && !id.starts_with('-'))
                            .ok_or_else(usage)?
                            .into(),
                    );
                }
                Some("--output") if request.output.is_none() => {
                    request.output = Some(
                        args.next()
                            .filter(|path| {
                                !path.is_empty() && !path.as_encoded_bytes().starts_with(b"-")
                            })
                            .ok_or_else(usage)?
                            .into(),
                    );
                }
                command if kind.is_none() => {
                    kind = Some(match (family, command) {
                        (_, Some("--library")) => {
                            if family == DeviceFamily::PodXt {
                                Kind::PodxtLibrary
                            } else {
                                Kind::VariaxLibrary
                            }
                        }
                        (DeviceFamily::VariaxWorkbench, Some("--edit-buffer")) => Kind::EditBuffer,
                        (DeviceFamily::VariaxWorkbench, Some("--retry-guitar")) => {
                            Kind::RetryGuitar
                        }
                        (DeviceFamily::VariaxWorkbench, Some("--recover-driver")) => {
                            Kind::RecoverDriver
                        }
                        (DeviceFamily::PodXt, Some("--tone-bank")) => Kind::ToneBank,
                        (DeviceFamily::PodXt, Some("--startup-tone")) => Kind::StartupTone,
                        _ => return Err(usage()),
                    });
                }
                _ => return Err(usage()),
            }
        }
        request.kind = kind.unwrap_or(default_kind);
        if (request.retry && request.kind != Kind::VariaxLibrary)
            || (request.output.is_some() && !request.kind.has_document())
            || (matches!(request.choice, Choice::Skip | Choice::Cancel)
                && (request.retry || request.output.is_some()))
        {
            return Err(usage());
        }
        Ok(request)
    }
}

#[derive(Debug)]
pub struct Download {
    pub family: DeviceFamily,
    pub bytes: Vec<u8>,
    pub selection: Option<(usize, usize)>,
}

#[derive(Default)]
pub struct Downloads {
    #[cfg(all(feature = "usb", any(test, target_os = "linux", target_os = "macos")))]
    pub(super) rearm: Vec<(super::Location, DeviceFamily)>,
}

#[derive(Serialize)]
pub(super) struct Progress<'a> {
    #[serde(skip)]
    outcome: Status,
    pub(super) state: &'static str,
    pub(super) read: usize,
    pub(super) total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<&'a str>,
}

impl<'a> Progress<'a> {
    pub(super) fn new(
        state: &'static str,
        read: usize,
        total: usize,
        detail: Option<&'a str>,
    ) -> Self {
        Self {
            outcome: Status::Ok,
            state,
            read,
            total,
            detail,
        }
    }

    pub(super) fn with_outcome(mut self, outcome: Status) -> Self {
        self.outcome = outcome;
        self
    }

    fn render_json(&self) -> Result<String, CommandError> {
        let error = if self.outcome == Status::Ok {
            None
        } else {
            self.detail
        };
        Envelope::new(self.outcome, error, self).render()
    }

    fn write(
        &self,
        family: DeviceFamily,
        json: bool,
        output: &mut impl Write,
    ) -> Result<(), String> {
        let family = family_id(family);
        let result = if json {
            let line = self.render_json().map_err(|error| error.detail)?;
            writeln!(output, "{line}")
        } else {
            write!(
                output,
                "{family}: {} ({}/{})",
                self.state, self.read, self.total
            )
            .and_then(|()| match self.detail {
                Some(detail) => writeln!(output, " · {detail}"),
                None => writeln!(output),
            })
        };
        result
            .and_then(|()| output.flush())
            .map_err(|error| format!("Cannot report editor read: {error}"))
    }
}

pub(super) fn shell(trace: &Operation, id: ShellAction, disposition: Disposition) {
    trace.ui(
        Control::ShellCommand,
        UiAction::ShellCommand {
            id,
            input: ShellInput::Cli,
        },
        disposition,
    );
}

pub fn print_download_help() {
    println!(
        "{}\nProvide --output FILE for a standalone capture, or use device download within session and open-downloaded FAMILY.\nVariax library reads select presets and verify return to the original. --retry retries only preflight misses after checked release.\n--recover-driver explicitly allows Linux guitar-interface recovery before verification.\n--skip and --cancel exit before discovery. Ctrl+C cancels an active read and allows checked release.",
        WorkbenchCommand::DeviceDownload.spec().usage()
    );
}

pub(super) fn standalone(args: &[OsString]) -> Result<(), CommandError> {
    let _log = crate::session_log::start(crate::session_log::default_data_root());
    let root = Operation::begin(Endpoint::Workbench);
    let result = Downloads::default().execute(args, &root, &mut io::stdout().lock(), true);
    root.finished(result.is_ok());
    result.map(|_| ())
}

impl Downloads {
    pub fn run(
        &mut self,
        args: &[String],
        root: &Operation,
        output: &mut impl Write,
    ) -> Result<Option<Download>, String> {
        let args = args.iter().map(OsString::from).collect::<Vec<_>>();
        self.execute(&args, root, output, false)
            .map_err(|error| error.detail)
    }

    fn execute(
        &mut self,
        args: &[OsString],
        root: &Operation,
        output: &mut impl Write,
        standalone: bool,
    ) -> Result<Option<Download>, CommandError> {
        let request = Request::parse(args).map_err(CommandError::usage)?;
        let trace = root.child(match request.family {
            DeviceFamily::PodXt => Endpoint::Podxt,
            _ => Endpoint::Variax,
        });
        let result = self.execute_request(&request, &trace, output, standalone);
        trace.finished(result.is_ok());
        result
    }

    fn execute_request(
        &mut self,
        request: &Request,
        trace: &Operation,
        output: &mut impl Write,
        standalone: bool,
    ) -> Result<Option<Download>, CommandError> {
        let emit = |progress: Progress<'_>, output: &mut _| {
            progress.write(request.family, request.json, output)
        };
        match request.choice {
            Choice::Skip | Choice::Cancel => {
                let skip = request.choice == Choice::Skip;
                shell(
                    trace,
                    if skip {
                        ShellAction::SkipDownload
                    } else {
                        ShellAction::CancelDownload
                    },
                    Disposition::Cancelled,
                );
                if skip {
                    emit(Progress::new("skipped", 0, 0, None), output)?;
                } else {
                    let error = CommandError::cancelled("Editor download cancelled.");
                    emit(
                        Progress::new("cancelled", 0, 0, Some(&error.detail))
                            .with_outcome(error.status),
                        output,
                    )?;
                    if standalone {
                        return Err(error.reported());
                    }
                }
                return Ok(None);
            }
            Choice::Decline => {
                shell(trace, ShellAction::AllowDownload, Disposition::Blocked);
                emit(
                    Progress::new("refused", 0, 0, Some(CONSENT)).with_outcome(Status::Refused),
                    output,
                )?;
                return Err(CommandError::refused(CONSENT).reported());
            }
            Choice::Yes => shell(trace, ShellAction::AllowDownload, Disposition::Accepted),
        }
        if standalone && request.kind.has_document() && request.output.is_none() {
            return Err(CommandError::usage(
                "Use --output FILE to save the capture, or use device download within session.",
            ));
        }
        if let Some(path) = &request.output {
            match std::fs::symlink_metadata(path) {
                Ok(_) => return Err(format!("Output already exists: {}", path.display()).into()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => {
                    return Err(format!("Cannot check output {}: {error}", path.display()).into());
                }
            }
        }
        #[cfg(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        ))]
        {
            let _cancellation =
                super::native::Cancellation::install().map_err(|error| error.detail)?;
            let result = super::workflow::downloads::run(
                self,
                request,
                trace,
                super::system_inventory,
                &super::native::Native,
                |progress| emit(progress, output),
            )?;
            if let Some(capture) = &result.download
                && let Some(path) = &request.output
                && let Err(error) = crate::document::save_new(path, &capture.bytes)
            {
                emit(
                    Progress::new("save_failed", result.count, result.count, Some(&error))
                        .with_outcome(Status::Failed),
                    output,
                )?;
                return Err(CommandError::from(error).reported());
            }
            emit(
                Progress::new("complete", result.count, result.count, None),
                output,
            )?;
            Ok(result.download)
        }
        #[cfg(not(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        )))]
        {
            let error = "Connected editor reads require a supported USB build.";
            emit(
                Progress::new("unavailable", 0, 0, Some(error)).with_outcome(Status::Refused),
                output,
            )?;
            Err(CommandError::refused(error).reported())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn progress_and_terminal_records_match_schema_one() {
        let records = [
            Progress::new("discovering", 0, 60, None),
            Progress::new("waiting_for_rig", 0, 60, None),
            Progress::new("reading", 1, 60, None),
            Progress::new("retry_wait", 0, 60, Some("Retry pending.")),
            Progress::new("partial", 1, 60, Some("No document was published.")),
            Progress::new("complete", 60, 60, None),
            Progress::new("skipped", 0, 0, None),
            Progress::new("cancelled", 1, 60, Some("Cancelled.")).with_outcome(Status::Cancelled),
            Progress::new("refused", 0, 0, Some("Consent required.")).with_outcome(Status::Refused),
            Progress::new("unavailable", 0, 0, Some("USB unavailable."))
                .with_outcome(Status::Refused),
            Progress::new("unverified", 0, 60, Some("Unverified device."))
                .with_outcome(Status::Incomplete),
            Progress::new("incomplete", 1, 60, Some("Read interrupted."))
                .with_outcome(Status::Incomplete),
            Progress::new("disconnected", 1, 60, Some("Device detached."))
                .with_outcome(Status::Incomplete),
            Progress::new("cleanup_failed", 1, 60, Some("Release failed."))
                .with_outcome(Status::Failed),
            Progress::new("save_failed", 60, 60, Some("File already exists."))
                .with_outcome(Status::Failed),
        ];
        let actual = records
            .iter()
            .map(|record| {
                let mut output = Vec::new();
                record
                    .write(DeviceFamily::VariaxWorkbench, true, &mut output)
                    .unwrap();
                assert_eq!(output.iter().filter(|&&byte| byte == b'\n').count(), 1);
                serde_json::from_slice::<Value>(&output).unwrap()
            })
            .collect::<Vec<_>>();
        let expected = include_str!("../../tests/fixtures/cli-json/download-v1.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
}
