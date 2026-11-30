use crate::editor::{detection::DeviceKey, tabs::DeviceTab};

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) key: DeviceKey,
    pub(super) path: String,
    pub(super) address: u8,
    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    pub(super) held: Option<std::sync::Arc<super::held::Held>>,
    #[cfg(any(target_os = "linux", target_os = "macos", test))]
    pub(super) command_trace: Option<super::diagnostics::Operation>,
    #[cfg(any(test, target_os = "linux", target_os = "macos"))]
    pub(super) companion:
        Option<std::sync::Arc<crate::editor::detection::variax_companion::Dispatch>>,
}

impl Attachment {
    pub(super) fn diagnostic_route(&self) -> variax_workbench::session_log::ConnectionRoute {
        self.route_class().into()
    }

    pub(super) fn route_class(&self) -> line6_devices::session::RouteClass {
        use line6_devices::session::RouteClass;

        if self.key.attachment.standalone_variax {
            return if self.key.attachment.usb_registry_id().is_some() {
                RouteClass::MacVariaxUsbInterface
            } else {
                RouteClass::LinuxVariaxUsbInterface
            };
        }
        if self.key.attachment.usb_registry_id().is_some() {
            RouteClass::MacVariaxViaPodxtUsb
        } else if cfg!(target_os = "linux") {
            RouteClass::LinuxVariaxViaPodxtUsb
        } else {
            RouteClass::Unspecified
        }
    }

    pub(super) fn current_for_companion(&self) -> bool {
        #[cfg(any(test, target_os = "linux", target_os = "macos"))]
        if let Some(companion) = &self.companion {
            return companion.is_current(&self.key);
        }
        true
    }

    #[cfg(all(target_os = "linux", not(test)))]
    pub(super) fn open_checked<'rig>(
        &self,
        rig: &'rig line6_devices::device_lock::DeviceLock,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<
        line6_devices::transport::usb::UsbInterfaceLink<
            &'rig line6_devices::device_lock::DeviceLock,
        >,
        OpenFailure,
    > {
        use line6_devices::transport::usb::UsbInterfaceLink;
        use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

        if self.key.attachment.standalone_variax {
            return variax_workbench::usb::check_variax_interface(
                rig,
                (&self.path, self.address),
                self.key.attachment.usb_registry_id(),
                cancelled,
            )
            .map_err(|message| OpenFailure {
                cleanup_uncertain: message.contains(" Cleanup: "),
                message,
            });
        }
        let mut allowed_claim = false;
        let opened = run_if_unlocked(Gate::OsDiscovery, || {
            run_if_unlocked(Gate::IdentityRequest, || {
                UsbInterfaceLink::open_variax_attachment_borrowed_checked(
                    &self.path,
                    self.address,
                    rig,
                    || {
                        if cancelled() || !self.current_for_companion() {
                            return Err(
                                "The verified Variax attachment changed before interface 1 claim."
                                    .into(),
                            );
                        }
                        allowed_claim = true;
                        Ok(())
                    },
                )
            })
        });
        opened.map_err(|message| OpenFailure {
            message,
            cleanup_uncertain: allowed_claim,
        })
    }

    #[cfg(all(target_os = "macos", not(test)))]
    pub(super) fn open_checked<'rig>(
        &self,
        rig: &'rig line6_devices::device_lock::DeviceLock,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<
        line6_devices::transport::usb::UsbInterfaceLink<
            &'rig line6_devices::device_lock::DeviceLock,
        >,
        OpenFailure,
    > {
        use line6_devices::transport::usb::macos::{self, open_ready_variax_before_claim};
        use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

        if self.key.attachment.standalone_variax {
            return variax_workbench::usb::check_variax_interface(
                rig,
                (&self.path, self.address),
                self.key.attachment.usb_registry_id(),
                cancelled,
            )
            .map_err(|message| OpenFailure {
                cleanup_uncertain: message.contains(" Cleanup: "),
                message,
            });
        }
        let verify_linked = || -> Result<(), String> {
            if cancelled() || !self.current_for_companion() {
                return Err(
                    "The verified Variax attachment changed before interface 1 claim.".into(),
                );
            }
            Ok(())
        };
        let opened = run_if_unlocked(Gate::OsDiscovery, || {
            run_if_unlocked(Gate::IdentityRequest, || {
                verify_linked()?;
                let registry_id = self
                    .key
                    .attachment
                    .usb_registry_id()
                    .ok_or("The verified Variax USB registry generation is unavailable.")?;
                let expected = macos::Attachment {
                    path: self.path.clone(),
                    address: self.address,
                };
                open_ready_variax_before_claim(rig, registry_id, &expected, verify_linked)
            })
        });
        opened.map_err(|message| OpenFailure {
            cleanup_uncertain: message.contains(" Cleanup: "),
            message,
        })
    }

    pub(super) fn verified(device: &DeviceTab) -> Option<Self> {
        let (path, address) = device.verified_attachment()?;
        Some(Self {
            key: device.device.key.clone(),
            path: path.into(),
            address,
            #[cfg(any(target_os = "linux", target_os = "macos", test))]
            held: None,
            #[cfg(any(target_os = "linux", target_os = "macos", test))]
            command_trace: None,
            #[cfg(any(test, target_os = "linux", target_os = "macos"))]
            companion: device.device.variax_companion.clone(),
        })
    }
}

impl PartialEq for Attachment {
    fn eq(&self, other: &Self) -> bool {
        if self.key != other.key {
            return false;
        }
        #[cfg(any(test, target_os = "linux", target_os = "macos"))]
        if self.key.attachment.usb_registry_id().is_some() {
            return self.companion.is_some() == other.companion.is_some();
        }
        true
    }
}

impl Eq for Attachment {}

#[cfg(all(any(target_os = "linux", target_os = "macos"), not(test)))]
pub(super) struct OpenFailure {
    pub(super) message: String,
    pub(super) cleanup_uncertain: bool,
}
