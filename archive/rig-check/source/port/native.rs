//! Shared Rig Check admission and the native adapter selected by this build.

use super::{Borrowed, RigPort};
use crate::rig_check::{
    approvals,
    catalogue::StepId,
    computer::{FileSource, MemFs, RootFs, UsbView},
    record::Mode,
};
use line6_devices::session::{Link, PodxtMidi, RouteClass};

#[cfg(all(target_os = "macos", feature = "usb"))]
mod macos;
#[cfg(all(target_os = "macos", feature = "usb"))]
use macos as adapter;
#[cfg(all(windows, feature = "usb"))]
mod windows;
#[cfg(all(windows, feature = "usb"))]
use windows as adapter;
#[cfg(not(all(any(target_os = "macos", windows), feature = "usb")))]
mod relayed;
#[cfg(not(all(any(target_os = "macos", windows), feature = "usb")))]
use relayed as adapter;

#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
))]
mod standalone;
#[cfg(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
))]
use standalone::Standalone;

#[derive(Default)]
pub struct RigScope {
    relay: adapter::RigScope,
    #[cfg(all(
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    standalone_lock: std::cell::OnceCell<line6_devices::device_lock::DeviceLock>,
}

const STANDALONE_VARIAX_COMPILED: bool = cfg!(all(
    feature = "usb",
    any(target_os = "linux", target_os = "macos", windows)
)) && (!cfg!(windows)
    || !crate::hardware_gates::WINDOWS_VARIAX_USB_INTERFACE_LOCKED);

pub(super) const DEVICE_ROUTE_COMPILED: bool = STANDALONE_VARIAX_COMPILED
    || device_route_compiled(adapter::PODXT_ROUTE, adapter::VARIAX_ROUTE);

const fn device_route_compiled(podxt_route: RouteClass, variax_route: RouteClass) -> bool {
    podxt_route.capabilities().podxt_midi.is_some()
        || variax_route.capabilities().working_buffer_read
}

/// The real rig. Every open first checks the step's owner approval and its
/// hardware gates. Test builds return before opening a device.
pub struct RealPort<'rig> {
    system: Box<dyn FileSource>,
    connection: adapter::Connection<'rig>,
    #[cfg(all(
        feature = "usb",
        any(target_os = "linux", target_os = "macos", windows)
    ))]
    standalone: Standalone<'rig>,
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
            connection: adapter::Connection::new(&scope.relay),
            #[cfg(all(
                feature = "usb",
                any(target_os = "linux", target_os = "macos", windows)
            ))]
            standalone: Standalone::new(&scope.standalone_lock),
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

    fn select_standalone_variax(&mut self, step: StepId) -> Result<bool, String> {
        approvals::real_device_check(step)?;
        if !STANDALONE_VARIAX_COMPILED || cfg!(any(test, feature = "test-support")) {
            return Ok(false);
        }
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        {
            self.standalone.select()
        }
        #[cfg(not(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        )))]
        Ok(false)
    }

    fn variax(&mut self, step: StepId) -> Result<&mut dyn Link, String> {
        approvals::real_device_check(step)?;
        refuse_in_tests()?;
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        if self.standalone.selected() {
            return self.standalone.link(step);
        }
        self.connection.variax()
    }

    fn direct_usb(&self) -> bool {
        !cfg!(any(test, feature = "test-support"))
            && !self.standalone_variax_selected()
            && adapter::PODXT_ROUTE.capabilities().podxt_midi == Some(PodxtMidi::UsbInterface0)
    }

    fn variax_supported(&self) -> bool {
        !self.direct_usb() || adapter::VARIAX_ROUTE.capabilities().working_buffer_read
    }

    #[cfg(all(windows, feature = "usb"))]
    fn direct_usb_host_devices(&self) -> Vec<super::super::computer::Line> {
        adapter::direct_usb_host_devices()
    }

    fn standalone_variax_available(&self) -> bool {
        STANDALONE_VARIAX_COMPILED
    }

    fn standalone_variax_selected(&self) -> bool {
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        {
            self.standalone.selected()
        }
        #[cfg(not(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        )))]
        false
    }

    fn direct_usb_release_failed(&self) -> bool {
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        if self.standalone.selected() {
            return self.standalone.release_failed();
        }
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
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        if self.standalone.selected() {
            return self.standalone.claimed();
        }
        self.connection.variax_claimed()
    }

    fn release_variax(&mut self) -> Result<Vec<String>, String> {
        #[cfg(all(
            feature = "usb",
            any(target_os = "linux", target_os = "macos", windows)
        ))]
        if self.standalone.selected() {
            return self.standalone.release();
        }
        self.connection.release_variax()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rig_check_compiled_routes_use_device_notice() {
        use crate::rig_check::{catalogue, runner::start_notice};

        use RouteClass::*;

        for (case, podxt_route, variax_route, expected) in [
            ("Linux USB", LinuxPodxtRawMidi, LinuxVariaxViaPodxtUsb, true),
            ("Linux without USB", LinuxPodxtRawMidi, Unspecified, true),
            ("macOS USB", MacUsbInterrupt, MacVariaxViaPodxtUsb, true),
            (
                "Variax relay only",
                Unspecified,
                LinuxVariaxViaPodxtUsb,
                true,
            ),
            (
                "Windows WinUSB route open",
                WindowsPodxtUsb,
                Unspecified,
                true,
            ),
            (
                "Windows WinUSB route closed",
                Unspecified,
                Unspecified,
                false,
            ),
            ("macOS without USB", Unspecified, Unspecified, false),
        ] {
            let compiled = device_route_compiled(podxt_route, variax_route);
            assert_eq!(compiled, expected, "{case}");
            assert_eq!(
                start_notice(Mode::Real, compiled, true),
                if expected {
                    catalogue::START_NOTICE
                } else {
                    catalogue::COMPUTER_START_NOTICE
                }
            );
            #[cfg(feature = "gui")]
            assert_eq!(
                crate::rig_check::gui::real_mode_title(compiled),
                if expected {
                    "Real rig"
                } else {
                    "This computer"
                },
                "{case}"
            );
            assert_eq!(
                start_notice(Mode::Practice, compiled, true),
                catalogue::START_NOTICE
            );
        }
    }

    #[cfg(all(target_os = "windows", feature = "usb"))]
    #[test]
    fn windows_usb_switches_control_rig_check_routes() {
        assert_eq!(
            std::hint::black_box(DEVICE_ROUTE_COMPILED),
            !line6_devices::transport::usb::podxt_windows::WINDOWS_PODXT_LIVE_USB_LOCKED
                || !crate::hardware_gates::WINDOWS_VARIAX_USB_INTERFACE_LOCKED
        );
    }
}
