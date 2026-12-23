//! Where device links come from: the practice rig or the real rig.
//!
//! The shared family procedures use these links through the same sessions
//! on both platforms.

use super::catalogue::StepId;
use super::computer::{FileSource, UsbView, linux};
use super::diagnostics::{self, Procedure, Route};
use super::practice::{SimLink, SimRig, UserAction};
use super::record::Mode;
use line6_devices::session::{Link, RouteClass, Stage, observe_boundary};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

#[cfg(any(test, all(any(target_os = "macos", windows), feature = "usb")))]
mod direct_usb;
#[cfg(any(test, all(any(target_os = "macos", windows), feature = "usb")))]
pub(super) use direct_usb::{DirectUsb, Interface};
mod native;
pub use native::{RealPort, RigScope};
pub(super) const DEVICE_ROUTE_COMPILED: bool = native::DEVICE_ROUTE_COMPILED;

pub(super) fn device_notice() -> Option<&'static str> {
    #[cfg(all(windows, feature = "usb", not(test)))]
    return (!DEVICE_ROUTE_COMPILED).then_some(crate::PODXT_USB_UNAVAILABLE);
    #[cfg(not(all(windows, feature = "usb", not(test))))]
    crate::offline_device_notice()
}

pub trait RigPort {
    fn mode(&self) -> Mode;
    /// The PODxt Live MIDI link, opened on first use by an approved step.
    fn podxt(&mut self, step: StepId) -> Result<&mut dyn Link, String>;
    /// Select a single standalone interface when there is no PODxt Live.
    fn select_standalone_variax(&mut self, _step: StepId) -> Result<bool, String> {
        Ok(false)
    }
    fn standalone_variax_available(&self) -> bool {
        false
    }
    fn standalone_variax_selected(&self) -> bool {
        false
    }
    /// The guitar interface, claimed on first use.
    fn variax(&mut self, step: StepId) -> Result<&mut dyn Link, String>;
    /// Whether the guitar interface is currently claimed by Rig Check.
    fn variax_claimed(&self) -> bool;
    /// Give the guitar interface back to the operating system and report the
    /// driver binding afterwards.
    fn release_variax(&mut self) -> Result<Vec<String>, String>;
    fn direct_usb(&self) -> bool {
        false
    }
    fn variax_supported(&self) -> bool {
        true
    }
    fn direct_usb_host_devices(&self) -> Vec<super::computer::Line> {
        super::computer::other::mac_host_devices(&super::computer::other::SystemCommands, true)
    }
    fn direct_usb_release_failed(&self) -> bool {
        false
    }
    fn finish_direct_usb(&mut self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    fn direct_usb_inventory(&mut self) -> Result<super::computer::UsbView, String> {
        Err("No direct USB inventory for this port.".into())
    }
    /// Check the attachment recorded by 0.2 under the run's device ownership.
    fn verify_recovery_attachment(&mut self, expected: &UsbView) -> Result<(), String> {
        let current = if self.direct_usb() {
            self.direct_usb_inventory()?
        } else {
            linux::usb(&*self.system(), "")
        };
        compare_recovery_attachment(expected, &current)
    }
    /// The computer's own files for steps 0.1, 0.2 and 8.1 (read-only).
    fn system(&self) -> Box<dyn FileSource + '_>;
    /// The libusb version this build links, if any.
    fn libusb(&self) -> String {
        super::computer::libusb_version()
    }
    /// Practice only: what the simulated person does during a guided step.
    fn user_acts(&mut self, _action: UserAction, _after: Duration) {}
    /// Practice only: the simulated rig.
    fn simulation(&self) -> Option<Rc<RefCell<SimRig>>> {
        None
    }
}

fn compare_recovery_attachment(expected: &UsbView, current: &UsbView) -> Result<(), String> {
    let prior = expected.podxt_lives();
    let now = current.podxt_lives();
    match (prior.as_slice(), now.as_slice()) {
        ([prior], [now])
            if prior.address.is_some()
                && prior.port == now.port
                && prior.bus == now.bus
                && prior.address == now.address
                && prior.serial == now.serial =>
        {
            Ok(())
        }
        _ => Err("The PODxt Live USB attachment changed since step 0.2. Start a new run.".into()),
    }
}

pub(super) fn variax_route(port: &dyn RigPort) -> Route {
    if port.standalone_variax_selected() {
        Route::StandaloneUsb
    } else if port.direct_usb() {
        Route::DirectUsb
    } else if port.mode() == Mode::Practice || cfg!(feature = "usb") {
        Route::RelayedUsb
    } else {
        Route::Unavailable
    }
}

/// Keep logical RigPort boundaries visible for fake links as well as native
/// links. Native transport observations supply their own more specific route.
fn boundary<T>(
    procedure: Procedure,
    route: Route,
    stage: Stage,
    run: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    diagnostics::device(procedure, route, || {
        observe_boundary(RouteClass::Unspecified, stage, run)
    })
}

pub(super) fn claim_variax(port: &mut dyn RigPort, step: StepId) -> Result<&mut dyn Link, String> {
    let route = variax_route(port);
    if port.variax_claimed() {
        return diagnostics::device(Procedure::ReuseClaim, route, || port.variax(step));
    }
    boundary(Procedure::Claim, route, Stage::Open, || port.variax(step))
}

pub(super) fn checked_variax_release(port: &mut dyn RigPort) -> Result<Vec<String>, String> {
    let route = variax_route(port);
    boundary(Procedure::Release, route, Stage::Release, || {
        port.release_variax()
    })
}

pub(super) fn checked_direct_release(port: &mut dyn RigPort) -> Result<Vec<String>, String> {
    boundary(Procedure::Release, Route::DirectUsb, Stage::Release, || {
        port.finish_direct_usb()
    })
}

/// Finish the last claimed interface even if the return procedure failed.
pub(super) fn finish_direct_usb(
    port: &mut dyn RigPort,
    rec: &mut super::record::StepRecord,
    result: Result<(), String>,
) -> Result<(), String> {
    finish_usb(port, rec, result, checked_direct_release)
}

pub(super) fn finish_usb(
    port: &mut dyn RigPort,
    rec: &mut super::record::StepRecord,
    result: Result<(), String>,
    release: fn(&mut dyn RigPort) -> Result<Vec<String>, String>,
) -> Result<(), String> {
    match release(port) {
        Ok(lines) => {
            for line in lines {
                rec.show(format!("Rig: {line}"));
            }
            result
        }
        Err(error) => {
            rec.show(format!("Rig: USB cleanup failed: {error}"));
            Err(result.err().map_or_else(
                || error.clone(),
                |previous| format!("{previous} USB cleanup failed: {error}"),
            ))
        }
    }
}

pub struct PracticePort {
    rig: Rc<RefCell<SimRig>>,
    podxt: Option<SimLink>,
    variax: Option<SimLink>,
    standalone: bool,
    #[cfg(test)]
    windows_standalone: bool,
    #[cfg(test)]
    variax_route: line6_devices::session::RouteClass,
}

impl PracticePort {
    pub fn new(rig: Rc<RefCell<SimRig>>) -> Self {
        Self {
            rig,
            podxt: None,
            variax: None,
            standalone: false,
            #[cfg(test)]
            windows_standalone: false,
            #[cfg(test)]
            variax_route: line6_devices::session::RouteClass::Unspecified,
        }
    }
}

#[cfg(test)]
impl PracticePort {
    pub(super) fn use_standalone_interface(&mut self) {
        self.standalone = true;
    }

