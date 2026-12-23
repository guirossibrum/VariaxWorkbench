//! The exact-generation direct USB route used by Rig Check on macOS.

use super::super::{DirectUsb, Interface};
use super::{FileSource, Link, UsbView, refuse_in_tests};
use line6_devices::{
    device_lock::DeviceLock,
    session::RouteClass,
    transport::usb::{UsbInterfaceLink, macos, macos_inventory},
};

pub(super) const PODXT_ROUTE: RouteClass = RouteClass::MacUsbInterrupt;
pub(super) const VARIAX_ROUTE: RouteClass = RouteClass::MacVariaxViaPodxtUsb;

/// Owns the lease across the run and any restore offered first.
#[derive(Default)]
pub struct RigScope {
    matched: std::cell::OnceCell<LockedAttachment>,
}

struct LockedAttachment {
    lock: DeviceLock,
    attachment: macos::Attachment,
    observed: macos_inventory::ObservedPodxt,
}

pub(super) struct Connection<'rig> {
    scope: &'rig RigScope,
    mac_usb: DirectUsb<UsbInterfaceLink<&'rig DeviceLock>>,
    mac_inventory: Option<Vec<macos_inventory::ObservedPodxt>>,
}

impl<'rig> Connection<'rig> {
    pub(super) fn new(scope: &'rig RigScope) -> Self {
        Self {
            scope,
            mac_usb: DirectUsb::default(),
            mac_inventory: None,
        }
    }

    pub(super) fn podxt(&mut self) -> Result<&mut dyn Link, String> {
        self.open_direct_usb(Interface::Podxt)
    }

    pub(super) fn variax(&mut self) -> Result<&mut dyn Link, String> {
        self.open_direct_usb(Interface::Variax)
    }

    pub(super) fn variax_claimed(&self) -> bool {
        self.mac_usb.active() == Some(Interface::Variax)
    }

    pub(super) fn release_variax(&mut self) -> Result<Vec<String>, String> {
        if self.variax_claimed() {
            return self.finish_direct_usb();
        }
        Ok(vec!["The guitar interface was not open.".into()])
    }

    pub(super) fn finish_direct_usb(&mut self) -> Result<Vec<String>, String> {
        self.mac_usb.release(UsbInterfaceLink::finish)
    }

    pub(super) fn direct_usb_release_failed(&self) -> bool {
        self.mac_usb.release_failed()
    }

    pub(super) fn direct_usb_inventory(&mut self) -> Result<UsbView, String> {
        use crate::rig_check::computer::other::{MacUsbAttachment, mac_usb_view};

        refuse_in_tests()?;
        let devices = macos_inventory::inventory()?;
        let view =
            mac_usb_view(
                devices
                    .iter()
                    .enumerate()
                    .map(|(index, device)| MacUsbAttachment {
                        route: device.route(),
                        location_id: device.location_id,
                        address: device.address,
                        readiness: macos::passive_readiness_message(
                            macos_inventory::assess_candidate(&devices, index).err(),
                        ),
                    }),
            );
        self.mac_inventory = Some(devices);
        Ok(view)
    }

    pub(super) fn verify_recovery_attachment(
        &mut self,
        _expected: &UsbView,
        _system: &dyn FileSource,
    ) -> Result<(), String> {
        // Keep the original step 0.2 inventory. A fresh reporting scan would
        // replace it and discard the registry generation used for recovery.
        let baseline = self
            .mac_inventory
            .as_deref()
            .ok_or("No USB attachment from step 0.2.")?;
        let current = macos_inventory::inventory()?;
        if macos::single_podxt(baseline)?.matches_generation(macos::single_podxt(&current)?) {
            return Ok(());
        }
        Err("The PODxt Live USB attachment changed since step 0.2. Start a new run.".into())
    }

    fn open_direct_usb(&mut self, side: Interface) -> Result<&mut dyn Link, String> {
        let scope = self.scope;
        if scope.matched.get().is_none() {
            let lock = DeviceLock::acquire().map_err(|error| error.to_string())?;
            let devices = macos_inventory::inventory()?;
            let observed = macos::single_podxt(&devices)?;
            if let Some(previous) = &self.mac_inventory {
                let expected = macos::single_podxt(previous)?;
                if !expected.matches_generation(observed) {
                    return Err("The PODxt Live USB attachment changed. Start a new run.".into());
                }
            }
            let attachment = macos_inventory::connection_candidate(&devices, 0)
                .map_err(|reason| macos::passive_readiness_message(Some(reason)))?;
            use crate::hardware_gates::{Gate, run_if_unlocked};
            run_if_unlocked(Gate::OsDiscovery, || {
                run_if_unlocked(Gate::IdentityRequest, || {
                    macos::activate_for_identity(
                        &lock,
                        observed.registry_id,
                        &attachment,
                        || Ok(()),
                    )
                })
            })?;
            let _ = scope.matched.set(LockedAttachment {
                lock,
                attachment,
                observed: observed.clone(),
            });
        }
        let matched = scope
            .matched
            .get()
            .expect("rig lock and attachment selected");
        let spec = match side {
            Interface::Podxt => macos::PODXT_MIDI,
            Interface::Variax => line6_devices::transport::usb::VARIAX_VIA_PODXT_LIVE,
        };
        Ok(self.mac_usb.link(
            side,
            || {
                macos::open_ready_attachment(
                    &matched.lock,
                    spec,
                    matched.observed.registry_id,
                    &matched.attachment,
                    || Ok(()),
                )
            },
            UsbInterfaceLink::finish,
        )?)
    }
}
