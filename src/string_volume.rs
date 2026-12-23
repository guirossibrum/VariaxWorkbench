//! Shared admission and backup evidence for String Volume Setup.
use crate::hardware_gates::{Gate, is_locked, run_if_unlocked};
use line6_devices::{
    family::variax::string_levels::{
        self, APPROVED_STRING_LEVEL_EDIT, APPROVED_STRING_LEVEL_READ, APPROVED_STRING_LEVEL_STORE,
        Levels, StoreRequestSent,
    },
    gate::{GatePolicy, Operation},
    session::RouteClass,
};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const EDIT_UNAVAILABLE: &str =
    "Requires an idle, verified guitar and enabled string-level reads and temporary edits.";
pub const STORE_UNAVAILABLE: &str = "Storing global levels is disabled in this build.";

const EDIT_GATES: [Gate; 5] = [
    Gate::OsDiscovery,
    Gate::IdentityRequest,
    Gate::CurrentSettingsRead,
    Gate::FullBackupRead,
    Gate::EditBufferWrite,
];

pub fn route_supported(route: RouteClass) -> bool {
    match route {
        RouteClass::LinuxVariaxViaPodxtUsb
        | RouteClass::LinuxVariaxUsbInterface
        | RouteClass::MacVariaxViaPodxtUsb
        | RouteClass::MacVariaxUsbInterface => true,
        RouteClass::WindowsVariaxUsbInterface => {
            !crate::hardware_gates::WINDOWS_VARIAX_USB_INTERFACE_LOCKED
        }
        #[cfg(feature = "usb")]
        RouteClass::WindowsVariaxViaPodxtUsb => {
            use line6_devices::transport::usb::{
                WINDOWS_PODXT_LIVE_USB_LOCKED, WINDOWS_VARIAX_VDI_LOCKED,
            };

            !WINDOWS_PODXT_LIVE_USB_LOCKED && !WINDOWS_VARIAX_VDI_LOCKED
        }
        _ => false,
    }
}

pub fn check_editor_identity(
    identity: &line6_devices::identity::Identity,
    expected_500: Option<bool>,
) -> Result<(), String> {
    use line6_devices::family::variax::procedures;

    if expected_500 != Some(false) && procedures::is_variax_500_read_only_identity(identity) {
        if crate::hardware_gates::VARIAX_500_STRING_VOLUME_LOCKED {
            return Err("Variax 500/700 String Volume Setup is disabled in this build.".into());
        }
        return Ok(());
    }
    if expected_500 == Some(true) {
        return Err("Expected Variax 500/700 firmware 3.10 on this attachment.".into());
    }
    procedures::check_identity(identity)
}

pub fn editing_approved() -> bool {
    APPROVED_STRING_LEVEL_READ
        && APPROVED_STRING_LEVEL_EDIT
        && EDIT_GATES.into_iter().all(|gate| !is_locked(gate))
}

pub fn store_approved() -> bool {
    APPROVED_STRING_LEVEL_STORE && !is_locked(Gate::StoreRestore)
}

pub fn check_edit_approval() -> Result<(), String> {
    if !editing_approved() {
        return Err(EDIT_UNAVAILABLE.into());
    }
    for gate in EDIT_GATES {
        run_if_unlocked(gate, || Ok(()))?;
    }
    Ok(())
}

pub struct StringVolumePolicy;
impl GatePolicy for StringVolumePolicy {
    fn allows(&self, operation: Operation) -> bool {
        match operation {
            Operation::VariaxIdentity => !is_locked(Gate::IdentityRequest),
            Operation::VariaxRead => editing_approved(),
            Operation::VariaxEditBufferWrite => editing_approved(),
            Operation::VariaxStoreRestore => store_approved(),
            _ => false,
        }
    }
}

// The dialog loop exercises the evidence workflow through a fake edit session
// without exposing an override for the store switch.
pub trait EditSession {
    fn original(&self) -> Levels;
    fn backup_folder(&self) -> &Path;
    fn set_ram(&mut self, levels: Levels) -> Result<Levels, String>;
    fn restore_ram(&mut self) -> Result<(), String>;
    fn request_store(&mut self) -> Result<StoreRequestSent, String>;
}

