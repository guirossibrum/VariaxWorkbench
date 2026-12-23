use super::*;
use crate::cli_device::bass::Target;
use line6_devices::family::variax::bass::{BassBlock, Read, read_blocks};

struct ReadOnly;

impl GatePolicy for ReadOnly {
    fn allows(&self, operation: Operation) -> bool {
        matches!(
            operation,
            Operation::VariaxIdentity | Operation::VariaxSlotRead
        )
    }
}

pub(in crate::cli_device) fn capture(
    read: Read,
    target: Target<'_>,
    output: &std::path::Path,
    trace: &Trace,
    stopping: impl Fn() -> bool,
) -> Result<usize, String> {
    let backend = super::super::native::Native;
    let bridges = discover(trace, super::super::system_inventory)?;
    let candidates = list(&bridges).units;
    let attached_unit;
    let (unit, expected) = match target {
        Target::Unit(unit) => (unit, None),
        Target::Attachment(attachment) => {
            attached_unit = format!("variax:{}", attachment.path);
            (Some(attached_unit.as_str()), Some(attachment))
        }
    };
    let selected = select_units(Some(DeviceFamily::VariaxWorkbench), unit, &candidates)?;
    let bridge = super::super::bridge_for(&bridges, selected[0]);
    let location = bridge
        .location
        .as_ref()
        .ok_or("The device route is unavailable.")?;
    if expected.is_some_and(|attachment| {
        attachment.usb_location() != Some((location.path.as_str(), location.address))
            || attachment.standalone_variax != location.standalone_variax
            || attachment.usb_attachment_token() != location.registry_id()
    }) {
        return Err("The selected Variax Bass attachment changed.".into());
    }
    let lease = backend.begin().map_err(|error| error.detail)?;
    let stopping = || stopping() || backend.stopping();
    if !location.standalone_variax {
        let podxt_trace = trace.child(Endpoint::Podxt);
        let bridge_identity = podxt_trace
            .observe_device(|| {
                backend.with_status_link(
                    &lease,
                    location,
                    ProductProfile::PodxtLive,
                    &podxt_trace,
                    |link| verify_on(link, ProductProfile::PodxtLive, &stopping),
                )
            })
            .map_err(|error| error.detail)?;
        if let Some(notice) = FirmwareNotice::podxt(&bridge_identity) {
            return Err(notice.message());
        }
    }
    let blocks: Vec<BassBlock> = trace
        .observe_device(|| {
            backend.with_status_link(&lease, location, ProductProfile::Variax600, trace, |link| {
                let mut log = Quiet;
                let mut session = Session::new(link, &ReadOnly, &mut log);
                read_blocks(&mut session, read, stopping).map_err(incomplete)
            })
        })
        .map_err(|error| error.detail)?;
    drop(lease);
    if stopping() {
        return Err("Variax Bass read cancelled.".into());
    }
    super::super::bass::save_capture(output, &blocks)?;
    Ok(blocks.len())
}
