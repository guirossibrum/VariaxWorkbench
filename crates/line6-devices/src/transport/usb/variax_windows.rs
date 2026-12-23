//! ConfigMgr topology proof for the WinUSB route.
#![allow(unsafe_code)]

use crate::attachment_key::WINUSB_TOKEN_TAG;
use std::sync::atomic::{AtomicU32, Ordering};

const MAX_EPOCH: u32 = u32::MAX >> 1;
const CHANGED: &str = "The Windows USB attachment changed.";
#[cfg(windows)]
static EPOCH: Epoch = Epoch(AtomicU32::new(1));

struct Epoch(AtomicU32);

impl Epoch {
    #[cfg(any(test, not(feature = "test-support")))]
    fn invalidate(&self) {
        let _ = self.0.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < MAX_EPOCH).then_some(n + 1)
        });
    }

    fn current(&self) -> Result<u32, String> {
        let epoch = self.0.load(Ordering::Acquire);
        (epoch < MAX_EPOCH)
            .then_some(epoch)
            .ok_or_else(|| "The Windows USB topology generation is exhausted.".into())
    }

    fn check(&self, token: u64) -> Result<(), String> {
        if token & WINUSB_TOKEN_TAG == 0
            || self.current()? != ((token & !WINUSB_TOKEN_TAG) >> 32) as u32
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

pub(super) fn bind(epoch: u32, devinst: u32) -> u64 {
    WINUSB_TOKEN_TAG | (u64::from(epoch) << 32) | u64::from(devinst)
}

/// Cleanup diagnostics retain both a release error and a revoked selection.
pub(super) fn check_after_release(
    errors: &mut Vec<String>,
    check: impl FnOnce() -> Result<(), String>,
) {
    if let Err(error) = check() {
        errors.push(error);
    }
}

#[cfg(all(windows, not(any(test, feature = "test-support"))))]
mod native {
    use super::*;
    use std::{ffi::c_void, mem::size_of, ptr, sync::OnceLock};
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;

    static SUBSCRIPTION: OnceLock<Result<(), String>> = OnceLock::new();

    fn subscribe() -> Result<(), String> {
        for (kind, flags) in [
            (
                CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE,
                CM_NOTIFY_FILTER_FLAG_ALL_DEVICE_INSTANCES,
            ),
            (
                CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
                CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES,
            ),
        ] {
            let filter = CM_NOTIFY_FILTER {
                cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
                FilterType: kind,
                Flags: flags,
                ..Default::default()
            };
            let mut handle = ptr::null_mut();
            // SAFETY: The filter and output are initialized. The callback uses process-lifetime state.
            let result = unsafe {
                CM_Register_Notification(&filter, ptr::null(), Some(changed), &mut handle)
            };
            if result != CR_SUCCESS || handle.is_null() {
                return Err(format!(
                    "Register Windows USB topology notifications: {result:#x}."
                ));
            }
        }
        // Keep the registrations alive for the process so a selection cannot outlive them.
        Ok(())
    }

    unsafe extern "system" fn changed(
        _: HCMNOTIFICATION,
        _: *const c_void,
        _: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        // Invalidate all selections conservatively, including on USB driver rebinding.
        EPOCH.invalidate();
        0
    }

    pub(in super::super) fn begin() -> Result<u32, String> {
        SUBSCRIPTION.get_or_init(subscribe).clone()?;
        EPOCH.current()
    }

    pub(in super::super) fn selection(epoch: u32, devinst: u32, product: u16) -> Option<u64> {
        let mut id = [0u16; 200]; // MAX_DEVICE_ID_LEN
        // SAFETY: The buffer is writable and its length is expressed in UTF-16 units.
        if unsafe { CM_Get_Device_IDW(devinst, id.as_mut_ptr(), id.len() as u32, 0) } != CR_SUCCESS
        {
            return None;
        }
        let length = id.iter().position(|&ch| ch == 0)?;
        let instance = String::from_utf16(&id[..length]).ok()?;
        let observed = crate::transport::windows_inventory::classify_instance(&instance)?;
        if observed.product != product {
            return None;
        }
        let mut present = 0;
        // SAFETY: The device ID is terminated and the output is writable.
        if unsafe { CM_Locate_DevNodeW(&mut present, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
            != CR_SUCCESS
            || present != devinst
        {
            return None;
        }
        Some(bind(epoch, devinst))
    }
}

#[cfg(all(windows, not(any(test, feature = "test-support"))))]
pub(super) use native::{begin, selection};

#[cfg(all(windows, any(test, feature = "test-support")))]
pub(super) fn begin() -> Result<u32, String> {
    Err(crate::transport::TEST_DEVICE_REFUSAL.into())
}

#[cfg(all(windows, any(test, feature = "test-support")))]
pub(super) fn selection(_: u32, _: u32, _: u16) -> Option<u64> {
    None
}

#[cfg(windows)]
pub(super) fn check(token: u64) -> Result<(), String> {
    EPOCH.check(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeWinUsb<'a> {
        epoch: &'a Epoch,
        token: u64,
        interface: crate::session::RouteClass,
        writes: Vec<Vec<u8>>,
        released: bool,
    }

    impl crate::session::Link for FakeWinUsb<'_> {
        fn path(&self) -> crate::session::Path {
            crate::session::Path::VariaxViaPodxt
        }

        fn route_class(&self) -> crate::session::RouteClass {
            self.interface
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.epoch.check(self.token)?;
            self.writes.push(bytes.to_vec());
            Ok(())
        }

        fn read(&mut self, _: std::time::Duration) -> Result<Option<Vec<u8>>, String> {
            self.epoch.check(self.token)?;
            Ok(None)
        }

        fn elapsed(&self) -> std::time::Duration {
            std::time::Duration::ZERO
        }

        fn pause(&mut self, _: std::time::Duration) {}
    }

    impl FakeWinUsb<'_> {
        fn finish(&mut self) -> Result<(), String> {
            self.released = true;
            let mut errors = Vec::new();
            check_after_release(&mut errors, || self.epoch.check(self.token));
            if errors.is_empty() {
                Ok(())
            } else {
                Err(errors.join("; "))
            }
        }
    }

    #[test]
    fn replacement_refuses_300_600_store_and_bank_sync_and_discards_success_after_release() {
        use crate::{
            family::variax::{Preset, procedures, write},
            gate::{GatePolicy, Operation},
            session::{Link, Quiet, Session},
        };

        struct Granted;
        impl GatePolicy for Granted {
            fn allows(&self, _: Operation) -> bool {
                true
            }
        }

        let epoch = Epoch(AtomicU32::new(1));
        let token = bind(epoch.current().unwrap(), 57);
        let mut link = FakeWinUsb {
            epoch: &epoch,
            token,
            interface: crate::session::RouteClass::WindowsVariaxUsbInterface,
            writes: Vec::new(),
            released: false,
        };
        let completed = link.write(&crate::identity::REQUEST);
        assert!(completed.is_ok());

        // The same DEVINST, path and address return after the original completes work.
        epoch.invalidate();
        epoch.invalidate();
        let mut log = Quiet;
        let mut session = Session::new(link, &Granted, &mut log);
        let packed = [0; procedures::PROGRAM_BYTES];
        let program = write::Program::difference_baseline(&packed);
        let preset = Preset::new(0, 0).unwrap();
        assert!(
            write::store(&mut session, preset, &program, || false)
                .unwrap_err()
                .contains(CHANGED)
        );
        assert!(
            write::store_editor_bank_name(&mut session, 0, "Test")
                .unwrap_err()
                .contains(CHANGED)
        );
        assert_eq!(session.link.writes, [crate::identity::REQUEST.to_vec()]);

        let release = session.link.finish();
        assert_eq!(completed.and(release), Err(CHANGED.into()));
        assert!(session.link.released);
    }

    #[test]
    fn windows_vdi_reenumeration_revokes_old_io_and_requires_a_new_selection() {
        use crate::{identity::REQUEST, session::Link};

        let epoch = Epoch(AtomicU32::new(1));
        let mut link = FakeWinUsb {
            epoch: &epoch,
            token: bind(epoch.current().unwrap(), 57),
            interface: super::super::podxt_windows::Interface::Variax.route_class(),
            writes: Vec::new(),
            released: false,
        };
        assert_eq!(
            link.route_class(),
            crate::session::RouteClass::WindowsVariaxViaPodxtUsb
        );
        link.write(&REQUEST).unwrap();

        // Unplug and plug the VDI guitar, with the relay returning at the
        // same USB path, address and device node.
        epoch.invalidate();
        epoch.invalidate();
        assert_eq!(link.read(std::time::Duration::ZERO), Err(CHANGED.into()));
        assert_eq!(link.write(&REQUEST), Err(CHANGED.into()));
        assert_eq!(link.finish(), Err(CHANGED.into()));
        assert_eq!(link.writes, [REQUEST.to_vec()]);

        let mut returned = FakeWinUsb {
            token: bind(epoch.current().unwrap(), 57),
            writes: Vec::new(),
            released: false,
            ..link
        };
        returned.write(&REQUEST).unwrap();
        returned.finish().unwrap();
    }

    #[test]
    fn removal_and_return_invalidate_reused_device_node_and_usb_coordinates() {
        let epoch = Epoch(AtomicU32::new(1));
        let same_path_and_address = ("1-2", 6);
        let selected = (same_path_and_address, bind(epoch.current().unwrap(), 57));
        epoch.invalidate();
        epoch.invalidate();
        let returned = (same_path_and_address, bind(epoch.current().unwrap(), 57));
        assert_ne!(selected, returned);
        assert!(epoch.check(selected.1).is_err());
        assert!(epoch.check(returned.1).is_ok());
    }
}