impl<L: line6_devices::session::Link> EditSession for string_levels::Edit<'_, '_, L> {
    fn original(&self) -> Levels {
        self.original()
    }
    fn backup_folder(&self) -> &Path {
        self.backup_folder()
    }
    fn set_ram(&mut self, levels: Levels) -> Result<Levels, String> {
        self.set_ram(levels)
    }
    fn restore_ram(&mut self) -> Result<(), String> {
        self.restore_ram()
    }
    fn request_store(&mut self) -> Result<StoreRequestSent, String> {
        run_if_unlocked(Gate::StoreRestore, || self.request_store())
    }
}

pub fn verify_ram_backup(backup: &Path, original: Levels) -> Result<(), String> {
    let path = backup.join(string_levels::BACKUP_FILE);
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Could not verify {}: {error}", path.display()))?;
    if bytes != original.backup_bytes()
        || !line6_devices::backup::verified_manifest_entries(backup)?
            .iter()
            .any(|name| name == string_levels::BACKUP_FILE)
    {
        return Err(format!(
            "String-level RAM backup did not verify: {}",
            backup.display()
        ));
    }
    Ok(())
}

pub fn store_evidence_path(backup_folder: &Path) -> PathBuf {
    backup_folder.with_extension("before-store-ram.bin")
}

pub fn save_store_evidence(backup: &Path, verified: Levels) -> Result<(), String> {
    let evidence = store_evidence_path(backup);
    crate::document::save_new(&evidence, &verified.backup_bytes()).map_err(|error| {
        format!(
            "Store request not sent. Could not save pre-store RAM evidence at {}: {error}",
            evidence.display()
        )
    })
}

pub fn backup_name() -> Result<String, String> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "variax-string-levels-{}-{:09}",
        line6_devices::backup::utc(time.as_secs()).0,
        time.subsec_nanos()
    ))
}

#[cfg(test)]
#[test]
fn string_volume_routes_match_editor_and_cli_scope() {
    use RouteClass::*;
    for route in [
        LinuxVariaxViaPodxtUsb,
        LinuxVariaxUsbInterface,
        MacVariaxViaPodxtUsb,
        MacVariaxUsbInterface,
    ] {
        assert!(route_supported(route), "{route:?}");
    }
    assert_eq!(
        route_supported(WindowsVariaxUsbInterface),
        !crate::hardware_gates::WINDOWS_VARIAX_USB_INTERFACE_LOCKED
    );
    #[cfg(feature = "usb")]
    {
        use line6_devices::transport::usb::{
            WINDOWS_PODXT_LIVE_USB_LOCKED, WINDOWS_VARIAX_VDI_LOCKED,
        };
        assert_eq!(
            route_supported(WindowsVariaxViaPodxtUsb),
            !WINDOWS_PODXT_LIVE_USB_LOCKED && !WINDOWS_VARIAX_VDI_LOCKED
        );
    }
    #[cfg(not(feature = "usb"))]
    assert!(!route_supported(WindowsVariaxViaPodxtUsb));
    assert!(!route_supported(Unspecified));
}

#[cfg(test)]
#[test]
fn variax_500_dialog_requires_its_switch_and_exact_identity() {
    let mut identity = line6_devices::identity::Identity {
        manufacturer: [0, 1, 12],
        family: 7,
        member: 0,
        version: *b"0310",
    };
    for expected in [None, Some(true)] {
        assert_eq!(
            check_editor_identity(&identity, expected).is_ok(),
            !crate::hardware_gates::VARIAX_500_STRING_VOLUME_LOCKED
        );
    }
    identity.version = *b"0305";
    assert!(check_editor_identity(&identity, None).is_err());
    assert!(check_editor_identity(&identity, Some(true)).is_err());
    identity.member = 4;
    identity.version = *b"0310";
    assert!(check_editor_identity(&identity, None).is_ok());
    assert!(check_editor_identity(&identity, Some(false)).is_ok());
    assert!(check_editor_identity(&identity, Some(true)).is_err());
}
