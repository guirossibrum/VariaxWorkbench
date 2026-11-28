//! Windows discovery and private WinMM long-message candidate.
#![allow(unsafe_code)]

// The I/O candidate has no runtime entry point pending native evidence.
#[allow(dead_code)]
mod long;
#[allow(dead_code)]
mod topology;

use super::pairing::{HARDWARE_ID, MAX_PATH_BYTES, is_whole_instance};
use super::{Ancestor, Binding, Direction, InterfacePath, Inventory, Port, Unit};
use std::mem::size_of;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_DevNode_Status, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_Get_Device_IDW,
    CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_NO_SUCH_VALUE, CR_SUCCESS,
    DN_HAS_PROBLEM, DN_STARTED, HDEVINFO, MAX_DEVICE_ID_LEN, SP_DEVICE_INTERFACE_DATA,
    SP_DEVINFO_DATA, SPINT_ACTIVE, SetupDiCreateDeviceInfoList, SetupDiDestroyDeviceInfoList,
    SetupDiGetDeviceInterfaceDetailW, SetupDiOpenDeviceInterfaceW,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_DriverVersion, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_Service,
    DEVPROP_TYPE_STRING, DEVPROP_TYPE_STRING_LIST,
};
use windows_sys::Win32::Foundation::{DEVPROPKEY, ERROR_INSUFFICIENT_BUFFER, GetLastError};
use windows_sys::Win32::Media::Audio::{
    midiInGetNumDevs, midiInMessage, midiOutGetNumDevs, midiOutMessage,
};
use windows_sys::Win32::Media::Multimedia::{
    DRV_QUERYDEVICEINTERFACE, DRV_QUERYDEVICEINTERFACESIZE,
};

const MAX_PORTS: u32 = 1024;
const MAX_INVENTORY_UNITS: u32 = 128 * 1024;
const MAX_ANCESTORS: usize = 64;

/// Take one inventory reading. A scan alone cannot detect removal and return
/// of an identical path.
pub fn inventory() -> Result<Inventory, String> {
    let units = present_units()?;
    Ok(Inventory {
        inputs: ports(Direction::Input)?,
        outputs: ports(Direction::Output)?,
        units,
    })
}

fn ports(direction: Direction) -> Result<Vec<Port>, String> {
    let count = || {
        // SAFETY: Both functions take no arguments and return a count.
        unsafe {
            match direction {
                Direction::Input => midiInGetNumDevs(),
                Direction::Output => midiOutGetNumDevs(),
            }
        }
    };
    let start = count();
    if start > MAX_PORTS {
        return Err(format!("Too many WinMM {direction:?} IDs"));
    }
    let ports = (0..start)
        .map(|id| Port {
            id,
            binding: binding(direction, id),
        })
        .collect();
    if count() != start {
        return Err(format!(
            "WinMM {direction:?} count changed during enumeration"
        ));
    }
    Ok(ports)
}

fn binding(direction: Direction, id: u32) -> Option<Binding> {
    let message = |msg, param, bytes| {
        // SAFETY: WinMM intercepts these two messages with a directional device ID
        // cast to a handle type. Each call below supplies the required live
        // output pointer and, for the path call, its size in bytes.
        unsafe {
            match direction {
                Direction::Input => midiInMessage(id as usize as _, msg, param, bytes),
                Direction::Output => midiOutMessage(id as usize as _, msg, param, bytes),
            }
        }
    };
    let size = || {
        let mut bytes = 0u32;
        (message(
            DRV_QUERYDEVICEINTERFACESIZE,
            (&mut bytes as *mut u32) as usize,
            0,
        ) == 0)
            .then_some(bytes)
    };
    let before = size()?;
    if !(4..=MAX_PATH_BYTES).contains(&before) || !before.is_multiple_of(2) {
        return None;
    }
    let mut units = vec![u16::MAX; before as usize / 2];
    if message(
        DRV_QUERYDEVICEINTERFACE,
        units.as_mut_ptr() as usize,
        before as usize,
    ) != 0
    {
        return None;
    }
    let path = InterfacePath::from_query(before, size()?, units)?;
    let ancestor = ancestor(interface_owner(&path)?)?;
    Some(Binding { path, ancestor })
}

