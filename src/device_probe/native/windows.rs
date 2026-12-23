//! Native PODxt Live Device Check links on Windows.

use super::super::{
    CanonicalIdentity, CheckAttachment, Gate, IdentifyError, IdentityFailure, hardware_gates,
    podxt_check,
};
use super::metadata::Connection;
use line6_devices::{
    device_lock::{DeviceLock, LockError},
    transport::usb::{
        UsbInterfaceLink,
        podxt_windows::{self, Interface},
    },
};
use std::sync::atomic::{AtomicBool, Ordering};

impl Connection {
    pub(in crate::device_probe) fn check_attachment(&self) -> Option<CheckAttachment> {
        if let Some(attachment) = &self.podxt {
            return Some(CheckAttachment {
                path: attachment.path.clone(),
                address: attachment.address,
                registry_id: attachment.epoch,
                standalone_variax: false,
            });
        }
        let attachment = self.standalone.as_ref()?;
        Some(CheckAttachment {
            path: attachment.path.clone(),
            address: attachment.address,
            registry_id: attachment.registry_id?,
            standalone_variax: true,
        })
    }

    pub(in crate::device_probe) fn identify_vdi(
        &self,
        attachment: &podxt_windows::Attachment,
        cancelled: &AtomicBool,
    ) -> Result<super::super::IdentityPair, IdentifyError> {
        if hardware_gates::is_locked(Gate::OsDiscovery)
            || hardware_gates::is_locked(Gate::IdentityRequest)
        {
            return Err(IdentifyError::Locked);
        }
        let rig = lock_for_identity()?;
        crate::usb::read_claimed_identity(
            || {
                podxt_windows::open(&rig, attachment, Interface::Variax, || {
                    check_cancel(|| cancelled.load(Ordering::Acquire))
                })
            },
            UsbInterfaceLink::finish,
            cancelled,
        )
    }

    pub(in crate::device_probe) fn read_vdi_settings(
        &self,
        attachment: &podxt_windows::Attachment,
        stopping: impl Fn() -> bool,
    ) -> Result<crate::live_families::BothReads, String> {
        use crate::{live_families, session_log::Endpoint};

        for gate in [
            Gate::OsDiscovery,
            Gate::IdentityRequest,
            Gate::CurrentSettingsRead,
            Gate::DeviceCheckCurrentSettingsRead,
        ] {
            hardware_gates::run_if_unlocked(gate, || Ok(()))?;
        }
        check_cancel(&stopping)?;
        let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
        let open = |interface| {
            podxt_windows::open(&rig, attachment, interface, || check_cancel(&stopping))
        };
        live_families::read_both_live(
            &stopping,
            || {
                let trace = live_families::settings_operation(Endpoint::Variax);
                trace.observe_device(|| {
                    let mut link = open(Interface::Variax)?;
                    live_families::read_variax_checked(
                        &mut link,
                        UsbInterfaceLink::finish,
                        trace.clone(),
                    )
                })
            },
            || {
                let trace = live_families::settings_operation(Endpoint::Podxt);
                trace.observe_device(|| {
                    let mut link = open(Interface::PodxtMidi)?;
                    let read = live_families::read_podxt_on(&mut link);
                    let started = std::time::Instant::now();
                    let release = link.finish();
                    trace.checked_release(release.is_ok(), started.elapsed());
                    live_families::after_release(read, release)
                })
            },
        )
    }

    pub(in crate::device_probe) fn identify_podxt(
        &self,
        cancelled: &AtomicBool,
    ) -> Result<CanonicalIdentity, IdentifyError> {
        if hardware_gates::is_locked(Gate::OsDiscovery)
            || hardware_gates::is_locked(Gate::IdentityRequest)
        {
            return Err(IdentifyError::Locked);
        }
        let attachment = self
            .podxt
            .as_ref()
            .ok_or_else(|| crate::usb::open_stopped(IdentityFailure::OpenFailed))?;
        let stopping = || cancelled.load(Ordering::Acquire);
        let trace = podxt_check::trace();
        trace.observe_device(|| {
            let rig = lock_for_identity()?;
            let mut link = podxt_windows::open(&rig, attachment, Interface::PodxtMidi, || {
                check_cancel(stopping)
            })
            .map_err(|error| {
                let failure = if stopping() {
                    IdentityFailure::Cancelled
                } else {
                    IdentityFailure::OpenFailed
                };
                let mut result = crate::usb::open_stopped(failure);
                if error.contains(" Cleanup: ")
                    && let IdentifyError::Failed(stop) = &mut result
                {
                    stop.cleanup = Some(IdentityFailure::CleanupFailed);
                    stop.cleanup_ran = true;
                    stop.release_failed = true;
                }
                result
            })?;
            podxt_check::identify(&mut link, UsbInterfaceLink::finish, stopping, &trace)
        })
    }

    pub(in crate::device_probe) fn read_podxt_settings(
        &self,
        stopping: impl Fn() -> bool,
    ) -> Result<String, String> {
        let attachment = self
            .podxt
            .as_ref()
            .ok_or("Repeat USB recognition before reading the PODxt Live.")?;
        hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
            hardware_gates::run_if_unlocked(Gate::IdentityRequest, || {
                hardware_gates::run_if_unlocked(Gate::CurrentSettingsRead, || {
                    hardware_gates::run_if_unlocked(Gate::DeviceCheckCurrentSettingsRead, || {
                        check_cancel(&stopping)?;
                        let trace = podxt_check::trace();
                        trace.observe_device(|| {
                            let rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
                            let mut link = podxt_windows::open(
                                &rig,
                                attachment,
                                Interface::PodxtMidi,
                                || check_cancel(&stopping),
                            )?;
                            podxt_check::current(
                                &mut link,
                                UsbInterfaceLink::finish,
                                stopping,
                                &trace,
                            )
                        })
                    })
                })
            })
        })
    }
}

fn lock_for_identity() -> Result<DeviceLock, IdentifyError> {
    DeviceLock::acquire().map_err(|error| {
        crate::usb::open_stopped(match error {
            LockError::Busy | LockError::BusyHere => IdentityFailure::RigBusy,
            LockError::Unavailable(_) => IdentityFailure::LockUnavailable,
        })
    })
}

fn check_cancel(stopping: impl Fn() -> bool) -> Result<(), String> {
    if stopping() {
        Err("Device Check cancelled.".into())
    } else {
        Ok(())
    }
}
