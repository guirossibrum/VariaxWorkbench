//! Passive Windows USB device-instance metadata. No handles are opened.
#![allow(unsafe_code)]

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(any(test, target_os = "windows"))]
pub struct UsbObservation {
    pub instance: String,
    pub product: u16,
}

#[cfg(any(test, all(target_os = "windows", not(feature = "test-support"))))]
pub(super) fn classify_instance(instance: &str) -> Option<UsbObservation> {
    let upper = instance.to_ascii_uppercase();
    let rest = upper.strip_prefix("USB\\VID_0E41&PID_")?;
    let product = u16::from_str_radix(rest.get(..4)?, 16).ok()?;
    let suffix = rest.get(4..)?;
    if !suffix.starts_with('\\') {
        return None;
    }
    Some(UsbObservation {
        instance: instance.to_owned(),
        product,
    })
}

#[cfg(all(target_os = "windows", not(any(test, feature = "test-support"))))]
fn present_usb_ids() -> Result<Vec<u16>, String> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_Device_ID_List_SizeW,
        CM_Get_Device_ID_ListW, CR_SUCCESS,
    };
    const MAX_UNITS: u32 = 128 * 1024;
    let filter: Vec<u16> = "USB".encode_utf16().chain([0]).collect();
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut length = 0;
    // SAFETY: The enumerator is terminated and length is writable.
    let result = unsafe { CM_Get_Device_ID_List_SizeW(&mut length, filter.as_ptr(), flags) };
    if result != CR_SUCCESS || !(1..=MAX_UNITS).contains(&length) {
        return Err(format!(
            "Could not size the USB device inventory ({result:#x})."
        ));
    }
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: The buffer holds length UTF-16 units and the filter is terminated.
    let result =
        unsafe { CM_Get_Device_ID_ListW(filter.as_ptr(), buffer.as_mut_ptr(), length, flags) };
    if result != CR_SUCCESS {
        return Err(format!(
            "Could not read the USB device inventory ({result:#x})."
        ));
    }
    Ok(buffer)
}

#[cfg(all(target_os = "windows", not(any(test, feature = "test-support"))))]
pub fn inventory() -> Result<Vec<UsbObservation>, String> {
    parse_inventory(&present_usb_ids()?)
}

#[cfg(all(target_os = "windows", any(test, feature = "test-support")))]
pub fn inventory() -> Result<Vec<UsbObservation>, String> {
    Err(super::TEST_DEVICE_REFUSAL.into())
}

#[cfg(any(test, all(target_os = "windows", not(feature = "test-support"))))]
fn parse_inventory(buffer: &[u16]) -> Result<Vec<UsbObservation>, String> {
    Ok(instance_ids(buffer)?
        .iter()
        .filter_map(|name| classify_instance(name))
        .collect())
}

#[cfg(any(test, all(target_os = "windows", not(feature = "test-support"))))]
fn instance_ids(buffer: &[u16]) -> Result<Vec<String>, String> {
    if buffer != [0] && !buffer.ends_with(&[0, 0]) {
        return Err("Incomplete USB device inventory.".into());
    }
    buffer
        .split(|unit| *unit == 0)
        .take_while(|part| !part.is_empty())
        .map(|part| String::from_utf16(part).map_err(|_| "Invalid USB instance ID.".into()))
        .collect()
}

