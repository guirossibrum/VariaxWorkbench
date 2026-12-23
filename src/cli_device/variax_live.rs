use crate::{
    document::EditorDocument,
    session_log::{Command, Disposition, EditorAction, Operation, WidgetInput},
    variax_live_buffer::{
        MANUAL_EDIT_BUFFER_SEND_LOCKED, MANUAL_SEND_LOCK_REASON, librarian_audition_admission,
        live_edit_admission,
    },
};

const USAGE: &str = "variax live-edit ([--unit ID] --yes --confirm | --cancel)";
const MANUAL_USAGE: &str = "variax send-edit-buffer ([--unit ID] --yes --confirm | --cancel)";
const AUDITION_USAGE: &str =
    "variax library audition (BANK SLOT | --cancel) [--unit ID] --yes --confirm";
const OPEN_AUDITION_USAGE: &str =
    "variax open FILE [OPEN OPTIONS] --audition --yes --confirm [--unit ID]";
const CONSENT: &str = "Live editing is declined by default. Supply --yes for device access and --confirm to send the selected draft to the working buffer.";

#[derive(Default)]
pub struct VariaxLiveEdit {
    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    buffers: super::workflow::variax_live::Buffers,
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Automatic,
    Manual,
    Audition { restore: bool },
    OpenAudition,
}

impl Mode {
    pub(super) fn command(self) -> Command {
        match self {
            Self::Automatic => Command::LiveEditUpdate,
            Self::Manual => Command::SendEditBuffer,
            Self::Audition { .. } | Self::OpenAudition => Command::AuditionLibraryModel,
        }
    }

    fn admission(self) -> Result<(), String> {
        match self {
            Self::Automatic => live_edit_admission().map_err(str::to_owned),
            Self::Manual if MANUAL_EDIT_BUFFER_SEND_LOCKED => Err(MANUAL_SEND_LOCK_REASON.into()),
            Self::Audition { .. } | Self::OpenAudition => {
                librarian_audition_admission().map_err(str::to_owned)
            }
            _ => Ok(()),
        }
    }
}

pub(super) enum Request<'a> {
    Cancel,
    Send { unit: Option<&'a str>, mode: Mode },
}

pub(super) fn request(options: &[String], mode: Mode) -> Result<Request<'_>, String> {
    if matches!(options, [flag] if flag == "--cancel") {
        return Ok(Request::Cancel);
    }
    let (mode, options) = match options {
        [flag, rest @ ..] if flag == "--cancel" && matches!(mode, Mode::Audition { .. }) => {
            (Mode::Audition { restore: true }, rest)
        }
        _ => (mode, options),
    };
    let usage = match mode {
        Mode::Automatic => USAGE,
        Mode::Manual => MANUAL_USAGE,
        Mode::Audition { .. } => AUDITION_USAGE,
        Mode::OpenAudition => OPEN_AUDITION_USAGE,
    };
    let mut unit = None;
    let mut yes = false;
    let mut confirm = false;
    let mut options = options.iter().map(String::as_str);
    while let Some(option) = options.next() {
        match option {
            "--unit" if unit.is_none() => {
                unit = Some(
                    options
                        .next()
                        .filter(|id| !id.is_empty() && !id.starts_with('-'))
                        .ok_or(usage)?,
                );
            }
            "--yes" if !yes => yes = true,
            "--confirm" if !confirm => confirm = true,
            _ => return Err(usage.into()),
        }
    }
    if !(yes && confirm) {
        return Err(CONSENT.into());
    }
    Ok(Request::Send { unit, mode })
}

impl VariaxLiveEdit {
    pub fn selection_changed(&mut self) {
        #[cfg(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        self.buffers.selection_changed();
    }

