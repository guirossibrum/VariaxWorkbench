use std::{ffi::OsString, path::Path};

use variax_workbench::{
    HistoryAction,
    cli_output::CommandError,
    open_candidate, outputln,
    session_log::{self, Endpoint, Operation, WidgetInput},
    workbench_hd_editor::{Action, Document, ParameterKey, ParameterValue},
    workbench_hd_preview::FILE_BYTES_CEILING,
};

pub(super) fn print_help() -> Result<(), CommandError> {
    outputln!(
        "\nEdits and history run in order on one in-memory FORM/WB2P preset.\n\
         Output is tab-separated: group, zero-based index, type tag, raw value bits.\n\
         Use decimal or 0x-prefixed hexadecimal for uint, and a finite decimal for float.\n\
         Example: workbench-hd edit preset.whd --set BODY 5 float 0.25 --undo --redo\n\
         The source file is read-only. This command uses no device."
    )
}

pub(super) fn edit(path: &Path, edits: &[OsString]) -> Result<(), CommandError> {
    if path.as_os_str().as_encoded_bytes().starts_with(b"--") {
        return Err(CommandError::usage(
            "Supply a WB2P file first. Use ./ for file names starting with --.",
        ));
    }

    let _log = session_log::start(variax_workbench::output_paths::log());
    let operation = Operation::begin(Endpoint::WorkbenchHd);
    let result = preview(path, edits, &operation);
    operation.finished(result.is_ok());
    result
}

fn preview(path: &Path, mut edits: &[OsString], operation: &Operation) -> Result<(), CommandError> {
    let bytes = open_candidate(path, FILE_BYTES_CEILING)?;
    let mut document = Document::parse(&bytes)?;
    while let Some((first, tail)) = edits.split_first() {
        let (action, rest) = match first.to_str() {
            Some("--set") => {
                let [group, index, kind, value, rest @ ..] = tail else {
                    return Err(CommandError::usage(
                        "Use --set GROUP INDEX uint|float VALUE.",
                    ));
                };
                let key = ParameterKey::new(
                    group.to_str().ok_or("Use a WB2P parameter group code.")?,
                    index
                        .to_str()
                        .and_then(|value| value.parse().ok())
                        .ok_or("Use a zero-based parameter index.")?,
                )?;
                (
                    Action::SetParameter {
                        key,
                        value: parameter_value(kind.to_str(), value.to_str())?,
                    },
                    rest,
                )
            }
            Some("--undo") => (Action::History(HistoryAction::Undo), tail),
            Some("--redo") => (Action::History(HistoryAction::Redo), tail),
            Some("--revert-to-original") => {
                (Action::History(HistoryAction::RevertToOriginal), tail)
            }
            _ => {
                return Err(CommandError::usage(
                    "Use --set, --undo, --redo or --revert-to-original.",
                ));
            }
        };
        document.apply(
            action,
            WidgetInput::Other,
            &operation.child(Endpoint::WorkbenchHd),
        )?;
        edits = rest;
    }
    for parameter in document.parameters() {
        outputln!(
            "{}\t{}\t{}\t0x{:08x}",
            String::from_utf8_lossy(&parameter.group),
            parameter.index,
            parameter.type_tag,
            parameter.value_bits,
        )?;
    }
    Ok(())
}

fn parameter_value(kind: Option<&str>, value: Option<&str>) -> Result<ParameterValue, String> {
    let value = value.ok_or("Use a numeric parameter value.")?;
    match kind {
        Some("uint") => {
            let bits = match value.strip_prefix("0x") {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => value.parse(),
            };
            bits.map(ParameterValue::Integer).map_err(|_| {
                "Use an unsigned 32-bit decimal or 0x-prefixed hexadecimal value.".into()
            })
        }
        Some("float") => value
            .parse()
            .map(ParameterValue::Float)
            .map_err(|_| "Use a finite decimal float value.".into()),
        _ => Err("Use uint or float for the parameter type.".into()),
    }
}
