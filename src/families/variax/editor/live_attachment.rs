use crate::editor::{detection::DeviceKey, tabs::DeviceTab};

#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) key: DeviceKey,
    pub(super) path: String,
    pub(super) address: u8,
    pub(super) variax_500: bool,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
    pub(super) held: Option<std::sync::Arc<super::held::Held>>,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
    pub(super) command_trace: Option<super::diagnostics::Operation>,
    #[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) companion:
        Option<std::sync::Arc<crate::editor::detection::variax_companion::Dispatch>>,
}

impl Attachment {
    pub(super) fn diagnostic_route(&self) -> variax_workbench::session_log::ConnectionRoute {
        self.route_class().into()
    }

    pub(super) fn route_class(&self) -> line6_devices::session::RouteClass {
        self.key.attachment.routes.variax
    }

    pub(super) fn current_for_companion(&self) -> bool {
        #[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
        if let Some(companion) = &self.companion {
            return companion.is_current(&self.key);
        }
        true
    }

    #[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn direct_fallback_safe(&self) -> bool {
        self.companion
            .as_ref()
            .is_none_or(|companion| companion.direct_fallback_safe(&self.key))
    }

    #[cfg(all(
        not(test),
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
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
        self.open_checked_with_route(rig, cancelled, false)
    }

    #[cfg(all(
        not(test),
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    pub(super) fn open_direct_checked<'rig>(
        &self,
        rig: &'rig line6_devices::device_lock::DeviceLock,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<
        line6_devices::transport::usb::UsbInterfaceLink<
            &'rig line6_devices::device_lock::DeviceLock,
        >,
        OpenFailure,
    > {
        self.open_checked_with_route(rig, cancelled, true)
    }

    #[cfg(all(not(test), any(target_os = "linux", windows)))]
    pub(super) fn open_scoped_sync<'rig>(
        &self,
        rig: &'rig line6_devices::device_lock::DeviceLock,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<
        line6_devices::transport::usb::UsbInterfaceLink<
            &'rig line6_devices::device_lock::DeviceLock,
        >,
        String,
    > {
        #[cfg(target_os = "linux")]
        if !self.key.attachment.standalone_variax {
            return variax_workbench::usb::open_variax_bridge_borrowed(
                rig,
                (&self.path, self.address),
            );
        }
        self.open_direct_checked(rig, cancelled)
            .map_err(|error| error.message)
    }

    #[cfg(all(
        not(test),
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    fn open_checked_with_route<'rig>(
        &self,
        rig: &'rig line6_devices::device_lock::DeviceLock,
        cancelled: &dyn Fn() -> bool,
        direct: bool,
    ) -> Result<
        line6_devices::transport::usb::UsbInterfaceLink<
            &'rig line6_devices::device_lock::DeviceLock,
        >,
        OpenFailure,
    > {
        use line6_devices::transport::usb::variax_editor;
        use variax_workbench::hardware_gates::{Gate, run_if_unlocked};

        if self.key.attachment.standalone_variax {
            return variax_workbench::usb::check_variax_interface(
                rig,
                (&self.path, self.address),
                self.key.attachment.usb_attachment_token(),
                cancelled,
            )
            .map_err(|message| OpenFailure {
                cleanup_uncertain: message.contains(" Cleanup: "),
                message,
            });
        }
        run_if_unlocked(Gate::OsDiscovery, || {
            run_if_unlocked(Gate::IdentityRequest, || {
                Ok(variax_editor::open_checked(
                    rig,
                    &self.path,
                    self.address,
                    self.key.attachment.usb_attachment_token(),
                    || {
                        if cancelled()
                            || !self.current_for_companion()
                            || (direct && !self.direct_fallback_safe())
                        {
                            return Err(
                                "The verified Variax attachment changed before interface 1 claim."
                                    .into(),
                            );
                        }
                        Ok(())
                    },
                ))
            })
        })
        .map_err(|message| OpenFailure {
            message,
            cleanup_uncertain: false,
        })?
    }

    pub(super) fn verified(device: &DeviceTab) -> Option<Self> {
        let location = device.verified_attachment()?;
        Some(Self::from_location(device, location, false))
    }

    pub(super) fn live_edit(device: &DeviceTab) -> Option<Self> {
        Self::verified_or_500(device, |notice| notice.variax_500_live_edit_allowed())
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
    pub(super) fn string_volume(device: &DeviceTab) -> Option<Self> {
        Self::verified_or_500(device, |notice| notice.variax_500_string_volume_allowed())
    }

    pub(super) fn write_selected(device: &DeviceTab) -> Option<Self> {
        Self::verified_or_500(device, |notice| notice.variax_500_write_selected_allowed())
    }

    pub(super) fn editor_connection(device: &DeviceTab) -> Option<Self> {
        Self::live_edit(device).or_else(|| Self::write_selected(device))
    }

    fn verified_or_500(
        device: &DeviceTab,
        permits_500: impl FnOnce(variax_workbench::firmware_notice::FirmwareNotice) -> bool,
    ) -> Option<Self> {
        Self::verified(device).or_else(|| {
            device
                .guitar_firmware_notice()
                .filter(|notice| permits_500(*notice))?;
            let location = device.device.key.attachment.usb_location()?;
            Some(Self::from_location(device, location, true))
        })
    }

    fn from_location(device: &DeviceTab, (path, address): (&str, u8), variax_500: bool) -> Self {
        Self {
            key: device.device.key.clone(),
            path: path.into(),
            address,
            variax_500,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
            held: None,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows", test))]
            command_trace: None,
            #[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
            companion: device.device.variax_companion.clone(),
        }
    }
}

impl PartialEq for Attachment {
    fn eq(&self, other: &Self) -> bool {
        if self.key != other.key || self.variax_500 != other.variax_500 {
            return false;
        }
        #[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
        if self.key.attachment.usb_registry_id().is_some() {
            return self.companion.is_some() == other.companion.is_some();
        }
        true
    }
}

impl Eq for Attachment {}

#[cfg(all(
    not(test),
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
pub(super) use line6_devices::transport::usb::variax_editor::OpenFailure;

#[cfg(test)]
mod tests {
    use super::Attachment;
    use crate::editor::variax_panel::refresh::tests::{
        verified_rig_with_registry_id, verified_tab_for,
    };
    use line6_devices::session::RouteClass;
    use variax_workbench::session_log::ConnectionRoute;

    #[test]
    fn editor_reads_route_from_attachment_without_registry_id() {
        let mut tab = verified_tab_for(&mut verified_rig_with_registry_id(None));
        assert_eq!(tab.device.key.attachment.usb_registry_id(), None);
        for (route, expected) in [
            (RouteClass::Unspecified, ConnectionRoute::Unspecified),
            (
                RouteClass::WindowsVariaxViaPodxtUsb,
                ConnectionRoute::WindowsVariaxViaPodxtUsb,
            ),
        ] {
            tab.device.key.attachment.routes.variax = route;
            let attachment = Attachment::verified(&tab).unwrap();
            assert_eq!(attachment.route_class(), route);
            assert_eq!(attachment.diagnostic_route(), expected);
        }
    }
}
