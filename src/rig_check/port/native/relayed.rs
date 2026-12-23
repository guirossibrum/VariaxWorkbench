//! Independent MIDI and relayed guitar links. Native drivers own the PODxt
//! MIDI route on Linux, and the guitar uses the USB adapter when present.

use super::super::compare_recovery_attachment;
use super::{FileSource, Link, UsbView};
use crate::rig_check::computer::linux;
#[cfg(any(target_os = "linux", feature = "usb"))]
use line6_devices::device_lock::DeviceLock;
use line6_devices::session::RouteClass;
#[cfg(target_os = "linux")]
use line6_devices::transport::rawmidi::RawMidiLink;
#[cfg(feature = "usb")]
use line6_devices::transport::usb::UsbInterfaceLink;

#[cfg(target_os = "linux")]
pub(super) const PODXT_ROUTE: RouteClass = RouteClass::LinuxPodxtRawMidi;
#[cfg(not(target_os = "linux"))]
pub(super) const PODXT_ROUTE: RouteClass = RouteClass::Unspecified;

// The generic USB opener cannot supply the verified WinUSB attachment
// required on Windows. Rig Check has no Windows VDI opener.
#[cfg(all(target_os = "linux", feature = "usb"))]
pub(super) const VARIAX_ROUTE: RouteClass = RouteClass::LinuxVariaxViaPodxtUsb;
#[cfg(not(all(target_os = "linux", feature = "usb")))]
pub(super) const VARIAX_ROUTE: RouteClass = RouteClass::Unspecified;

#[derive(Default)]
pub struct RigScope {}

pub(super) struct Connection<'rig> {
    _scope: &'rig RigScope,
    #[cfg(target_os = "linux")]
    podxt: Option<RawMidiLink>,
    #[cfg(feature = "usb")]
    variax: Option<UsbInterfaceLink>,
    #[cfg(any(target_os = "linux", feature = "usb"))]
    lock: Option<DeviceLock>,
}

impl<'rig> Connection<'rig> {
    pub(super) fn new(scope: &'rig RigScope) -> Self {
        Self {
            _scope: scope,
            #[cfg(target_os = "linux")]
            podxt: None,
            #[cfg(feature = "usb")]
            variax: None,
            #[cfg(any(target_os = "linux", feature = "usb"))]
            lock: None,
        }
    }

    pub(super) fn podxt(&mut self) -> Result<&mut dyn Link, String> {
        #[cfg(target_os = "linux")]
        {
            use line6_devices::family::podxt::transport::PODXT_LIVE_CARD;
            use line6_devices::session::Path;
            if self.podxt.is_none() {
                self.podxt = Some(RawMidiLink::open(PODXT_LIVE_CARD, Path::PodxtMidi)?);
            }
            Ok(self.podxt.as_mut().expect("opened above"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(
                "The PODxt Live MIDI link is not available on this operating system yet (#262)."
                    .into(),
            )
        }
    }

    pub(super) fn variax(&mut self) -> Result<&mut dyn Link, String> {
        #[cfg(feature = "usb")]
        {
            use line6_devices::transport::usb::VARIAX_VIA_PODXT_LIVE;
            if self.lock.is_none() {
                self.lock = Some(DeviceLock::acquire().map_err(|error| error.to_string())?);
            }
            if self.variax.is_none() {
                self.variax = Some(UsbInterfaceLink::open(VARIAX_VIA_PODXT_LIVE)?);
            }
            Ok(self.variax.as_mut().expect("opened above"))
        }
        #[cfg(not(feature = "usb"))]
        {
            Err("This build has no USB support (feature `usb`).".into())
        }
    }

    pub(super) fn variax_claimed(&self) -> bool {
        #[cfg(feature = "usb")]
        {
            self.variax.is_some()
        }
        #[cfg(not(feature = "usb"))]
        {
            false
        }
    }

    pub(super) fn release_variax(&mut self) -> Result<Vec<String>, String> {
        #[cfg(feature = "usb")]
        if let Some(mut link) = self.variax.take() {
            link.finish()?;
            return Ok(vec![
                "Guitar interface released; the driver binding was verified by the shared release (#239).".into(),
            ]);
        }
        Ok(vec!["The guitar interface was not open.".into()])
    }

    pub(super) fn direct_usb_release_failed(&self) -> bool {
        false
    }

    pub(super) fn finish_direct_usb(&mut self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    pub(super) fn direct_usb_inventory(&mut self) -> Result<UsbView, String> {
        Err("No macOS USB inventory for this port.".into())
    }

    pub(super) fn verify_recovery_attachment(
        &mut self,
        expected: &UsbView,
        system: &dyn FileSource,
    ) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        if self.lock.is_none() {
            self.lock = Some(DeviceLock::acquire().map_err(|error| error.to_string())?);
        }
        compare_recovery_attachment(expected, &linux::usb(system, ""))
    }
}
