use super::inventory;
use crate::transport::winmm::{Inventory, epoch::Epoch};
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_FLAG_ALL_DEVICE_INSTANCES, CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES,
    CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
    CM_Register_Notification, CM_Unregister_Notification, CR_SUCCESS, HCMNOTIFICATION,
};

/// Register before taking the first scan. Invalidate conservatively for any
/// observed instance/interface notification, even for unrelated devices.
pub(super) struct Topology {
    epoch: Option<Box<Epoch>>,
    notifications: Vec<HCMNOTIFICATION>,
}

impl Topology {
    pub(super) fn register() -> Result<Self, String> {
        let mut monitor = Self {
            epoch: Some(Box::default()),
            notifications: Vec::with_capacity(2),
        };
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
            let mut handle = null_mut();
            let context = std::ptr::from_ref(monitor.epoch.as_deref().unwrap()).cast();
            // SAFETY: The filter and output are initialized. The epoch is
            // stable until all registrations have been synchronously removed.
            let result =
                unsafe { CM_Register_Notification(&filter, context, Some(changed), &mut handle) };
            if !handle.is_null() {
                monitor.notifications.push(handle);
            }
            if result != CR_SUCCESS || handle.is_null() {
                return Err(format!("CM_Register_Notification ({kind}): {result:#x}"));
            }
        }
        Ok(monitor)
    }

    pub(super) fn epoch(&self) -> Result<u64, String> {
        self.epoch.as_deref().unwrap().current()
    }

    pub(super) fn stable_snapshot(&self) -> Result<(u64, Inventory), String> {
        self.epoch.as_deref().unwrap().stable_scan(inventory)
    }
}

impl Drop for Topology {
    fn drop(&mut self) {
        let mut all_unregistered = true;
        for handle in self.notifications.drain(..) {
            // SAFETY: This is a registration owned by the monitor. This call
            // runs outside the callbacks and waits for pending ones to end.
            all_unregistered &= unsafe { CM_Unregister_Notification(handle) } == CR_SUCCESS;
        }
        if !all_unregistered && let Some(epoch) = self.epoch.take() {
            // Retain callback context if the OS did not confirm release.
            let _ = Box::into_raw(epoch);
        }
    }
}

unsafe extern "system" fn changed(
    _: HCMNOTIFICATION,
    context: *const c_void,
    _: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    // SAFETY: This exact allocation is passed to each registration and kept
    // alive until all callbacks are unregistered, or retained on failure.
    unsafe { &*context.cast::<Epoch>() }.changed();
    0
}
