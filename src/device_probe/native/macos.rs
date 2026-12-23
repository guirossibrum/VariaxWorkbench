//! Native exact-generation USB operations for the macOS Device Check.
use super::super::{
    BackendCalls, Gate, IdentifyError, IdentityFailure, IdentityPair, PODXT_LIVE_USB, Recognition,
    UsbCollector, UsbDevice, hardware_gates, host_refusal,
};
use line6_devices::transport::usb::macos_inventory::ObservedPodxt;
use std::sync::atomic::AtomicBool;

#[derive(Default)]
pub(in crate::device_probe) struct Connection {
    pub(in crate::device_probe) standalone:
        Option<line6_devices::transport::usb::variax_interface::Attachment>,
    mac_live: bool,
    mac_observation: Option<ObservedPodxt>,
    mac_open_error: Option<String>,
}

impl Connection {
    pub(in crate::device_probe) fn enable_editor(&mut self) {
        self.mac_live = true;
    }

    pub(in crate::device_probe) fn enabled(&self) -> bool {
        self.mac_live
    }

    pub(in crate::device_probe) fn recognise(
        &mut self,
        _reader: &dyn super::super::OsMetadataSource,
        calls: &mut BackendCalls,
    ) -> Result<(Recognition, UsbCollector), String> {
        use line6_devices::{device_lock::DeviceLock, transport::usb::macos_inventory};

        self.standalone = None;
        if !self.mac_live {
            return Err(host_refusal());
        }
        calls.os_reads += 1;
        self.mac_observation = None;
        hardware_gates::run_if_unlocked(Gate::OsDiscovery, || {
            let _rig = DeviceLock::acquire().map_err(|error| error.to_string())?;
            let devices = macos_inventory::inventory()?;
            match devices.as_slice() {
                [] => {
                    let direct = line6_devices::transport::usb::variax_interface::attachments()?;
                    if let [only] = direct.as_slice() {
                        self.standalone = Some(
                            line6_devices::transport::usb::variax_interface::Attachment {
                                path: only.path.clone(),
                                address: only.address,
                                registry_id: only.registry_id,
                            },
                        );
                    }
                    Ok(super::super::recognise_standalone(direct.into_iter().map(
                        |found| UsbDevice {
                            sysfs_name: found.path,
                            vendor_id: super::super::VARIAX_USB_INTERFACE.0,
                            product_id: super::super::VARIAX_USB_INTERFACE.1,
                            product: Some("Variax USB Interface".into()),
                            bcd_device: None,
                            interfaces: Vec::new(),
                        },
                    )))
                }
                [observed] => {
                    let label = observed
                        .route()
                        .map_or_else(|| observed.label(), |path| format!("USB {path}"));
                    self.mac_observation = Some(observed.clone());
                    Ok(Recognition::Recognised {
                        device: UsbDevice {
                            sysfs_name: label,
                            vendor_id: PODXT_LIVE_USB.0,
                            product_id: PODXT_LIVE_USB.1,
                            product: Some("PODxt Live".into()),
                            bcd_device: None,
                            interfaces: Vec::new(),
                        },
                        sound_cards: Vec::new(),
                    })
                }
                _ => Ok(Recognition::Several(devices.len())),
            }
        })
        .map(|recognition| (recognition, UsbCollector::MacOs))
    }

    pub(in crate::device_probe) fn check_attachment(
        &self,
    ) -> Option<super::super::CheckAttachment> {
        let (path, address, registry_id, standalone_variax) = if let Some(direct) = &self.standalone
        {
            (
                direct.path.as_str(),
                direct.address,
                direct.registry_id?,
                true,
            )
        } else {
            let observed = self.mac_observation.as_ref()?;
            (
                observed.route()?,
                observed.address?,
                observed.registry_id,
                false,
            )
        };
        Some(super::super::CheckAttachment {
            path: path.into(),
            address,
            registry_id,
            standalone_variax,
        })
    }

    pub(in crate::device_probe) fn identification_ready(&self, device: &UsbDevice) -> bool {
        if (device.vendor_id, device.product_id) == super::super::VARIAX_USB_INTERFACE {
            return self.standalone.is_some();
        }
        self.mac_observation.is_some()
    }

    pub(in crate::device_probe) fn identify(
        &mut self,
        cancelled: &AtomicBool,
    ) -> Result<IdentityPair, IdentifyError> {
        if let Some(direct) = &self.standalone {
            return super::super::identify_standalone_for_check(direct, cancelled);
        }
        use line6_devices::device_lock::{DeviceLock, LockError};
        if !self.mac_live {
            return Err(IdentifyError::Locked);
        }
        self.mac_open_error = None;
        let Some(observed) = self.mac_observation.as_ref() else {
            self.mac_open_error =
                Some("Run Device Check step 1 again to select the PODxt Live.".into());
            return Err(crate::usb::open_stopped(IdentityFailure::OpenFailed));
        };
        let rig = DeviceLock::acquire().map_err(|error| {
            crate::usb::open_stopped(match error {
                LockError::Busy | LockError::BusyHere => IdentityFailure::RigBusy,
                LockError::Unavailable(_) => IdentityFailure::LockUnavailable,
            })
        })?;
        crate::usb::read_macos_identity(&rig, observed, &mut self.mac_open_error, cancelled)
    }

    pub(in crate::device_probe) fn identity_open_error(&self) -> Option<&str> {
        self.mac_open_error.as_deref()
    }

    pub(in crate::device_probe) fn read_both(
        &self,
        stopping: impl Fn() -> bool,
    ) -> Result<crate::live_families::BothReads, String> {
        let observed = self.mac_observation.as_ref().ok_or_else(host_refusal)?;
        let (path, address) = observed
            .route()
            .zip(observed.address)
            .ok_or_else(host_refusal)?;
        let rig =
            line6_devices::device_lock::DeviceLock::acquire().map_err(|error| error.to_string())?;
        crate::live_families::read_both_on(path, address, observed.registry_id, &rig, stopping)
    }
}
