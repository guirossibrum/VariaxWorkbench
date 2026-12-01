//! The locked PODxt Live identity opener can activate an unconfigured Mac attachment.

#[cfg(all(target_os = "macos", not(any(test, feature = "test-support"))))]
#[allow(unsafe_code)] // Narrow IOKit and boot-session FFI.
pub(super) mod native;
#[cfg(test)]
mod tests;

use crate::session::{Boundary, RouteClass, Stage, observe_boundary};
use macos_usb_inventory::PublishedInterfaces;
use std::time::Duration;

const PUBLICATION_OBSERVATIONS: usize = 6;
const PUBLICATION_INTERVAL: Duration = Duration::from_millis(200);

#[derive(Clone, Copy)]
struct View {
    configuration: Option<u8>,
    interfaces: PublishedInterfaces,
}

impl View {
    fn unconfigured(self) -> bool {
        matches!(self.configuration, None | Some(0))
            && self.interfaces
                == (PublishedInterfaces::Read {
                    seen: [false, false],
                    unknown_number: false,
                })
    }

    fn published(self) -> bool {
        matches!(
            self.interfaces,
            PublishedInterfaces::Read {
                seen: [true, true],
                ..
            } | PublishedInterfaces::IncompleteChildren { seen: [true, true] }
        )
    }

    fn publication_complete(self) -> Result<bool, String> {
        match (self.configuration, self.interfaces) {
            (
                Some(1),
                PublishedInterfaces::Read {
                    seen,
                    unknown_number: false,
                },
            ) => Ok(seen == [true, true]),
            (None | Some(0), _) if self.unconfigured() => Ok(false),
            _ => Err("Inconsistent PODxt Live USB publication.".into()),
        }
    }
}

trait Registry {
    /// Re-read the exact selected generation, including location and address.
    fn inspect(&mut self) -> Result<View, String>;

    /// Record the write attempt under the rig lease, shared by both apps.
    fn reserve_activation(&mut self) -> Result<(), String>;

    fn pause(&mut self, duration: Duration);
}

trait Device {
    type Handle: MaintenanceHandle;

    fn verify_indexed_profiles(&mut self) -> Result<(), String>;
    fn open_non_seizing(&mut self) -> Result<Self::Handle, String>;
    fn refresh_active_configuration(&mut self) -> Result<(), String>;
}

trait MaintenanceHandle {
    fn get_configuration(&mut self) -> Result<u8, String>;
    fn activate_configuration_one(&mut self) -> Result<(), String>;
    fn close(self) -> Result<(), String>;
}

fn observe<T>(
    boundary: Boundary,
    operation: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    observe_boundary(
        RouteClass::MacUsbInterrupt,
        Stage::Boundary(boundary),
        operation,
    )
}

fn prepare(
    registry: &mut impl Registry,
    device: &mut impl Device,
    check_continue: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    check_continue()?;
    let initial = registry.inspect()?;
    if initial.published() && matches!(initial.configuration, None | Some(1)) {
        return Ok(());
    }
    if initial.unconfigured() {
        device.verify_indexed_profiles()?;
        check_continue()?;
        let mut handle = device.open_non_seizing()?;
        let result = (|| match observe(Boundary::UsbGetConfiguration, || {
            handle.get_configuration()
        })? {
            0 => {
                if !registry.inspect()?.unconfigured() {
                    return Err("PODxt Live USB configuration changed before activation.".into());
                }
                check_continue()?;
                registry.reserve_activation()?;
                observe(Boundary::UsbConfigurationActivation, || {
                    handle.activate_configuration_one()
                })
            }
            1 => Ok(()),
            value => Err(format!(
                "Unexpected PODxt Live GET_CONFIGURATION result {value}."
            )),
        })();
        let close = handle.close();
        match (result, close) {
            (Ok(()), Ok(())) => {}
            (Err(error), Ok(())) | (Ok(()), Err(error)) => return Err(error),
            (Err(error), Err(cleanup)) => return Err(format!("{error} Cleanup: {cleanup}")),
        }
    } else if initial.configuration != Some(1) {
        return Err("Inconsistent PODxt Live USB configuration or interfaces.".into());
    }
    observe(Boundary::UsbInterfacePublication, || {
        for attempt in 0..PUBLICATION_OBSERVATIONS {
            if attempt != 0 {
                registry.pause(PUBLICATION_INTERVAL);
            }
            check_continue()?;
            if registry.inspect()?.publication_complete()? {
                return Ok(());
            }
        }
        Err("macOS did not publish both PODxt Live USB interfaces.".into())
    })?;
    device.refresh_active_configuration()
}
