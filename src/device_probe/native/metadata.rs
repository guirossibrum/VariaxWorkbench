//! Device Check over the injected or native OS metadata reader.

use super::super::{
    BackendCalls, OsMetadataSource, Recognition, UsbDevice, expected_driver_binding, recognise,
};

#[derive(Default)]
pub(in crate::device_probe) struct Connection {
    #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
    pub(in crate::device_probe) standalone:
        Option<line6_devices::transport::usb::variax_interface::Attachment>,
    lock_recognition: bool,
}

impl Connection {
    pub(in crate::device_probe) fn enable_editor(&mut self) {
        #[cfg(feature = "usb")]
        {
            self.lock_recognition = line6_devices::transport::usb::variax_editor::EDITOR_ROUTE
                .capabilities()
                .kernel_driver_recovery;
        }
    }

    pub(in crate::device_probe) fn enabled(&self) -> bool {
        true
    }

    pub(in crate::device_probe) fn recognise(
        &mut self,
        reader: &dyn OsMetadataSource,
        calls: &mut BackendCalls,
    ) -> Result<Recognition, String> {
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        {
            self.standalone = None;
        }
        // Follow has to give interface 1 back before checking its binding.
        let _rig = self
            .lock_recognition
            .then(line6_devices::device_lock::DeviceLock::acquire)
            .transpose()
            .map_err(|error| error.to_string())?;
        calls.os_reads += 1;
        let paired = recognise(reader);
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        if matches!(paired, Recognition::Absent) {
            let direct = super::super::hardware_gates::run_if_unlocked(
                super::super::Gate::OsDiscovery,
                || {
                    let devices = reader.usb_devices().map_err(|error| error.to_string())?;
                    Ok(super::super::recognise_standalone(
                        devices.into_iter().filter(|device| {
                            (device.vendor_id, device.product_id)
                                == super::super::VARIAX_USB_INTERFACE
                        }),
                    ))
                },
            )?;
            if let Recognition::Recognised { device, .. } = &direct {
                self.standalone = reader.usb_address(&device.sysfs_name).map(|address| {
                    line6_devices::transport::usb::variax_interface::Attachment {
                        path: device.sysfs_name.clone(),
                        address,
                        registry_id: None,
                    }
                });
            }
            return Ok(direct);
        }
        Ok(paired)
    }

    pub(in crate::device_probe) fn identification_ready(&self, device: &UsbDevice) -> bool {
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        if (device.vendor_id, device.product_id) == super::super::VARIAX_USB_INTERFACE {
            return self.standalone.is_some();
        }
        expected_driver_binding(device)
    }

    #[cfg(feature = "usb")]
    pub(in crate::device_probe) fn identify(
        &mut self,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<super::super::IdentityPair, super::super::IdentifyError> {
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        if let Some(direct) = &self.standalone {
            return super::super::identify_standalone_for_check(direct, cancelled);
        }
        crate::usb::read_identity(cancelled)
    }

    pub(in crate::device_probe) fn identity_open_error(&self) -> Option<&str> {
        None
    }

    #[cfg(feature = "usb")]
    pub(in crate::device_probe) fn read_both(
        &self,
        stopping: impl Fn() -> bool,
    ) -> Result<crate::live_families::BothReads, String> {
        crate::live_families::read_both(stopping)
    }
}
