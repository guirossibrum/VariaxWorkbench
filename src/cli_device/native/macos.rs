//! Native CLI open and attachment verification for macOS.

use super::super::workflow::checked_link;
use super::{DeviceLock, Failure, Link, Location, ProductProfile, Trace, check_stop, open_failure};

pub(super) fn attachment_present(location: &Location) -> Result<bool, String> {
    use line6_devices::transport::usb::macos_inventory::{connection_candidate, inventory};
    let records = inventory()?;
    let Some(index) = records
        .iter()
        .position(|record| record.registry_id == location.registry_id)
    else {
        return Ok(false);
    };
    let attachment = connection_candidate(&records, index)
        .map_err(|_| "The selected macOS route is temporarily unverified.")?;
    Ok(attachment.path == location.path && attachment.address == location.address)
}

pub(super) fn open_link<T>(
    rig: &DeviceLock,
    location: &Location,
    profile: ProductProfile,
    trace: &Trace,
    stopping: impl Fn() -> bool,
    read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let check_stop = || check_stop(&stopping);
    use line6_devices::transport::usb::{VARIAX_VIA_PODXT_LIVE, macos};
    let spec = if profile == ProductProfile::PodxtLive {
        macos::PODXT_MIDI
    } else {
        VARIAX_VIA_PODXT_LIVE
    };
    let attachment = macos::Attachment {
        path: location.path.clone(),
        address: location.address,
    };
    crate::hardware_gates::run_if_unlocked(crate::hardware_gates::Gate::OsDiscovery, || {
        crate::hardware_gates::run_if_unlocked(crate::hardware_gates::Gate::IdentityRequest, || {
            macos::activate_for_identity(rig, location.registry_id, &attachment, check_stop)
        })
    })
    .map_err(|error| open_failure(error, stopping()))?;
    let link =
        macos::open_ready_attachment(rig, spec, location.registry_id, &attachment, check_stop)
            .map_err(|error| open_failure(error, stopping()))?;
    checked_link(link, trace, read, |mut link| link.finish())
}

#[cfg(not(feature = "test-support"))]
pub(in crate::cli_device) fn mac_inventory() -> Result<Vec<super::super::Bridge>, String> {
    use line6_devices::transport::usb::{
        macos::passive_readiness_message,
        macos_inventory::{assess_candidate, connection_candidate, inventory},
    };
    let records = inventory()?;
    let mut bridges: Vec<_> = records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let readiness = assess_candidate(&records, index);
            let detail = readiness
                .as_ref()
                .err()
                .map(|&reason| passive_readiness_message(Some(reason)).into());
            let location = connection_candidate(&records, index)
                .ok()
                .map(|attachment| Location {
                    standalone_variax: false,
                    path: attachment.path,
                    address: attachment.address,
                    registry_id: record.registry_id,
                });
            super::super::Bridge {
                standalone_variax: false,
                id: record
                    .route()
                    .map_or_else(|| format!("registry-{}", record.registry_id), str::to_owned),
                passive_usb_details: crate::shell_inspection::podxt_usb_details(
                    record.route(),
                    record.address,
                    readiness.is_ok(),
                    detail.as_deref(),
                    None,
                ),
                location,
                detail,
            }
        })
        .collect();
    for attachment in line6_devices::transport::usb::variax_interface::attachments()? {
        let Some(registry_id) = attachment.registry_id else {
            continue;
        };
        bridges.push(super::super::Bridge {
            standalone_variax: true,
            id: attachment.path.clone(),
            location: Some(Location {
                standalone_variax: true,
                path: attachment.path,
                address: attachment.address,
                registry_id,
            }),
            passive_usb_details: String::new(),
            detail: None,
        });
    }
    Ok(bridges)
}
