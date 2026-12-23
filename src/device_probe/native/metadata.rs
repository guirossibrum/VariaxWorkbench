//! Device Check over the injected or native OS metadata reader.

use super::super::{
    BackendCalls, OsMetadataSource, Recognition, UsbCollector, UsbDevice, expected_driver_binding,
    recognise,
};

#[derive(Default)]
pub(in crate::device_probe) struct Connection {
    #[cfg(all(
        feature = "usb",
        any(target_os = "linux", target_os = "windows"),
        not(test)
    ))]
    pub(in crate::device_probe) standalone:
        Option<line6_devices::transport::usb::variax_interface::Attachment>,
    #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
    paired: Option<(String, u8)>,
    #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
    exact: bool,
    #[cfg(all(feature = "usb", windows, not(test)))]
    pub(in crate::device_probe) podxt:
        Option<line6_devices::transport::usb::podxt_windows::Attachment>,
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

    #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
    pub(in crate::device_probe) fn require_attachment(&mut self) {
        self.exact = true;
    }

    #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
    pub(in crate::device_probe) fn check_attachment(
        &self,
    ) -> Option<super::super::CheckAttachment> {
        let (path, address, standalone_variax) = if let Some(direct) = &self.standalone {
            (&direct.path, direct.address, true)
        } else {
            let (path, address) = self.paired.as_ref()?;
            (path, *address, false)
        };
        Some(super::super::CheckAttachment {
            path: path.clone(),
            address,
            standalone_variax,
        })
    }

    pub(in crate::device_probe) fn enabled(&self) -> bool {
        true
    }

    pub(in crate::device_probe) fn recognise(
        &mut self,
        reader: &dyn OsMetadataSource,
        calls: &mut BackendCalls,
    ) -> Result<(Recognition, UsbCollector), String> {
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        {
            self.standalone = None;
            self.paired = None;
        }
        #[cfg(all(feature = "usb", windows, not(test)))]
        {
            self.podxt = None;
            self.standalone = None;
            if super::super::windows_podxt_check_available() {
                let found = super::super::hardware_gates::run_if_unlocked(
                    super::super::Gate::OsDiscovery,
                    line6_devices::transport::usb::podxt_windows::attachments,
                )?;
                let recognition = match found.as_slice() {
                    [] if crate::windows_usb_available() => None,
                    [] => Some(Recognition::Absent),
                    [only] => {
                        self.podxt = Some(only.clone());
                        Some(Recognition::Recognised {
                            device: UsbDevice {
                                sysfs_name: only.path.clone(),
                                vendor_id: super::super::PODXT_LIVE_USB.0,
                                product_id: super::super::PODXT_LIVE_USB.1,
                                product: Some("PODxt Live".into()),
                                bcd_device: None,
                                interfaces: Vec::new(),
                            },
                            sound_cards: Vec::new(),
                        })
                    }
                    _ => Some(Recognition::Several(found.len())),
                };
                if let Some(recognition) = recognition {
                    calls.os_reads += 1;
                    return Ok((recognition, UsbCollector::Windows));
                }
            }
        }
        #[cfg(all(feature = "usb", target_os = "windows", not(test)))]
        if crate::windows_usb_available() {
            self.standalone = None;
            calls.os_reads += 1;
            return super::super::hardware_gates::run_if_unlocked(
                super::super::Gate::OsDiscovery,
                || {
                    let attachments = super::super::hardware_gates::run_windows_variax_interface(
                        line6_devices::transport::usb::variax_interface::attachments,
                    )?;
                    let recognition =
                        super::super::recognise_standalone(attachments.iter().map(|attachment| {
                            UsbDevice {
                                sysfs_name: attachment.path.clone(),
                                vendor_id: super::super::VARIAX_USB_INTERFACE.0,
                                product_id: super::super::VARIAX_USB_INTERFACE.1,
                                product: Some("Variax USB Interface".into()),
                                bcd_device: None,
                                interfaces: Vec::new(),
                            }
                        }));
                    if recognition.passed() {
                        self.standalone = attachments.into_iter().next();
                    }
                    Ok((recognition, UsbCollector::Windows))
                },
            );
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
            return Ok((direct, reader.collector()));
        }
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        if self.exact
            && let Recognition::Recognised { device, .. } = &paired
        {
            self.paired = reader
                .usb_address(&device.sysfs_name)
                .map(|address| (device.sysfs_name.clone(), address));
        }
        Ok((paired, reader.collector()))
    }

    pub(in crate::device_probe) fn identification_ready(&self, device: &UsbDevice) -> bool {
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "windows"),
            not(test)
        ))]
        if (device.vendor_id, device.product_id) == super::super::VARIAX_USB_INTERFACE {
            return self.standalone.is_some();
        }
        #[cfg(all(feature = "usb", windows, not(test)))]
        if let Some(podxt) = &self.podxt {
            return podxt.path == device.sysfs_name;
        }
        #[cfg(all(feature = "usb", target_os = "linux", not(test)))]
        if self.exact && self.paired.is_none() {
            return false;
        }
        expected_driver_binding(device)
    }

    #[cfg(feature = "usb")]
    pub(in crate::device_probe) fn identify(
        &mut self,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<super::super::IdentityPair, super::super::IdentifyError> {
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "windows"),
            not(test)
        ))]
        if let Some(direct) = &self.standalone {
            return super::super::identify_standalone_for_check(direct, cancelled);
        }
        #[cfg(all(windows, not(test)))]
        if let Some(podxt) = &self.podxt {
            return self.identify_vdi(podxt, cancelled);
        }
        #[cfg(all(target_os = "linux", not(test)))]
        if self.exact {
            let (path, address) = self.paired.as_ref().ok_or_else(|| {
                crate::usb::open_stopped(super::super::IdentityFailure::OpenFailed)
            })?;
            return crate::usb::read_identity_at(cancelled, path, *address);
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
        #[cfg(all(windows, not(test)))]
        if let Some(podxt) = &self.podxt {
            return self.read_vdi_settings(podxt, stopping);
        }
        #[cfg(all(target_os = "linux", not(test)))]
        if self.exact {
            let (path, address) = self
                .paired
                .as_ref()
                .ok_or_else(super::super::host_refusal)?;
            return crate::live_families::read_both_at(path, *address, stopping);
        }
        crate::live_families::read_both(stopping)
    }
}
