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

pub(super) fn open_variax_editor_link<T>(
    rig: &DeviceLock,
    location: &Location,
    trace: &Trace,
    stopping: impl Fn() -> bool,
    run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
) -> Result<T, Failure> {
    use crate::hardware_gates::{Gate, run_if_unlocked};
    use line6_devices::transport::usb::variax_editor;
    let link = run_if_unlocked(Gate::OsDiscovery, || {
        run_if_unlocked(Gate::IdentityRequest, || {
            Ok(variax_editor::open_checked(
                rig,
                &location.path,
                location.address,
                Some(location.registry_id),
                || check_stop(&stopping),
            ))
        })
    })
    .map_err(|error| open_failure(error, stopping()))?
    .map_err(|error| {
        if error.cleanup_uncertain {
            Failure {
                state: super::super::State::CleanupFailed,
                detail: error.message,
            }
        } else {
            open_failure(error.message, stopping())
        }
    })?;
    checked_link(link, trace, run, |mut link| link.finish())
}

/// Run the shared retained Live session on the exact macOS interrupt route.
pub(super) fn with_podxt_live<T>(
    rig: &std::sync::Arc<DeviceLock>,
    location: &Location,
    trace: &Trace,
    session: impl FnOnce(&super::super::workflow::podxt_live::LiveHandle) -> Result<T, Failure>,
) -> Result<T, Failure> {
    use crate::{
        attachment_key::AttachmentKey,
        hardware_gates::{Gate, run_if_unlocked},
    };
    use line6_devices::transport::usb::macos::{self, interrupt::PodxtInterruptLink};
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };
    static GENERATION: AtomicU64 = AtomicU64::new(1);
    let stopping = || super::STOP.load(Ordering::Acquire);
    let expected = macos::Attachment {
        path: location.path.clone(),
        address: location.address,
    };
    let registry_id = location.registry_id;
    let attachment = AttachmentKey {
        path: location.path.clone(),
        address: Some(location.address),
        generation: GENERATION.fetch_add(1, Ordering::Relaxed),
        registry_id: Some(registry_id),
        standalone_variax: false,
        routes: line6_devices::attachment_key::AttachmentRoutes::MAC_PODXT,
    };
    let owned_rig = Arc::clone(rig);
    let open_expected = expected.clone();
    super::super::workflow::podxt_live::with_link_factory(
        attachment,
        move || {
            run_if_unlocked(Gate::CurrentSettingsRead, || {
                run_if_unlocked(Gate::OsDiscovery, || {
                    run_if_unlocked(Gate::IdentityRequest, || {
                        macos::activate_for_identity(
                            &owned_rig,
                            registry_id,
                            &open_expected,
                            || check_stop(&stopping),
                        )?;
                        let mut link = PodxtInterruptLink::open_foreground(
                            owned_rig,
                            registry_id,
                            &open_expected,
                            || check_stop(&stopping),
                        )?;
                        if let Err(error) = link.arm() {
                            return match link.finish_checked() {
                                Ok(()) => Err(error),
                                Err(cleanup) => Err(format!("{error} Cleanup: {cleanup}")),
                            };
                        }
                        Ok(link)
                    })
                })
            })
            .map_err(|detail| Failure {
                state: if detail.contains(" Cleanup: ") {
                    super::State::CleanupFailed
                } else {
                    super::State::Refused
                },
                detail,
            })
        },
        trace,
        stopping,
        move || macos::verify_ready_generation(registry_id, &expected),
        PodxtInterruptLink::finish_checked,
        session,
    )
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
