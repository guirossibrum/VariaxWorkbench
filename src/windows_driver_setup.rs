//! Guided WinUSB setup with the Zadig copy bundled in the Windows ZIP (#646).
//!
//! The app installs no driver itself. It lists the connections that still need
//! WinUSB, checks that the bundled Zadig is the pinned upstream release before
//! opening it, explains each Zadig step and how to return to the Line 6 driver,
//! and rechecks the driver binding through the passive status of #645.

use crate::session_log::Operation;
use line6_devices::transport::windows_inventory::{DriverBinding, DriverNode, DriverService};
use std::path::{Path, PathBuf};

/// Zadig's place inside the extracted Windows ZIP, next to the app.
pub const ZADIG_RELATIVE_PATH: &str = "zadig/zadig-2.9.exe";
/// SHA-256 of Zadig 2.9 from libwdi v1.5.1, as pinned in `packaging/windows/package.py`.
pub const ZADIG_SHA256: &str = "4ecaa95df3da3621486a043aef8b3050b8bafe7c901402871e816229ef82039b";

/// What changes when WinUSB replaces the Line 6 driver, shown before the steps.
pub const EFFECT: &str = "While WinUSB is installed, Line 6 Edit and the Line 6 ASIO audio driver cannot use that device. Zadig also adds its own certificate to this PC. The steps under Go back to the Line 6 driver undo both.";

pub const RESTORE_STEPS: [&str; 6] = [
    "Open Device Manager, then open Universal Serial Bus devices.",
    "Right-click the PODxt Live or Variax USB Interface entry and choose Uninstall device.",
    "Tick the box that removes the driver for this device, then choose Uninstall.",
    "Unplug the USB cable and plug it in again. Windows then uses the Line 6 driver, if it is installed.",
    "To remove Zadig's certificate as well, open Manage computer certificates, then delete each certificate whose name contains libwdi under Trusted Root Certification Authorities and under Trusted Publishers.",
    "Open this window again. It shows which driver each connection now uses.",
];

/// Connections the app uses that are not yet bound to WinUSB. The PODxt Live
/// parent node is left out while its interface nodes exist, because Windows'
/// composite driver owns the parent in that case.
pub fn pending(bindings: &[DriverBinding]) -> Vec<DriverNode> {
    let composite = bindings.iter().any(|binding| {
        matches!(
            binding.node,
            DriverNode::PodxtLiveInterface0 | DriverNode::PodxtLiveInterface1
        )
    });
    let mut nodes: Vec<_> = bindings
        .iter()
        .filter(|binding| binding.service != DriverService::WinUsb)
        .filter(|binding| !(composite && binding.node == DriverNode::PodxtLive))
        .map(|binding| binding.node)
        .collect();
    nodes.sort();
    nodes.dedup();
    nodes
}

/// The three USB ID boxes Zadig shows for a node: vendor, product, interface.
pub fn usb_id(node: DriverNode) -> &'static str {
    match node {
        DriverNode::PodxtLive => "0E41 4650",
        DriverNode::PodxtLiveInterface0 => "0E41 4650 00",
        DriverNode::PodxtLiveInterface1 => "0E41 4650 01",
        DriverNode::VariaxUsbInterface => "0E41 534D",
    }
}

pub fn summary(bindings: &[DriverBinding]) -> String {
    if bindings.is_empty() {
        return "No supported Line 6 USB device is present.".into();
    }
    let pending = pending(bindings);
    if pending.is_empty() {
        "Every connection the app uses has the WinUSB driver.".into()
    } else {
        let names: Vec<_> = pending.iter().map(|node| node.label()).collect();
        format!("WinUSB is still needed for: {}.", names.join(", "))
    }
}

/// Zadig steps for the pending nodes, in the order a user follows them.
pub fn setup_steps(pending: &[DriverNode]) -> Vec<String> {
    let mut steps = vec![
        "Choose Open Zadig. When Windows asks whether Zadig may make changes, choose Yes.".into(),
        "In Zadig, open the Options menu and tick List All Devices.".into(),
    ];
    for node in pending {
        steps.push(format!(
            "In the device list, choose the entry whose USB ID reads {} ({}). Next to the green arrow, choose WinUSB, then choose Replace Driver or Install Driver and wait for the success message.",
            usb_id(*node),
            node.label(),
        ));
    }
    steps.push("Close Zadig. This window checks the driver again within two seconds.".into());
    steps
}

