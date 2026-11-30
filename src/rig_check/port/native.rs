//! Shared Rig Check admission and the native adapter selected by this build.

use super::{Borrowed, RigPort};
use crate::rig_check::{
    approvals,
    catalogue::StepId,
    computer::{FileSource, MemFs, RootFs, UsbView},
    record::Mode,
};
use line6_devices::session::{Link, PodxtMidi};

#[cfg(all(target_os = "macos", feature = "usb"))]
mod macos;
#[cfg(all(target_os = "macos", feature = "usb"))]
use macos as adapter;
#[cfg(not(all(target_os = "macos", feature = "usb")))]
mod relayed;
#[cfg(not(all(target_os = "macos", feature = "usb")))]
use relayed as adapter;

pub use adapter::RigScope;

/// The real rig. Every open first checks the step's owner approval and its
/// hardware gates. Test builds return before opening a device.
pub struct RealPort<'rig> {
    system: Box<dyn FileSource>,
    connection: adapter::Connection<'rig>,
}

impl<'rig> RealPort<'rig> {
    /// The real rig and this computer's real files. Test builds get an
    /// empty tree instead, so they can never read `/proc` or `/sys`.
    pub fn new(scope: &'rig RigScope) -> Self {
        let system: Box<dyn FileSource> = if cfg!(any(test, feature = "test-support")) {
            Box::new(MemFs::default())
        } else {
            Box::new(RootFs { root: "/".into() })
        };
        Self::with_system(scope, system)
    }

    /// The real rig with an injected file tree (tests).
    pub fn with_system(scope: &'rig RigScope, system: Box<dyn FileSource>) -> Self {
        Self {
            system,
            connection: adapter::Connection::new(scope),
        }
    }
}

fn refuse_in_tests() -> Result<(), String> {
    if cfg!(any(test, feature = "test-support")) {
        return Err("Test builds never open a real device.".into());
    }
    Ok(())
}

impl RigPort for RealPort<'_> {
    fn mode(&self) -> Mode {
        Mode::Real
    }

    fn podxt(&mut self, step: StepId) -> Result<&mut dyn Link, String> {
        approvals::real_device_check(step)?;
        refuse_in_tests()?;
        self.connection.podxt()
    }

    fn variax(&mut self, step: StepId) -> Result<&mut dyn Link, String> {
        approvals::real_device_check(step)?;
        refuse_in_tests()?;
        self.connection.variax()
    }

    fn direct_usb(&self) -> bool {
        !cfg!(any(test, feature = "test-support"))
            && adapter::PODXT_ROUTE.capabilities().podxt_midi == Some(PodxtMidi::UsbInterface0)
    }

    fn direct_usb_release_failed(&self) -> bool {
        self.connection.direct_usb_release_failed()
    }

    fn finish_direct_usb(&mut self) -> Result<Vec<String>, String> {
        self.connection.finish_direct_usb()
    }

    fn direct_usb_inventory(&mut self) -> Result<UsbView, String> {
        self.connection.direct_usb_inventory()
    }

    fn verify_recovery_attachment(&mut self, expected: &UsbView) -> Result<(), String> {
        refuse_in_tests()?;
        self.connection
            .verify_recovery_attachment(expected, &*self.system)
    }

    fn system(&self) -> Box<dyn FileSource + '_> {
        Box::new(Borrowed(&*self.system))
    }

    fn variax_claimed(&self) -> bool {
        self.connection.variax_claimed()
    }

    fn release_variax(&mut self) -> Result<Vec<String>, String> {
        self.connection.release_variax()
    }
}
