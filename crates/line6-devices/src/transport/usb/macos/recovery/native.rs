use super::{Device, MaintenanceHandle, Registry, View, prepare};
use crate::transport::usb::{
    macos::{Attachment, NativeDevice, open_error, single_podxt, with_exact_native_device},
    macos_inventory::{ObservedPodxt, inventory},
    podxt,
};
use std::{
    ffi::c_void,
    fs::OpenOptions,
    io,
    ptr::{self, NonNull},
    time::Duration,
};

pub(in super::super) const ACTIVATION_FAILED: &str =
    "Couldn't activate the PODxt Live's USB connection on this Mac. Replug it and try again.";

type RawDevice = *mut rusb::ffi::libusb_device;

unsafe extern "C" {
    fn libusb_line6_darwin_podxt_open_activation(
        device: RawDevice,
        id: u64,
        location: u32,
        address: u8,
        out: *mut *mut c_void,
    ) -> i32;
    fn libusb_line6_darwin_podxt_get_configuration(handle: *mut c_void, value: *mut u8) -> i32;
    fn libusb_line6_darwin_podxt_activate(
        handle: *mut c_void,
        device: RawDevice,
        id: u64,
        location: u32,
        address: u8,
        called: *mut u8,
    ) -> i32;
    fn libusb_line6_darwin_podxt_close_activation(handle: *mut c_void) -> i32;
    fn libusb_line6_darwin_podxt_refresh(
        device: RawDevice,
        id: u64,
        location: u32,
        address: u8,
    ) -> i32;
}

pub(in super::super) fn run(
    registry_id: u64,
    attachment: &Attachment,
    check_continue: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let initial = inventory()?;
    let selected = single_podxt(&initial)?;
    if selected.registry_id != registry_id
        || selected.route() != Some(attachment.path.as_str())
        || selected.address != Some(attachment.address)
    {
        return Err("The PODxt Live USB attachment changed.".into());
    }
    let exact = Exact {
        id: registry_id,
        location: selected
            .location_id
            .ok_or("PODxt Live USB location is unavailable.")?,
        address: attachment.address,
    };
    let mut registry = MacRegistry { selected };
    let mut device = MacDevice {
        exact,
        attachment,
        device: None,
    };
    prepare(&mut registry, &mut device, check_continue)
}

struct MacRegistry<'a> {
    selected: &'a ObservedPodxt,
}

impl Registry for MacRegistry<'_> {
    fn inspect(&mut self) -> Result<View, String> {
        let records = inventory()?;
        let current = single_podxt(&records)?;
        if !self.selected.matches_generation(current) {
            return Err("The PODxt Live USB attachment changed.".into());
        }
        Ok(View {
            configuration: current.configuration,
            interfaces: current.interfaces,
        })
    }

    fn reserve_activation(&mut self) -> Result<(), String> {
        let boot_id = boot_session()?;
        // Atomic creation records an uncertain or failed write as an attempt,
        // even if the process exits before it can report the native outcome.
        let marker = std::path::Path::new("/tmp").join(format!(
            "variax-workbench-podxt-activation-{boot_id}-{:016x}",
            self.selected.registry_id,
        ));
        match OpenOptions::new().write(true).create_new(true).open(marker) {
            Ok(_) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err("PODxt Live USB activation was already attempted on this attachment.".into())
            }
            Err(error) => Err(format!(
                "Record the PODxt Live USB activation attempt: {error}"
            )),
        }
    }

    fn pause(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

fn boot_session() -> Result<String, String> {
    let mut bytes = [0_u8; 37];
    let mut len = bytes.len();
    // Writable output contains the boot UUID and its terminating NUL.
    let result = unsafe {
        libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            bytes.as_mut_ptr().cast(),
            &mut len,
            ptr::null_mut(),
            0,
        )
    };
    if result == 0
        && len == bytes.len()
        && bytes[36] == 0
        && bytes[..36].iter().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    {
        return String::from_utf8(bytes[..36].to_vec()).map_err(|error| error.to_string());
    }
    Err("Cannot determine the macOS boot session for the USB activation attempt.".into())
}