    pub(super) fn use_windows_standalone_interface(&mut self) {
        self.set_variax_route(line6_devices::session::RouteClass::WindowsVariaxUsbInterface);
    }

    pub(super) fn set_variax_route(&mut self, route: line6_devices::session::RouteClass) {
        self.variax_route = route;
        self.windows_standalone =
            route == line6_devices::session::RouteClass::WindowsVariaxUsbInterface;
        self.standalone = route.is_variax_usb_interface() && !self.windows_standalone;
    }
}

impl RigPort for PracticePort {
    #[cfg(test)]
    fn standalone_variax_available(&self) -> bool {
        self.windows_standalone
    }

    fn select_standalone_variax(&mut self, _step: StepId) -> Result<bool, String> {
        #[cfg(test)]
        if self.windows_standalone {
            let podxt_present = !self.rig.borrow().faults.podxt_absent;
            self.standalone =
                super::connection::select_windows_standalone(Ok(podxt_present), || Ok(true))?;
        }
        Ok(self.standalone)
    }

    fn standalone_variax_selected(&self) -> bool {
        self.standalone
    }

    fn mode(&self) -> Mode {
        Mode::Practice
    }

    fn podxt(&mut self, _step: StepId) -> Result<&mut dyn Link, String> {
        if self.rig.borrow().faults.podxt_absent {
            return Err("No PODxt Live on USB.".into());
        }
        let rig = &self.rig;
        Ok(self.podxt.get_or_insert_with(|| SimLink::podxt(rig)))
    }