    pub fn usage() -> &'static str {
        USAGE
    }

    pub fn manual_usage() -> &'static str {
        MANUAL_USAGE
    }

    pub fn send(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        self.run(document, options, operation, Mode::Automatic)
    }

    pub fn send_edit_buffer(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        self.run(document, options, operation, Mode::Manual)
    }

    pub fn validate_open_audition(options: &[String]) -> Result<(), String> {
        match request(options, Mode::OpenAudition)? {
            Request::Send { .. } => Ok(()),
            Request::Cancel => Err(OPEN_AUDITION_USAGE.into()),
        }
    }

    pub fn audition_open(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        self.run(document, options, operation, Mode::OpenAudition)
    }

    pub fn audition(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        self.run(
            document,
            options,
            operation,
            Mode::Audition { restore: false },
        )
    }

    fn run(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
        mode: Mode,
    ) -> Result<String, String> {
        let request = request(options, mode).and_then(|request| {
            if let Request::Send { mode, .. } = request {
                super::require_native_devices().map_err(|error| error.detail)?;
                mode.admission()?;
            }
            Ok(request)
        });
        let record = |outcome| {
            operation.variax_editor(
                EditorAction::Command {
                    command: mode.command(),
                    input: WidgetInput::Other,
                },
                outcome,
            );
        };
        match request {
            Ok(Request::Cancel) => {
                record(Disposition::Cancelled);
                Ok(match mode {
                    Mode::Automatic => "Variax live edit cancelled.\n",
                    Mode::Manual => "Variax Send Edit Buffer cancelled.\n",
                    Mode::Audition { .. } => "Variax librarian audition cancelled.\n",
                    Mode::OpenAudition => "Variax Open audition cancelled.\n",
                }
                .into())
            }
            Err(error) => {
                record(Disposition::Blocked);
                Err(error)
            }
            Ok(Request::Send { unit, mode }) => {
                if matches!(mode, Mode::Audition { restore: true }) {
                    operation.variax_editor(
                        EditorAction::Decision {
                            dialog: crate::session_log::Dialog::UnsavedChanges,
                            decision: crate::session_log::Decision::Cancel,
                            input: WidgetInput::Other,
                        },
                        Disposition::Cancelled,
                    );
                }
                #[cfg(target_os = "macos")]
                if !matches!(mode, Mode::Automatic) {
                    record(Disposition::Blocked);
                    return Err(
                        "This Variax working-buffer command is unavailable on macOS.".into(),
                    );
                }
                record(Disposition::Accepted);
                #[cfg(all(
                    not(test),
                    feature = "usb",
                    any(target_os = "linux", target_os = "macos", windows)
                ))]
                {
                    super::workflow::variax_live::run_native(
                        (unit, mode),
                        document,
                        &mut self.buffers,
                        operation,
                    )
                }
                #[cfg(not(all(
                    not(test),
                    feature = "usb",
                    any(target_os = "linux", target_os = "macos", windows)
                )))]
                {
                    let _ = (unit, document);
                    record(Disposition::Blocked);
                    Err("Variax live editing requires a supported USB route.".into())
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn live_edit_requires_consent_and_confirmation_before_the_test_boundary() {
    use crate::preset::PresetFile;
    let mut session = VariaxLiveEdit::default();
    let document = EditorDocument::from_preset(
        PresetFile::default_legacy_model().unwrap(),
        "test.vwm".into(),
    );
    let trace = Operation::begin(crate::session_log::Endpoint::Variax);
    for options in [&[][..], &["--yes"], &["--confirm"]] {
        let flags = options
            .iter()
            .map(|flag| (*flag).into())
            .collect::<Vec<_>>();
        assert_eq!(
            session.send(&document, &flags, &trace).unwrap_err(),
            CONSENT
        );
    }
    let flags = ["--yes".into(), "--confirm".into()];
    assert_eq!(
        session.send(&document, &flags, &trace).unwrap_err(),
        super::TEST_DEVICE_REFUSAL
    );
    assert!(
        session
            .send(&document, &["--cancel".into()], &trace)
            .is_ok()
    );
}

#[cfg(test)]
#[test]
fn manual_send_requires_both_flags_and_reaches_the_platform_boundary() {
    let mut session = VariaxLiveEdit::default();
    let document = EditorDocument::from_preset(
        crate::preset::PresetFile::default_legacy_model().unwrap(),
        "test.vwm".into(),
    );
    let trace = Operation::begin(crate::session_log::Endpoint::Variax);
    assert_eq!(
        session
            .send_edit_buffer(&document, &["--yes".into()], &trace)
            .unwrap_err(),
        CONSENT
    );
    assert_eq!(
        session
            .send_edit_buffer(&document, &["--yes".into(), "--confirm".into()], &trace)
            .unwrap_err(),
        super::TEST_DEVICE_REFUSAL
    );
    assert!(
        session
            .send_edit_buffer(&document, &["--cancel".into()], &trace)
            .unwrap()
            .contains("cancelled")
    );
}

#[cfg(test)]
#[test]
fn audition_cancel_restores_only_with_explicit_consent_and_confirmation() {
    assert!(matches!(
        request(&["--cancel".into()], Mode::Audition { restore: false }),
        Ok(Request::Cancel)
    ));
    assert!(
        request(
            &["--cancel".into(), "--yes".into()],
            Mode::Audition { restore: false }
        )
        .is_err()
    );
    let flags = ["--cancel".into(), "--yes".into(), "--confirm".into()];
    assert!(matches!(
        request(&flags, Mode::Audition { restore: false }),
        Ok(Request::Send {
            mode: Mode::Audition { restore: true },
            ..
        })
    ));
    let document = EditorDocument::from_preset(
        crate::preset::PresetFile::default_legacy_model().unwrap(),
        "test.vwm".into(),
    );
    let trace = Operation::begin(crate::session_log::Endpoint::Variax);
    assert_eq!(
        VariaxLiveEdit::default()
            .audition(&document, &flags, &trace)
            .unwrap_err(),
        super::TEST_DEVICE_REFUSAL
    );
}
