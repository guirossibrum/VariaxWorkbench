use super::*;
use crate::session_log::{Endpoint, Operation, VariaxConnectRow as Row};
use line6_devices::identity::{Identity, LINE6};

struct Request {
    unit: Option<String>,
    jsonl: PathBuf,
}

fn parse(args: &[OsString]) -> Result<Request, CommandError> {
    let usage = || {
        CommandError::usage(format!(
            "Usage: variax-workbench {}",
            WorkbenchCommand::DeviceVariaxConnectTest.spec().usage()
        ))
    };
    let mut args = args.iter();
    let mut unit = None;
    let mut jsonl = None;
    let mut yes = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--yes") if !yes => yes = true,
            Some("--unit") if unit.is_none() => {
                unit = Some(
                    args.next()
                        .and_then(|id| id.to_str())
                        .filter(|id| !id.is_empty() && !id.starts_with('-'))
                        .ok_or_else(usage)?
                        .to_owned(),
                );
            }
            Some("--save-report") if jsonl.is_none() => {
                jsonl = Some(
                    args.next()
                        .filter(|path| {
                            !path.is_empty() && !path.as_encoded_bytes().starts_with(b"-")
                        })
                        .ok_or_else(usage)?
                        .into(),
                );
            }
            _ => return Err(usage()),
        }
    }
    if !yes {
        return Err(CommandError::refused(CONSENT));
    }
    Ok(Request {
        unit,
        jsonl: jsonl.ok_or_else(usage)?,
    })
}

pub(super) fn run(args: &[OsString]) -> Result<(), CommandError> {
    let request = parse(args)?;
    require_native_devices()?;
    match request.jsonl.symlink_metadata() {
        Ok(_) => return Err(CommandError::refused("Choose a new JSONL report filename.")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(CommandError::refused(error.to_string())),
    }
    let _guard = crate::session_log::start(crate::output_paths::log());
    let trace = Operation::begin(Endpoint::Variax);
    let (rows, result) = report(&trace, |row| execute(request.unit.as_deref(), &trace, row));
    outputln!("{}", plain_text(&rows))?;
    let jsonl = json_lines(&rows)?;
    crate::shared::document::save_new(&request.jsonl, &jsonl)
        .map_err(|error| CommandError::new(Status::Failed, error))?;
    result
}

fn report(
    trace: &Operation,
    execute: impl FnOnce(&mut dyn FnMut(Row)) -> Result<(), CommandError>,
) -> (Vec<Row>, Result<(), CommandError>) {
    let mut rows = Vec::new();
    let mut record = |row| {
        trace.variax_connect_test(row);
        rows.push(row);
    };
    let result = execute(&mut record);
    record(Row::Result {
        outcome: result
            .as_ref()
            .err()
            .map_or(Status::Ok, |error| error.status),
        conclusion: "Read-only identity test. Upload behavior was not measured.",
    });
    trace.finished(result.is_ok());
    (rows, result)
}

fn execute(
    unit: Option<&str>,
    trace: &Operation,
    report: &mut dyn FnMut(Row),
) -> Result<(), CommandError> {
    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    {
        workflow::connect_test::capture(unit, trace, system_inventory, &native::Native, report)
            .map_err(|error| CommandError::new(error.state.status(), error.detail))
    }
    #[cfg(not(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    )))]
    {
        let _ = (unit, trace, report);
        Err(CommandError::refused(
            "Variax connect-test requires a native USB build.",
        ))
    }
}

fn plain_text(rows: &[Row]) -> String {
    let mut text = String::from("Variax connect-test\n");
    for row in rows {
        match *row {
            Row::Route { route, timing } => {
                writeln!(text, "Route: {route}\nTiming: {timing}").unwrap();
            }
            Row::ReceivedByte {
                byte,
                elapsed_us,
                since_previous_us,
            } => {
                if let Some(delta) = since_previous_us {
                    writeln!(text, "RX {byte:02X} at {elapsed_us} us (+{delta} us)").unwrap();
                } else {
                    writeln!(text, "RX {byte:02X} at {elapsed_us} us").unwrap();
                }
            }
            Row::Identity {
                product: Some(product),
                family: Some(family),
                member: Some(member),
                firmware: Some(version),
                ..
            } => {
                let firmware = Identity {
                    manufacturer: LINE6,
                    family,
                    member,
                    version,
                }
                .version_text();
                writeln!(
                    text,
                    "{product}. Family {family}, member {member}, firmware {firmware}."
                )
                .unwrap();
            }
            Row::Identity { .. } => text.push_str("No complete identity reply.\n"),
            Row::QuietAfterReply {
                duration_us,
                at_least,
            } => {
                let minimum = if at_least { "at least " } else { "" };
                writeln!(
                    text,
                    "Quiet after identity reply: {minimum}{duration_us} us."
                )
                .unwrap();
            }
            Row::Result {
                outcome,
                conclusion,
            } => {
                writeln!(text, "Result: {outcome:?}. {conclusion}").unwrap();
            }
        }
    }
    text
}

fn json_lines(rows: &[Row]) -> Result<Vec<u8>, CommandError> {
    let mut bytes = Vec::new();
    for row in rows {
        serde_json::to_writer(&mut bytes, row)
            .map_err(|error| CommandError::new(Status::Failed, error.to_string()))?;
        bytes.push(b'\n');
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