#[cfg(test)]
#[test]
fn fixture_enumeration_filters_non_line6_and_composite_interfaces() {
    let rows = [
        "USB\\VID_0E41&PID_4650\\A",
        "usb\\vid_0e41&pid_4152\\B",
        "USB\\VID_1234&PID_4650\\C",
        "USB\\VID_0E41&PID_4650&MI_01\\D",
    ];
    let buffer: Vec<_> = rows
        .iter()
        .flat_map(|s| s.encode_utf16().chain([0]))
        .chain([0])
        .collect();
    let devices = parse_inventory(&buffer).unwrap();
    assert_eq!(
        devices.iter().map(|d| d.product).collect::<Vec<_>>(),
        [0x4650, 0x4152]
    );
    assert!(parse_inventory(&buffer[..buffer.len() - 1]).is_err());
    assert!(parse_inventory(&[0]).unwrap().is_empty());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DriverNode {
    PodxtLive,
    PodxtLiveInterface0,
    PodxtLiveInterface1,
    VariaxUsbInterface,
}

impl DriverNode {
    pub fn label(self) -> &'static str {
        match self {
            Self::PodxtLive => "PODxt Live",
            Self::PodxtLiveInterface0 => "PODxt Live interface 0",
            Self::PodxtLiveInterface1 => "PODxt Live interface 1",
            Self::VariaxUsbInterface => "Variax USB Interface",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DriverService {
    WinUsb,
    Line6PodxtLive,
    None,
    Other,
}

impl DriverService {
    pub fn label(self) -> &'static str {
        match self {
            Self::WinUsb => "WinUSB",
            Self::Line6PodxtLive => "Line 6 driver (L6PODLV)",
            Self::None => "No driver service",
            Self::Other => "Another driver service",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DriverBinding {
    pub node: DriverNode,
    pub service: DriverService,
}

#[cfg(any(test, all(target_os = "windows", not(feature = "test-support"))))]
fn read_bindings(
    buffer: &[u16],
    mut service: impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<Vec<DriverBinding>, String> {
    let mut bindings = Vec::new();
    for name in instance_ids(buffer)? {
        let upper = name.to_ascii_uppercase();
        let Some((id, _)) = upper
            .strip_prefix("USB\\")
            .and_then(|path| path.split_once('\\'))
        else {
            continue;
        };
        let node = match id {
            "VID_0E41&PID_4650" => DriverNode::PodxtLive,
            "VID_0E41&PID_4650&MI_00" => DriverNode::PodxtLiveInterface0,
            "VID_0E41&PID_4650&MI_01" => DriverNode::PodxtLiveInterface1,
            "VID_0E41&PID_534D" => DriverNode::VariaxUsbInterface,
            _ => continue,
        };
        let service = match service(&name)?.as_deref() {
            None | Some("") => DriverService::None,
            Some(value) if value.eq_ignore_ascii_case("WinUSB") => DriverService::WinUsb,
            Some(value) if value.eq_ignore_ascii_case("L6PODLV") => DriverService::Line6PodxtLive,
            Some(_) => DriverService::Other,
        };
        bindings.push(DriverBinding { node, service });
    }
    bindings.sort();
    Ok(bindings)
}

#[cfg(all(target_os = "windows", not(any(test, feature = "test-support"))))]
pub fn driver_bindings() -> Result<Vec<DriverBinding>, String> {
    use windows_sys::Win32::Devices::{
        DeviceAndDriverInstallation::{
            CM_Get_DevNode_PropertyW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
            CR_NO_SUCH_VALUE, CR_SUCCESS,
        },
        Properties::{DEVPKEY_Device_Service, DEVPROP_TYPE_STRING},
    };

    read_bindings(&present_usb_ids()?, |instance| {
        let instance: Vec<u16> = instance.encode_utf16().chain([0]).collect();
        let mut node = 0;
        // SAFETY: The instance ID is NUL-terminated and node is writable.
        let result =
            unsafe { CM_Locate_DevNodeW(&mut node, instance.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
        if result != CR_SUCCESS {
            return Err(format!(
                "Could not find the Windows USB device ({result:#x})."
            ));
        }

        let mut kind = 0;
        let mut value = [0u16; 256];
        let mut bytes = size_of_val(&value) as u32;
        // SAFETY: The buffer is writable for bytes bytes and the output arguments are valid.
        let result = unsafe {
            CM_Get_DevNode_PropertyW(
                node,
                &DEVPKEY_Device_Service,
                &mut kind,
                value.as_mut_ptr().cast(),
                &mut bytes,
                0,
            )
        };
        if result == CR_NO_SUCH_VALUE {
            return Ok(None);
        }
        if result != CR_SUCCESS {
            return Err(format!(
                "Could not read the Windows driver service ({result:#x})."
            ));
        }
        let Some(text) = value
            .get(..bytes as usize / 2)
            .and_then(|units| units.strip_suffix(&[0]))
        else {
            return Err("Windows returned an incomplete driver service name.".into());
        };
        if kind != DEVPROP_TYPE_STRING || bytes % 2 != 0 || text.contains(&0) {
            return Err("Windows returned an invalid driver service name.".into());
        }
        String::from_utf16(text)
            .map(Some)
            .map_err(|_| "Windows returned an invalid driver service name.".into())
    })
}

#[cfg(all(target_os = "windows", any(test, feature = "test-support")))]
pub fn driver_bindings() -> Result<Vec<DriverBinding>, String> {
    Err(super::TEST_DEVICE_REFUSAL.into())
}

#[cfg(test)]
#[test]
fn driver_bindings_use_only_present_matching_usb_nodes() {
    let ids = [
        "USB\\VID_0E41&PID_4650\\parent",
        "usb\\vid_0e41&pid_4650&mi_00\\first",
        "USB\\VID_0E41&PID_4650&MI_01\\second",
        "USB\\VID_0E41&PID_534D\\adapter",
        "USB\\VID_0E41&PID_4650&MI_02\\ignored",
        "PCI\\VID_0E41&PID_4650\\ignored",
    ];
    let buffer: Vec<u16> = ids
        .iter()
        .flat_map(|id| id.encode_utf16().chain([0]))
        .chain([0])
        .collect();
    let rows = read_bindings(&buffer, |id| {
        let service = match id.rsplit('\\').next().unwrap() {
            "parent" => Some("l6podlv"),
            "first" => Some("winusb"),
            "second" => None,
            "adapter" => Some("other"),
            unexpected => panic!("unexpected service lookup for {unexpected}"),
        };
        Ok(service.map(str::to_owned))
    })
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| (row.node, row.service))
            .collect::<Vec<_>>(),
        [
            (DriverNode::PodxtLive, DriverService::Line6PodxtLive),
            (DriverNode::PodxtLiveInterface0, DriverService::WinUsb),
            (DriverNode::PodxtLiveInterface1, DriverService::None),
            (DriverNode::VariaxUsbInterface, DriverService::Other),
        ]
    );
    assert!(read_bindings(&buffer, |_| Err("device disappeared".into())).is_err());
    assert!(
        read_bindings(&[0], |_| panic!("empty inventory"))
            .unwrap()
            .is_empty()
    );
}
