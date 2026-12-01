use crate::{
    document::EditorDocument,
    session_log::{Command, Disposition, EditorAction, Operation, WidgetInput},
    variax_live_buffer::{
        LIBRARIAN_AUDITION_LOCK_REASON, LIBRARIAN_AUDITION_LOCKED, MANUAL_EDIT_BUFFER_SEND_LOCKED,
        MANUAL_SEND_LOCK_REASON, live_edit_admission,
    },
};

const USAGE: &str = "variax live-edit ([--unit ID] --yes --confirm | --cancel)";
const MANUAL_USAGE: &str = "variax send-edit-buffer ([--unit ID] --yes --confirm | --cancel)";
const AUDITION_USAGE: &str =
    "variax library audition (BANK SLOT | --cancel) [--unit ID] --yes --confirm";
const CONSENT: &str = "Live editing is declined by default. Supply --yes for device access and --confirm to send the selected draft to the working buffer.";

#[derive(Default)]
pub struct VariaxLiveEdit {
    #[cfg(all(not(test), feature = "usb", target_os = "linux"))]
    baseline: Option<super::workflow::variax_live::Baseline>,
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Automatic,
    Manual,
    Audition,
}

impl Mode {
    pub(super) fn command(self) -> Command {
        match self {
            Self::Automatic => Command::LiveEditUpdate,
            Self::Manual => Command::SendEditBuffer,
            Self::Audition => Command::AuditionLibraryModel,
        }
    }

    fn admission(self) -> Result<(), String> {
        match self {
            Self::Automatic => live_edit_admission().map_err(str::to_owned),
            Self::Manual if MANUAL_EDIT_BUFFER_SEND_LOCKED => Err(MANUAL_SEND_LOCK_REASON.into()),
            Self::Audition if LIBRARIAN_AUDITION_LOCKED => {
                Err(LIBRARIAN_AUDITION_LOCK_REASON.into())
            }
            _ => Ok(()),
        }
    }
}

enum Request<'a> {
    Cancel,
    Send {
        unit: Option<&'a str>,
        restore: bool,
    },
}

fn request(options: &[String], mode: Mode) -> Result<Request<'_>, String> {
    if matches!(options, [flag] if flag == "--cancel") {
        return Ok(Request::Cancel);
    }
    let (restore, options) = match options {
        [flag, rest @ ..] if flag == "--cancel" && matches!(mode, Mode::Audition) => (true, rest),
        _ => (false, options),
    };
    let usage = match mode {
        Mode::Automatic => USAGE,
        Mode::Manual => MANUAL_USAGE,
        Mode::Audition => AUDITION_USAGE,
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
    mode.admission()?;
    Ok(Request::Send { unit, restore })
}

impl VariaxLiveEdit {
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

    pub fn audition(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        self.run(document, options, operation, Mode::Audition)
    }

    fn run(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
        mode: Mode,
    ) -> Result<String, String> {
        let request = request(options, mode);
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
                    Mode::Audition => "Variax librarian audition cancelled.\n",
                }
                .into())
            }
            Err(error) => {
                record(Disposition::Blocked);
                Err(error)
            }
            Ok(Request::Send { unit, restore }) => {
                if restore {
                    operation.variax_editor(
                        EditorAction::Decision {
                            dialog: crate::session_log::Dialog::UnsavedChanges,
                            decision: crate::session_log::Decision::Cancel,
                            input: WidgetInput::Other,
                        },
                        Disposition::Cancelled,
                    );
                }
                record(Disposition::Accepted);
                #[cfg(all(not(test), feature = "usb", target_os = "linux"))]
                {
                    super::workflow::variax_live::run_native(
                        (unit, mode),
                        document,
                        &mut self.baseline,
                        operation,
                    )
                }
                #[cfg(not(all(not(test), feature = "usb", target_os = "linux")))]
                {
                    let _ = (unit, document);
                    record(Disposition::Blocked);
                    Err("Variax live editing requires a supported Linux USB build.".into())
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn live_edit_requires_consent_and_confirmation_and_shares_the_gui_switch() {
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
    let expected = live_edit_admission()
        .err()
        .unwrap_or("Variax live editing requires a supported Linux USB build.");
    assert_eq!(
        session.send(&document, &flags, &trace).unwrap_err(),
        expected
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
        "Variax live editing requires a supported Linux USB build."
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
        request(&["--cancel".into()], Mode::Audition),
        Ok(Request::Cancel)
    ));
    assert!(request(&["--cancel".into(), "--yes".into()], Mode::Audition).is_err());
    assert!(matches!(
        request(
            &["--cancel".into(), "--yes".into(), "--confirm".into()],
            Mode::Audition
        ),
        Ok(Request::Send {
            unit: None,
            restore: true
        })
    ));
}
