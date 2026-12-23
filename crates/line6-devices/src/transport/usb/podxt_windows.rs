//! Scoped WinUSB access to the PODxt Live interrupt interfaces.

#[cfg(any(test, windows))]
use super::{InterfaceSpec, VARIAX_VIA_PODXT_LIVE, podxt};
use crate::session::RouteClass;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interface {
    PodxtMidi,
    Variax,
}

impl Interface {
    /// Route reported by the link when this interface is opened.
    pub fn route_class(self) -> RouteClass {
        match self {
            Self::PodxtMidi => RouteClass::WindowsPodxtUsb,
            Self::Variax => RouteClass::WindowsVariaxViaPodxtUsb,
        }
    }

    #[cfg(any(test, windows))]
    fn profile(self) -> (InterfaceSpec, RouteClass) {
        let spec = match self {
            Self::PodxtMidi => podxt::SPEC,
            Self::Variax => VARIAX_VIA_PODXT_LIVE,
        };
        (spec, self.route_class())
    }
}

#[cfg(windows)]
pub use super::WINDOWS_PODXT_LIVE_USB_LOCKED;
#[cfg(windows)]
pub use native::{Attachment, attachments, open};

#[cfg(windows)]
mod native {
    use super::super::{UsbInterfaceLink, variax_windows};
    use super::{Interface, podxt};
    use crate::{
        device_lock::DeviceLock,
        session::{Stage, observe_boundary},
    };

    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Attachment {
        pub path: String,
        pub address: u8,
        pub epoch: u64,
    }

    fn check_available() -> Result<(), String> {
        if crate::transport::TEST_DEVICE_ACCESS_DISABLED {
            return Err(crate::transport::TEST_DEVICE_REFUSAL.into());
        }
        if super::WINDOWS_PODXT_LIVE_USB_LOCKED {
            return Err("PODxt Live WinUSB access is disabled in this build.".into());
        }
        Ok(())
    }

    fn attachment(device: &rusb::Device<rusb::GlobalContext>, epoch: u32) -> Option<Attachment> {
        let descriptor = device.device_descriptor().ok()?;
        let spec = podxt::SPEC;
        if (descriptor.vendor_id(), descriptor.product_id()) != (spec.vendor, spec.product) {
            return None;
        }
        let ports = device.port_numbers().ok()?;
        if ports.is_empty() {
            return None;
        }
        Some(Attachment {
            path: super::super::attachment_path(device.bus_number(), &ports),
            address: device.address(),
            epoch: variax_windows::selection(epoch, device.winusb_devinst(), spec.product)?,
        })
    }

    pub fn attachments() -> Result<Vec<Attachment>, String> {
        check_available()?;
        let epoch = variax_windows::begin()?;
        let devices =
            super::super::enumerate_devices(|error| format!("PODxt Live USB inventory: {error}"))?;
        let found = devices
            .iter()
            .filter_map(|device| attachment(&device, epoch))
            .collect();
        variax_windows::check(variax_windows::bind(epoch, 0))?;
        Ok(found)
    }

    /// Open one interrupt interface. The caller holds the rig lease through release.
    pub fn open<'rig>(
        rig: &'rig DeviceLock,
        expected: &Attachment,
        interface: Interface,
        before_claim: impl FnOnce() -> Result<(), String>,
    ) -> Result<UsbInterfaceLink<&'rig DeviceLock>, String> {
        check_available()?;
        if interface == Interface::Variax && super::super::WINDOWS_VARIAX_VDI_LOCKED {
            return Err("Variax over PODxt Live VDI is disabled in this Windows build.".into());
        }
        let (spec, route) = interface.profile();
        observe_boundary(route, Stage::Open, || {
            let epoch = variax_windows::begin()?;
            variax_windows::check(expected.epoch)?;
            let devices = super::super::enumerate_devices(|error| {
                format!("PODxt Live USB inventory: {error}")
            })?;
            let mut matches = devices
                .iter()
                .filter(|device| attachment(device, epoch).as_ref() == Some(expected));
            let device = matches.next().ok_or("The PODxt Live attachment changed.")?;
            if matches.next().is_some() {
                return Err("The PODxt Live attachment is ambiguous.".into());
            }
            podxt::verify_descriptor(&device, spec)?;
            variax_windows::check(expected.epoch)?;
            let mut link = UsbInterfaceLink::open_handle(spec, &device, rig)?;
            link.route = route;
            link.windows_epoch = Some(expected.epoch);
            before_claim()?;
            link.prepare_checked(|link| {
                link.check_windows_epoch()?;
                link.prepare()?;
                link.check_windows_epoch()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn windows_podxt_claims_expected_alternate_and_releases_after_failure() {
        for (interface, number, endpoints) in [
            (Interface::PodxtMidi, 0, (0x03, 0x84)),
            (Interface::Variax, 1, (0x05, 0x86)),
        ] {
            let (spec, route) = interface.profile();
            assert_eq!((spec.interface, spec.altsetting), (number, 1));
            assert_eq!((spec.endpoint_out, spec.endpoint_in), endpoints);
            assert_eq!(spec.packet, 16);

            let events = RefCell::new(Vec::new());
            let result = super::super::checked_prepare(
                false,
                |claimed| {
                    super::super::prepare_interface(
                        route,
                        claimed,
                        || {
                            events.borrow_mut().push("claim");
                            Ok(())
                        },
                        || {
                            events.borrow_mut().push("alternate");
                            Err("attachment changed".into())
                        },
                    )
                },
                |claimed| {
                    assert!(*claimed);
                    events.borrow_mut().push("release");
                    Ok(())
                },
            );
            assert_eq!(result, Err("attachment changed".into()));
            assert_eq!(events.into_inner(), ["claim", "alternate", "release"]);
        }
    }
}
