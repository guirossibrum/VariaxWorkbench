//! The PODxt Live WinUSB connection used by Rig Check.

use super::super::{DirectUsb, Interface, compare_recovery_attachment};
use super::{FileSource, Link, RouteClass, UsbView, refuse_in_tests};
use line6_devices::{
    device_lock::DeviceLock,
    transport::usb::{UsbInterfaceLink, podxt_windows},
};

pub(super) const PODXT_ROUTE: RouteClass = if podxt_windows::WINDOWS_PODXT_LIVE_USB_LOCKED {
    RouteClass::Unspecified
} else {
    RouteClass::WindowsPodxtUsb
};
pub(super) const VARIAX_ROUTE: RouteClass = RouteClass::Unspecified;

#[derive(Default)]
pub struct RigScope {
    matched: std::cell::OnceCell<(DeviceLock, podxt_windows::Attachment)>,
}

pub(super) struct Connection<'rig> {
    scope: &'rig RigScope,
    usb: DirectUsb<UsbInterfaceLink<&'rig DeviceLock>>,
    inventory: Option<Vec<podxt_windows::Attachment>>,
}

impl<'rig> Connection<'rig> {
    pub(super) fn new(scope: &'rig RigScope) -> Self {
        Self {
            scope,
            usb: DirectUsb::default(),
            inventory: None,
        }
    }

    pub(super) fn podxt(&mut self) -> Result<&mut dyn Link, String> {
        let scope = self.scope;
        if scope.matched.get().is_none() {
            let lock = DeviceLock::acquire().map_err(|error| error.to_string())?;
            let devices = attachments()?;
            let attachment = single_attachment(&devices)?;
            if let Some(previous) = &self.inventory
                && single_attachment(previous)? != attachment
            {
                return Err("The PODxt Live USB attachment changed. Start a new run.".into());
            }
            let _ = scope.matched.set((lock, attachment.clone()));
        }
        let (lock, attachment) = scope.matched.get().expect("rig attachment selected");
        Ok(self.usb.link(
            Interface::Podxt,
            || {
                podxt_windows::open(
                    lock,
                    attachment,
                    podxt_windows::Interface::PodxtMidi,
                    || Ok(()),
                )
            },
            UsbInterfaceLink::finish,
        )?)
    }

    pub(super) fn variax(&mut self) -> Result<&mut dyn Link, String> {
        Err("The current rig route supports PODxt Live checks only.".into())
    }

    pub(super) fn variax_claimed(&self) -> bool {
        false
    }

    pub(super) fn release_variax(&mut self) -> Result<Vec<String>, String> {
        Ok(vec!["The guitar interface was not open.".into()])
    }

    pub(super) fn direct_usb_release_failed(&self) -> bool {
        self.usb.release_failed()
    }

    pub(super) fn finish_direct_usb(&mut self) -> Result<Vec<String>, String> {
        self.usb.release(UsbInterfaceLink::finish)
    }

    pub(super) fn direct_usb_inventory(&mut self) -> Result<UsbView, String> {
        refuse_in_tests()?;
        let devices = attachments()?;
        let view = usb_view(&devices);
        self.inventory = Some(devices);
        Ok(view)
    }

    pub(super) fn verify_recovery_attachment(
        &mut self,
        expected: &UsbView,
        _system: &dyn FileSource,
    ) -> Result<(), String> {
        let baseline = self
            .inventory
            .as_deref()
            .ok_or("No USB attachment from step 0.2.")?;
        let current = attachments()?;
        let device = single_attachment(&current)?;
        if single_attachment(baseline)? != device
            || self
                .scope
                .matched
                .get()
                .is_some_and(|(_, matched)| matched != device)
        {
            return Err(
                "The PODxt Live USB attachment changed since step 0.2. Start a new run.".into(),
            );
        }
        compare_recovery_attachment(expected, &usb_view(&current))
    }
}

fn attachments() -> Result<Vec<podxt_windows::Attachment>, String> {
    use crate::hardware_gates::{Gate, run_if_unlocked};
    run_if_unlocked(Gate::OsDiscovery, podxt_windows::attachments)
}

fn single_attachment(
    devices: &[podxt_windows::Attachment],
) -> Result<&podxt_windows::Attachment, String> {
    match devices {
        [device] => Ok(device),
        [] => Err(super::super::super::connection::ABSENT.into()),
        _ => Err(super::super::super::connection::MORE_THAN_ONE.into()),
    }
}

fn usb_view(devices: &[podxt_windows::Attachment]) -> UsbView {
    use crate::rig_check::computer::UsbDevice;
    let (vendor, product) = crate::device_probe::PODXT_LIVE_USB;
    let devices: Vec<_> = devices
        .iter()
        .map(|device| UsbDevice {
            port: device.path.clone(),
            vendor,
            product,
            name: Some("PODxt Live".into()),
            manufacturer: None,
            serial: None,
            speed: None,
            bus: None,
            address: Some(device.address),
            interfaces: Vec::new(),
            node: None,
        })
        .collect();
    let lines = if devices.is_empty() {
        vec![("PODxt Live USB".into(), "none detected".into())]
    } else {
        devices
            .iter()
            .map(|device| ("PODxt Live USB".into(), device.describe()))
            .collect()
    };
    UsbView {
        inventory_available: true,
        devices,
        lines,
    }
}

pub(super) fn direct_usb_host_devices() -> Vec<crate::rig_check::computer::Line> {
    vec![(
        "Device transport".into(),
        "Direct USB through WinUSB for PODxt Live interface 0.".into(),
    )]
}