struct InfoSet(HDEVINFO);

impl Drop for InfoSet {
    fn drop(&mut self) {
        // SAFETY: Owns this SetupAPI list, obtained from a successful create.
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn interface_owner(path: &InterfacePath) -> Option<u32> {
    let mut interface = SP_DEVICE_INTERFACE_DATA {
        cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
        ..Default::default()
    };
    let mut device = SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    };
    let mut required = 0;
    // SAFETY: Creates an unfiltered local information set. The path is NUL
    // terminated and both output structures are writable and initialized.
    // The documented size-only detail call fills device info on the
    // expected ERROR_INSUFFICIENT_BUFFER result without a detail allocation.
    unsafe {
        let handle = SetupDiCreateDeviceInfoList(null(), null_mut());
        if handle == -1 {
            return None;
        }
        let set = InfoSet(handle);
        if SetupDiOpenDeviceInterfaceW(
            set.0,
            path.as_terminated_utf16().as_ptr(),
            0,
            &mut interface,
        ) == 0
            || interface.Flags & SPINT_ACTIVE == 0
        {
            return None;
        }
        let result = SetupDiGetDeviceInterfaceDetailW(
            set.0,
            &interface,
            null_mut(),
            0,
            &mut required,
            &mut device,
        );
        (result == 0
            && GetLastError() == ERROR_INSUFFICIENT_BUFFER
            && required > 0
            && device.DevInst != 0)
            .then_some(device.DevInst)
    }
}

fn ancestor(mut node: u32) -> Option<Ancestor> {
    let mut root = 0;
    // SAFETY: A null input ID locates the root; root is writable.
    if unsafe { CM_Locate_DevNodeW(&mut root, null(), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return None;
    }
    for _ in 0..MAX_ANCESTORS {
        if node == root {
            return Some(Ancestor::Other);
        }
        let mut id = [u16::MAX; MAX_DEVICE_ID_LEN as usize];
        // SAFETY: The output buffer has the supplied number of UTF-16 units.
        if unsafe { CM_Get_Device_IDW(node, id.as_mut_ptr(), MAX_DEVICE_ID_LEN, 0) } != CR_SUCCESS {
            return None;
        }
        let id = String::from_utf16(&id[..id.iter().position(|&unit| unit == 0)?]).ok()?;
        if is_whole_instance(&id) {
            return has_podxt_hardware_id(node)
                .ok()?
                .then_some(Ancestor::Podxt(id));
        }
        let mut parent = 0;
        // SAFETY: parent is a writable devnode output.
        if unsafe { CM_Get_Parent(&mut parent, node, 0) } != CR_SUCCESS || parent == node {
            return None;
        }
        node = parent;
    }
    None
}

fn present_units() -> Result<Vec<Unit>, String> {
    let filter: Vec<_> = HARDWARE_ID.encode_utf16().chain([0]).collect();
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut capacity = 0;
    // SAFETY: filter is NUL terminated and capacity is writable.
    check("CM_Get_Device_ID_List_SizeW", unsafe {
        CM_Get_Device_ID_List_SizeW(&mut capacity, filter.as_ptr(), flags)
    })?;
    if !(1..=MAX_INVENTORY_UNITS).contains(&capacity) {
        return Err("Invalid present-device inventory size".into());
    }
    let mut list = vec![u16::MAX; capacity as usize];
    // SAFETY: Same filter and a writable buffer of capacity UTF-16 units.
    check("CM_Get_Device_ID_ListW", unsafe {
        CM_Get_Device_ID_ListW(filter.as_ptr(), list.as_mut_ptr(), capacity, flags)
    })?;
    let mut units = Vec::new();
    for name in multi_string(&list)? {
        if !is_whole_instance(&name) {
            return Err("Unexpected instance ID in the PODxt Live inventory".into());
        }
        let id: Vec<_> = name.encode_utf16().chain([0]).collect();
        let mut node = 0;
        let mut status = 0;
        let mut problem = 0;
        // SAFETY: id is terminated and the devnode output is writable.
        check("CM_Locate_DevNodeW", unsafe {
            CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL)
        })?;
        if !has_podxt_hardware_id(node)? {
            return Err("PODxt Live inventory hardware ID mismatch".into());
        }
        // SAFETY: status and problem are writable.
        check("CM_Get_DevNode_Status", unsafe {
            CM_Get_DevNode_Status(&mut status, &mut problem, node, 0)
        })?;
        units.push(Unit {
            instance_id: name,
            started: status & DN_STARTED != 0,
            has_problem: status & DN_HAS_PROBLEM != 0,
            service: string_property(node, &DEVPKEY_Device_Service)?,
            driver_version: string_property(node, &DEVPKEY_Device_DriverVersion)?,
        });
    }
    Ok(units)
}

fn has_podxt_hardware_id(node: u32) -> Result<bool, String> {
    let Some(ids) = property(node, &DEVPKEY_Device_HardwareIds, DEVPROP_TYPE_STRING_LIST)? else {
        return Ok(false);
    };
    Ok(multi_string(&ids)?
        .iter()
        .any(|id| id.eq_ignore_ascii_case(HARDWARE_ID)))
}

fn multi_string(mut units: &[u16]) -> Result<Vec<String>, String> {
    let mut result = Vec::new();
    loop {
        let end = units
            .iter()
            .position(|&unit| unit == 0)
            .ok_or("Unterminated Windows device list")?;
        if end == 0 {
            return Ok(result);
        }
        result.push(String::from_utf16(&units[..end]).map_err(|_| "Invalid Windows device list")?);
        units = &units[end + 1..];
    }
}

fn string_property(node: u32, key: &DEVPROPKEY) -> Result<Option<String>, String> {
    property(node, key, DEVPROP_TYPE_STRING)?
        .map(|mut units| {
            if units.pop() != Some(0) || units.is_empty() || units.contains(&0) {
                return Err("Malformed Windows devnode string".into());
            }
            String::from_utf16(&units).map_err(|_| "Invalid Windows devnode string".into())
        })
        .transpose()
}

fn property(node: u32, key: &DEVPROPKEY, expected_type: u32) -> Result<Option<Vec<u16>>, String> {
    let mut units = [u16::MAX; MAX_PATH_BYTES as usize / 2];
    let mut size = MAX_PATH_BYTES;
    let mut kind = 0;
    // SAFETY: The key and both out parameters are valid. The buffer can hold
    // the supplied byte count and is aligned for the expected UTF-16 data.
    let result = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            key,
            &mut kind,
            units.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    if result == CR_NO_SUCH_VALUE {
        return Ok(None);
    }
    check("CM_Get_DevNode_PropertyW", result)?;
    if kind != expected_type || !(2..=MAX_PATH_BYTES).contains(&size) || !size.is_multiple_of(2) {
        return Err("Invalid Windows devnode property type or size".into());
    }
    Ok(Some(units[..size as usize / 2].into()))
}

fn check(api: &str, result: u32) -> Result<(), String> {
    if result != CR_SUCCESS {
        return Err(format!("{api} failed with CONFIGRET {result:#x}"));
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn candidate_linkage_without_opening_devices() {
    use super::{Refusal, Route, Selection};
    use crate::gate::GatePolicy;
    use crate::identity::Identity;

    fn candidate() -> Result<Route<long::LongBackend>, String> {
        Ok(Route::new(long::LongBackend::new()?))
    }

    type Probe = fn(
        &mut Route<long::LongBackend>,
        &Selection,
        &dyn GatePolicy,
        &dyn Fn() -> bool,
    ) -> Result<Identity, Refusal>;

    // Force the candidate and the shared route to link. Never call either.
    std::hint::black_box(candidate as fn() -> Result<_, _>);
    std::hint::black_box(Route::<long::LongBackend>::probe_identity as Probe);
}