#[derive(Clone, Copy)]
struct Exact {
    id: u64,
    location: u32,
    address: u8,
}

struct MacDevice<'a> {
    exact: Exact,
    attachment: &'a Attachment,
    device: Option<NativeDevice>,
}

impl MacDevice<'_> {
    fn select(&self) -> Result<NativeDevice, String> {
        with_exact_native_device(self.exact.id, self.attachment, |device| Ok(device.clone()))
    }
}

impl Device for MacDevice<'_> {
    type Handle = Handle;

    fn verify_indexed_profiles(&mut self) -> Result<(), String> {
        let device = self.select()?;
        podxt::verify_indexed_profiles(&device)?;
        self.device = Some(device);
        Ok(())
    }

    fn open_non_seizing(&mut self) -> Result<Handle, String> {
        let device = self
            .device
            .as_ref()
            .ok_or("Missing verified PODxt Live USB descriptor.")?;
        let Exact {
            id,
            location,
            address,
        } = self.exact;
        let mut handle = ptr::null_mut();
        // The retained device and the writable output live through this call.
        let status = unsafe {
            libusb_line6_darwin_podxt_open_activation(
                device.as_raw(),
                id,
                location,
                address,
                &mut handle,
            )
        };
        check("Non-seizing PODxt Live device open", status)?;
        let raw = NonNull::new(handle).ok_or("macOS returned no PODxt Live activation handle.")?;
        Ok(Handle {
            raw,
            device: device.clone(),
            exact: self.exact,
        })
    }

    fn refresh_active_configuration(&mut self) -> Result<(), String> {
        let device = self.select()?;
        refresh(
            &device,
            self.exact.id,
            self.exact.location,
            self.exact.address,
        )
    }
}

pub(in super::super) fn refresh(
    device: &NativeDevice,
    id: u64,
    location: u32,
    address: u8,
) -> Result<(), String> {
    // The reference keeps the native device alive through metadata refresh.
    let status =
        unsafe { libusb_line6_darwin_podxt_refresh(device.as_raw(), id, location, address) };
    check("Refresh the PODxt Live active USB configuration", status)?;
    let active = device.active_config_descriptor().map_err(open_error)?;
    if active.number() == 1 {
        Ok(())
    } else {
        Err("The refreshed PODxt Live USB configuration is not 1.".into())
    }
}

struct Handle {
    raw: NonNull<c_void>,
    device: NativeDevice,
    exact: Exact,
}

impl MaintenanceHandle for Handle {
    fn get_configuration(&mut self) -> Result<u8, String> {
        let mut value = 0;
        // The live handle and byte remain valid for the bounded request.
        let status =
            unsafe { libusb_line6_darwin_podxt_get_configuration(self.raw.as_ptr(), &mut value) };
        check("PODxt Live GET_CONFIGURATION", status)?;
        Ok(value)
    }

    fn activate_configuration_one(&mut self) -> Result<(), String> {
        let Exact {
            id,
            location,
            address,
        } = self.exact;
        let mut called = 0;
        // The device and maintenance handle remain alive through revalidation and activation.
        let status = unsafe {
            libusb_line6_darwin_podxt_activate(
                self.raw.as_ptr(),
                self.device.as_raw(),
                id,
                location,
                address,
                &mut called,
            )
        };
        let stage = if called == 0 {
            "PODxt Live USB pre-activation recheck"
        } else {
            "PODxt Live SetConfigurationV2"
        };
        check(stage, status)
    }

    fn close(self) -> Result<(), String> {
        let raw = self.raw;
        // Close consumes and releases the uniquely owned handle.
        let status = unsafe { libusb_line6_darwin_podxt_close_activation(raw.as_ptr()) };
        check("Close the PODxt Live activation handle", status)
    }
}

fn check(stage: &str, status: i32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{stage} failed ({:#010x}).", status as u32))
    }
}
