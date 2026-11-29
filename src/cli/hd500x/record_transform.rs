use serde::Deserialize;
use serde_json::json;
use std::path::Path;
use variax_workbench::cli_output::CommandError;
use variax_workbench::output;
use variax_workbench::{
    document::save_new,
    open_candidate,
    rig::{ProductProfile, RecordSnapshot, Session},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    state: RecordSnapshot,
    ring: Vec<u8>,
    requested: usize,
    transfer: Transfer,
}

#[derive(Deserialize)]
#[serde(tag = "direction", rename_all = "kebab-case", deny_unknown_fields)]
enum Transfer {
    RecordToCaller,
    CallerToRecord { caller: Vec<u8> },
}

pub(super) fn run(input: &Path, output: Option<&Path>) -> Result<(), CommandError> {
    let bytes = open_candidate(input, 1024 * 1024)?;
    let Request {
        mut state,
        mut ring,
        requested,
        transfer,
    } = serde_json::from_slice(&bytes).map_err(|error| format!("Record request: {error}"))?;
    let session = Session::extension(ProductProfile::PodHd500x).expect("HD500X profile");
    let (report, caller) = match transfer {
        Transfer::RecordToCaller => {
            let mut caller = vec![0; requested.min(ring.len())];
            let report = session
                .transform_hd500x_record_to_caller(&mut state, &ring, &mut caller, requested, 1)
                .map_err(|error| error.to_string())?;
            (report, caller)
        }
        Transfer::CallerToRecord { caller } => {
            let report = session
                .transform_hd500x_caller_to_record(&mut state, &mut ring, &caller, requested, 1)
                .map_err(|error| error.to_string())?;
            (report, caller)
        }
    };
    let segments = report.segments.map(|segment| {
        segment.map(|segment| json!({"offset": segment.offset, "len": segment.len}))
    });
    let result = json!({
        "endpoint": "unverified-and-locked",
        "requested": report.requested_bytes,
        "copied": report.copied_bytes,
        "source_status": report.status.code(),
        "source_success": report.source_success,
        "segments": segments,
        "state": report.next,
        "ring": ring,
        "caller": caller,
    });
    let data = format!("{result}\n");
    if let Some(output) = output {
        save_new(output, data.as_bytes())?;
    } else {
        output!("{data}")?;
    }
    Ok(())
}