    fn variax(&mut self, _step: StepId) -> Result<&mut dyn Link, String> {
        {
            let faults = &self.rig.borrow().faults;
            if faults.podxt_absent && !self.standalone {
                return Err("Expected one USB device 0e41:4650, found 0.".into());
            }
            if faults.interface_busy {
                return Err("claim interface 1: Resource busy".into());
            }
            if faults.permission_denied {
                return Err("open: Access denied (insufficient permissions)".into());
            }
        }
        {
            let mut rig = self.rig.borrow_mut();
            rig.variax_claimed = true;
            rig.driver_bound = false;
        }
        let rig = &self.rig;
        #[cfg(test)]
        {
            let route = self.variax_route;
            Ok(self
                .variax
                .get_or_insert_with(|| SimLink::variax_on(rig, route)))
        }
        #[cfg(not(test))]
        {
            Ok(self.variax.get_or_insert_with(|| SimLink::variax(rig)))
        }
    }

    fn variax_claimed(&self) -> bool {
        self.variax.is_some()
    }

    fn release_variax(&mut self) -> Result<Vec<String>, String> {
        let was_claimed = self.variax.take().is_some();
        let mut rig = self.rig.borrow_mut();
        rig.variax_claimed = false;
        if was_claimed {
            rig.driver_bound = !rig.faults.driver_not_returned;
        }
        if rig.driver_bound {
            Ok(vec![
                "Guitar interface released.".into(),
                "Interface 1 driver: snd-usb-variax (expected).".into(),
            ])
        } else {
            Err("Driver not returned: interface 1 has no driver after one retry. Unplug and replug the PODxt Live USB cable, or use Refresh guitar in Variax Workbench.".into())
        }
    }

    fn user_acts(&mut self, action: UserAction, after: Duration) {
        self.rig.borrow_mut().user_acts(action, after);
    }

    fn system(&self) -> Box<dyn FileSource + '_> {
        let rig = self.rig.borrow();
        let podxt_listed = !rig.faults.podxt_absent;
        #[cfg(test)]
        let podxt_listed = podxt_listed && !self.windows_standalone;
        Box::new(linux::synthetic_machine(podxt_listed, rig.driver_bound))
    }

    fn libusb(&self) -> String {
        "1.0.0 (simulated)".into()
    }

    fn simulation(&self) -> Option<Rc<RefCell<SimRig>>> {
        Some(self.rig.clone())
    }
}

struct Borrowed<'a>(&'a dyn FileSource);

impl FileSource for Borrowed<'_> {
    fn read(&self, path: &str) -> Option<String> {
        self.0.read(path)
    }
    fn link_name(&self, path: &str) -> Option<String> {
        self.0.link_name(path)
    }
    fn directory_entries(&self, dir: &str) -> Option<Vec<String>> {
        self.0.directory_entries(dir)
    }
    fn mode(&self, path: &str) -> Option<(u32, u32, u32)> {
        self.0.mode(path)
    }
}
