use crate::{
    document::EditorDocument,
    hardware_gates::VARIAX_LIVE_EDIT_SEND_LOCKED,
    session_log::{Command, Disposition, EditorAction, Operation, WidgetInput},
    variax_live_buffer::LIVE_EDIT_LOCK_REASON,
};

pub(super) const COMMAND: Command = Command::LiveEditUpdate;
const USAGE: &str = "variax live-edit ([--unit ID] --yes --confirm | --cancel)";
const CONSENT: &str = "Live editing is declined by default. Supply --yes for device access and --confirm to send the selected draft to the working buffer.";

#[derive(Default)]
pub struct VariaxLiveEdit {
    #[cfg(all(not(test), feature = "usb", target_os = "linux"))]
    baseline: Option<super::workflow::variax_live::Baseline>,
}

enum Request<'a> {
    Cancel,
    Send { unit: Option<&'a str> },
}

fn request(options: &[String]) -> Result<Request<'_>, String> {
    if matches!(options, [flag] if flag == "--cancel") {
        return Ok(Request::Cancel);
    }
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
                        .ok_or(USAGE)?,
                );
            }
            "--yes" if !yes => yes = true,
            "--confirm" if !confirm => confirm = true,
            _ => return Err(USAGE.into()),
        }
    }
    if !(yes && confirm) {
        return Err(CONSENT.into());
    }
    if VARIAX_LIVE_EDIT_SEND_LOCKED {
        return Err(LIVE_EDIT_LOCK_REASON.into());
    }
    Ok(Request::Send { unit })
}

impl VariaxLiveEdit {
    pub fn usage() -> &'static str {
        USAGE
    }

    pub fn send(
        &mut self,
        document: &EditorDocument,
        options: &[String],
        operation: &Operation,
    ) -> Result<String, String> {
        let request = request(options);
        let record = |outcome| {
            operation.variax_editor(
                EditorAction::Command {
                    command: COMMAND,
                    input: WidgetInput::Other,
                },
                outcome,
            );
        };
        match request {
            Ok(Request::Cancel) => {
                record(Disposition::Cancelled);
                Ok("Variax live edit cancelled.\n".into())
            }
            Err(error) => {
                record(Disposition::Blocked);
                Err(error)
            }
            Ok(Request::Send { unit }) => {
                record(Disposition::Accepted);
                #[cfg(all(not(test), feature = "usb", target_os = "linux"))]
                {
                    super::workflow::variax_live::run_native(
                        unit,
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
    let expected = if VARIAX_LIVE_EDIT_SEND_LOCKED {
        LIVE_EDIT_LOCK_REASON
    } else {
        "Variax live editing requires a supported Linux USB build."
    };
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