pub fn setup_available() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use crate::hardware_gates::{WINDOWS_DRIVER_SETUP_LOCKED, WINDOWS_DRIVER_STATUS_LOCKED};
        if WINDOWS_DRIVER_SETUP_LOCKED || WINDOWS_DRIVER_STATUS_LOCKED {
            return Err("Windows USB driver setup is unavailable in this build.".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    Err("USB driver setup is needed on Windows only.".into())
}

pub fn zadig_path(app: &Path) -> PathBuf {
    app.parent().unwrap_or(app).join(ZADIG_RELATIVE_PATH)
}

/// Refuses a missing or changed Zadig before anything is opened.
pub fn verify_zadig(path: &Path, expected: &str) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let data = std::fs::read(path).map_err(|_| {
        "The bundled Zadig is missing. Extract the whole Windows ZIP again.".to_string()
    })?;
    let digest: String = Sha256::digest(&data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest == expected {
        Ok(())
    } else {
        Err(
            "The bundled Zadig does not match the release. Extract the whole Windows ZIP again."
                .into(),
        )
    }
}

/// Opens the bundled Zadig; Windows shows its own elevation prompt.
pub fn open_zadig() -> Result<(), String> {
    setup_available()?;
    let app =
        std::env::current_exe().map_err(|error| format!("Could not find the app: {error}"))?;
    let zadig = zadig_path(&app);
    verify_zadig(&zadig, ZADIG_SHA256)?;
    crate::session_log::open_program(&zadig)
        .map_err(|error| format!("Could not open Zadig: {error}"))
}

pub fn record_launch(operation: &Operation, result: &Result<(), String>) {
    operation.windows_driver_setup(
        "zadig_launch",
        if result.is_ok() { "opened" } else { "failed" },
    );
}

/// Records the binding check, and the setup offer when a connection needs WinUSB.
pub fn record_check(operation: &Operation, bindings: &[DriverBinding]) {
    if !bindings.is_empty() {
        let ready = pending(bindings).is_empty();
        operation.windows_driver_setup("check", if ready { "ready" } else { "needed" });
        if !ready {
            operation.windows_driver_setup("offer", "shown");
        }
    }
}

pub fn record_restore_guide(operation: &Operation) {
    operation.windows_driver_setup("restore_guide", "shown");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(node: DriverNode, service: DriverService) -> DriverBinding {
        DriverBinding { node, service }
    }

    #[test]
    fn pending_skips_winusb_and_the_composite_parent() {
        let bindings = [
            binding(DriverNode::PodxtLive, DriverService::Other),
            binding(DriverNode::PodxtLiveInterface0, DriverService::WinUsb),
            binding(
                DriverNode::PodxtLiveInterface1,
                DriverService::Line6PodxtLive,
            ),
            binding(DriverNode::VariaxUsbInterface, DriverService::None),
        ];
        assert_eq!(
            pending(&bindings),
            [
                DriverNode::PodxtLiveInterface1,
                DriverNode::VariaxUsbInterface
            ]
        );
        assert_eq!(
            summary(&bindings),
            "WinUSB is still needed for: PODxt Live interface 1, Variax USB Interface."
        );
    }

    #[test]
    fn whole_device_line6_driver_needs_the_parent_node() {
        let bindings = [binding(
            DriverNode::PodxtLive,
            DriverService::Line6PodxtLive,
        )];
        assert_eq!(pending(&bindings), [DriverNode::PodxtLive]);
        let steps = setup_steps(&pending(&bindings));
        assert!(steps[2].contains("USB ID reads 0E41 4650 (PODxt Live)"));
        assert!(steps.last().unwrap().starts_with("Close Zadig."));
    }

    #[test]
    fn post_setup_check_reports_ready_or_absent() {
        let ready = [
            binding(DriverNode::PodxtLive, DriverService::Other),
            binding(DriverNode::PodxtLiveInterface0, DriverService::WinUsb),
            binding(DriverNode::PodxtLiveInterface1, DriverService::WinUsb),
        ];
        assert!(pending(&ready).is_empty());
        assert_eq!(
            summary(&ready),
            "Every connection the app uses has the WinUSB driver."
        );
        assert_eq!(summary(&[]), "No supported Line 6 USB device is present.");
    }

    #[test]
    fn bundled_zadig_must_match_its_pin() {
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Variax Workbench.exe");
        let zadig = zadig_path(&app);
        assert_eq!(zadig, folder.path().join("zadig").join("zadig-2.9.exe"));
        assert!(
            verify_zadig(&zadig, ZADIG_SHA256)
                .unwrap_err()
                .contains("missing")
        );
        std::fs::create_dir(zadig.parent().unwrap()).unwrap();
        std::fs::write(&zadig, b"abc").unwrap();
        assert!(
            verify_zadig(&zadig, ZADIG_SHA256)
                .unwrap_err()
                .contains("does not match")
        );
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(verify_zadig(&zadig, abc), Ok(()));
    }

    #[test]
    fn pin_matches_the_packaging_script() {
        let script = include_str!("../packaging/windows/package.py");
        assert!(script.contains(ZADIG_SHA256));
        assert!(script.contains(&format!("\"{ZADIG_RELATIVE_PATH}\"")));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn setup_is_windows_only_elsewhere() {
        assert_eq!(
            open_zadig(),
            Err("USB driver setup is needed on Windows only.".into())
        );
    }

    #[test]
    fn launch_and_check_rows_are_typed_and_redacted() {
        use crate::session_log::{Endpoint, SessionLog, Severity};
        let folder = tempfile::tempdir().unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Info);
        let operation = Operation::with_log(&log, Endpoint::Workbench);
        record_launch(&operation, &Err("C:\\Users\\private\\zadig".into()));
        let interface = |service| [binding(DriverNode::VariaxUsbInterface, service)];
        record_check(&operation, &interface(DriverService::WinUsb));
        record_check(&operation, &interface(DriverService::None));
        record_restore_guide(&operation);
        drop(guard);
        let contents = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(!contents.contains("private"));
        let rows: Vec<serde_json::Value> = contents
            .lines()
            .map(|row| serde_json::from_str(row).unwrap())
            .filter(|row: &serde_json::Value| row["category"] == "windows_driver_setup")
            .collect();
        let steps: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row["step"].as_str().unwrap(),
                    row["outcome"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            steps,
            [
                ("zadig_launch", "failed"),
                ("check", "ready"),
                ("check", "needed"),
                ("offer", "shown"),
                ("restore_guide", "shown"),
            ]
        );
    }
}
