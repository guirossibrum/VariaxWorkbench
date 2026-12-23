//! A standalone interface selected for this run under the shared rig lease.

use super::{Link, StepId};
use crate::hardware_gates::{Gate, run_if_unlocked};
use line6_devices::{
    device_lock::DeviceLock,
    transport::usb::{UsbInterfaceLink, variax_interface},
};
use std::cell::OnceCell;

pub(super) struct Standalone<'rig> {
    lease: &'rig OnceCell<DeviceLock>,
    attachment: Option<variax_interface::Attachment>,
    link: Option<UsbInterfaceLink<&'rig DeviceLock>>,
    release_error: Option<String>,
}

impl<'rig> Standalone<'rig> {
    pub(super) fn new(lease: &'rig OnceCell<DeviceLock>) -> Self {
        Self {
            lease,
            attachment: None,
            link: None,
            release_error: None,
        }
    }

    pub(super) fn select(&mut self) -> Result<bool, String> {
        if self.selected() {
            return Ok(true);
        }
        let discover = || run_if_unlocked(Gate::OsDiscovery, variax_interface::attachments);
        #[cfg(windows)]
        let attachments = crate::hardware_gates::run_windows_variax_interface(|| {
            let podxt_present = run_if_unlocked(
                Gate::OsDiscovery,
                line6_devices::transport::windows_inventory::inventory,
            )
            .map(|devices| {
                devices
                    .iter()
                    .any(|device| device.product == crate::device_probe::PODXT_LIVE_USB.1)
            });
            // A locked or unbound PODxt WinUSB route does not supply a
            // complete inventory. Confirm absence through passive USB metadata.
            super::super::super::connection::select_windows_standalone(podxt_present, discover)
        })?;
        #[cfg(not(windows))]
        let attachments = discover()?;
        match attachments.len() {
            0 => Ok(false),
            1 => {
                if self.lease.get().is_none() {
                    let lease = DeviceLock::acquire().map_err(|error| error.to_string())?;
                    let _ = self.lease.set(lease);
                }
                self.attachment = attachments.into_iter().next();
                Ok(true)
            }
            _ => Err(
                "More than one Variax USB Interface is connected. Disconnect the others.".into(),
            ),
        }
    }

    pub(super) fn selected(&self) -> bool {
        self.attachment.is_some()
    }

    pub(super) fn claimed(&self) -> bool {
        self.link.is_some()
    }

    pub(super) fn release_failed(&self) -> bool {
        self.release_error.is_some()
    }

    pub(super) fn link(&mut self, step: StepId) -> Result<&mut dyn Link, String> {
        if let Some(error) = &self.release_error {
            return Err(error.clone());
        }
        if self.link.is_none() {
            let attachment = self
                .attachment
                .as_ref()
                .ok_or("No Variax USB Interface selected.")?;
            let lease = self
                .lease
                .get()
                .ok_or("No rig lease for the Variax USB Interface.")?;
            let location = (attachment.path.as_str(), attachment.address);
            let registry_id = attachment.registry_id;
            let link = if step == StepId(1, 2) {
                crate::usb::open_variax_interface(lease, location, registry_id, || false)
            } else {
                crate::usb::check_variax_interface(lease, location, registry_id, || false)
            }?;
            self.link = Some(link);
        }
        Ok(self.link.as_mut().expect("opened above"))
    }

    pub(super) fn release(&mut self) -> Result<Vec<String>, String> {
        if let Some(error) = &self.release_error {
            return Err(error.clone());
        }
        let Some(mut link) = self.link.take() else {
            return Ok(Vec::new());
        };
        if let Err(error) = link.finish() {
            let error = format!("Variax USB Interface release failed: {error}");
            self.release_error = Some(error.clone());
            return Err(error);
        }
        Ok(vec!["Variax USB Interface released.".into()])
    }
}
