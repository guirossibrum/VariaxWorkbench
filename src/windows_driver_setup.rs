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
pub const EFFECT: &str = "While WinUSB is installed, Line 6 Edit and the Line 6 ASIO audio driver cannot use that device. Zadig also adds its own certificate to this PC. None of these steps deletes the Line 6 driver from this PC; keep the Line 6 driver installer anyway, in case it is needed. The steps under Go back to the Line 6 driver undo the change.";

/// Returning to the Line 6 driver. Only Zadig's WinUSB package is deleted;
/// the Line 6 package stays in Windows' driver store. Untested on Windows
/// hardware (#646).
pub const RESTORE_STEPS: [&str; 7] = [
    "Open Device Manager.",
    "For each PODxt Live interface or Variax USB Interface that uses WinUSB, right-click it and choose Uninstall device. Tick the box that removes the driver for this device, which removes only Zadig's WinUSB package, then choose Uninstall.",
    "If you changed the whole PODxt Live to USB Composite Device, right-click PODxt Live, choose Update driver, Browse my computer for drivers, then Let me pick from a list, and choose the Line 6 entry.",
    "Unplug the USB cable and plug it in again.",
    "If Windows offers no Line 6 driver, it is no longer on this PC. Reinstall it with Line 6's driver installer for that device, then plug the device in again.",
    "To remove Zadig's certificate as well, open Manage computer certificates, then delete each certificate whose name contains libwdi under Trusted Root Certification Authorities and under Trusted Publishers.",
    "Open this window again. It reports which driver each connection now uses.",
];

/// Steps when a driver owns the whole PODxt Live, so Windows hides its two
/// interfaces from Zadig. Picking Windows' own USB Composite Device keeps the
/// Line 6 package for restoring. Inferred from Windows' composite-device
/// handling and untested on Windows hardware (#646).
pub const WHOLE_DEVICE_STEPS: [&str; 4] = [
    "Open Device Manager and find the PODxt Live.",
    "Right-click it and choose Update driver, Browse my computer for drivers, then Let me pick from a list. Leave Show compatible hardware ticked, choose USB Composite Device, then Next. The Line 6 driver stays on this PC for restoring later.",
    "Unplug the USB cable and plug it in again. Windows should then list PODxt Live interface 0 and interface 1 separately, and this window offers Zadig for each.",
    "These steps are untested on Windows hardware. If the interfaces do not appear, save the session log and report it.",
];

/// What the restore guide can tell from the current bindings: whether the
/// Line 6 driver is back, or what to do when no driver is in use.
pub fn restore_status(bindings: &[DriverBinding]) -> Vec<String> {
    let service = |node| {
        bindings
            .iter()
            .find(|binding| binding.node == node)
            .map(|binding| binding.service)
    };
    let mut status = Vec::new();
    let podxt = [
        DriverNode::PodxtLive,
        DriverNode::PodxtLiveInterface0,
        DriverNode::PodxtLiveInterface1,
    ];
    // Every PODxt binding counts, so a leftover WinUSB binding is never hidden
    // by a Line 6 binding on another node or unit.
    let podxt_with = |wanted: DriverService| -> Vec<&'static str> {
        let mut nodes: Vec<_> = bindings
            .iter()
            .filter(|binding| podxt.contains(&binding.node) && binding.service == wanted)
            .map(|binding| binding.node.label())
            .collect();
        nodes.dedup();
        nodes
    };
    let (line6, winusb) = (
        podxt_with(DriverService::Line6PodxtLive),
        podxt_with(DriverService::WinUsb),
    );
    let any_podxt = bindings.iter().any(|binding| podxt.contains(&binding.node));
    if !winusb.is_empty() {
        status.push(format!(
            "PODxt Live: WinUSB is still in use on {}. Restoring is not complete.",
            winusb.join(", ")
        ));
    }
    if !line6.is_empty() && winusb.is_empty() {
        status.push("PODxt Live: the Line 6 driver is in use.".into());
    } else if !line6.is_empty() {
        status.push(format!(
            "PODxt Live: the Line 6 driver is in use on {}.",
            line6.join(", ")
        ));
    } else if any_podxt && winusb.is_empty() {
        status.push("PODxt Live: the Line 6 driver is not in use. Choose it as in step 3; if Windows does not offer it, reinstall it with Line 6's driver installer.".into());
    }
    match service(DriverNode::VariaxUsbInterface) {
        Some(DriverService::WinUsb) => status.push("Variax USB Interface: WinUSB is still in use.".into()),
        Some(DriverService::None) => status.push("Variax USB Interface: no driver is in use. If Windows does not offer the Line 6 driver, reinstall it with Line 6's driver installer.".into()),
        Some(_) => status.push("Variax USB Interface: WinUSB is no longer in use.".into()),
        None => {}
    }
    status
}

const REQUIRED_PODXT: [DriverNode; 2] = [
    DriverNode::PodxtLiveInterface0,
    DriverNode::PodxtLiveInterface1,
];

/// The WinUSB state of every connection the app needs. A PODxt Live needs
/// WinUSB on both interfaces 0 and 1; the parent node never counts, and an
/// interface Windows has not listed is never reported ready.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Required connections Windows lists with another driver or none.
    pub needs_winusb: Vec<DriverNode>,
    /// Required PODxt Live interfaces Windows has not listed.
    pub missing: Vec<DriverNode>,
    /// A driver owns the whole PODxt Live, so neither interface is listed.
    pub whole_device: bool,
    /// Required connections already on WinUSB.
    pub winusb: Vec<DriverNode>,
}

impl Check {
    pub fn new(bindings: &[DriverBinding]) -> Self {
        let service = |node| {
            bindings
                .iter()
                .find(|binding| binding.node == node)
                .map(|binding| binding.service)
        };
        let mut check = Self::default();
        let mut sort = |node, service: Option<DriverService>| match service {
            Some(DriverService::WinUsb) => check.winusb.push(node),
            Some(_) => check.needs_winusb.push(node),
            None => check.missing.push(node),
        };
        let podxt = service(DriverNode::PodxtLive).is_some()
            || REQUIRED_PODXT.iter().any(|node| service(*node).is_some());
        let interfaces = REQUIRED_PODXT.iter().any(|node| service(*node).is_some());
        if podxt && !interfaces {
            check.whole_device = true;
        } else if podxt {
            for node in REQUIRED_PODXT {
                sort(node, service(node));
            }
        }
        if let Some(variax) = service(DriverNode::VariaxUsbInterface) {
            sort(DriverNode::VariaxUsbInterface, Some(variax));
        }
        check
    }

    pub fn present(&self) -> bool {
        self.whole_device
            || !(self.needs_winusb.is_empty() && self.missing.is_empty() && self.winusb.is_empty())
    }

    pub fn ready(&self) -> bool {
        self.present()
            && !self.whole_device
            && self.needs_winusb.is_empty()
            && self.missing.is_empty()
    }

    /// Zadig can help only with connections Windows already lists.
    pub fn can_open_zadig(&self) -> bool {
        !self.needs_winusb.is_empty()
    }

    pub fn summary(&self) -> String {
        if !self.present() {
            return "No supported Line 6 USB device is present.".into();
        }
        let names = |nodes: &[DriverNode]| {
            nodes
                .iter()
                .map(|node| node.label())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if self.ready() {
            return format!(
                "Every connection the app uses has the WinUSB driver: {}.",
                names(&self.winusb)
            );
        }
        let mut parts = Vec::new();
        if self.whole_device {
            parts.push("A driver is bound to the whole PODxt Live, so Windows does not list its interfaces 0 and 1.".to_string());
        }
        if !self.missing.is_empty() {
            parts.push(format!("Windows has not listed: {}.", names(&self.missing)));
        }
        if !self.needs_winusb.is_empty() {
            parts.push(format!(
                "WinUSB is still needed for: {}.",
                names(&self.needs_winusb)
            ));
        }
        if !self.winusb.is_empty() {
            parts.push(format!("Already on WinUSB: {}.", names(&self.winusb)));
        }
        parts.join(" ")
    }

    /// The steps a user follows, in order; empty when ready.
    pub fn steps(&self) -> Vec<String> {
        let mut steps: Vec<String> = Vec::new();
        if self.whole_device {
            steps.extend(WHOLE_DEVICE_STEPS.iter().map(|step| step.to_string()));
        }
        if !self.missing.is_empty() {
            steps.push("Unplug the PODxt Live and plug it in again, then wait until this window lists both PODxt Live interfaces.".into());
        }
        if self.can_open_zadig() {
            steps.extend([
                "Choose Open Zadig. When Windows asks whether Zadig may make changes, choose Yes."
                    .to_string(),
                "In Zadig, open the Options menu and tick List All Devices.".to_string(),
            ]);
            for node in &self.needs_winusb {
                if let Some(id) = usb_id(*node) {
                    steps.push(format!(
                        "In the device list, choose the entry whose USB ID reads {id} ({}). Next to the green arrow, choose WinUSB, then choose Replace Driver or Install Driver and wait for the success message.",
                        node.label(),
                    ));
                }
            }
            steps.push(
                "Close Zadig. This window checks the driver again within two seconds.".into(),
            );
        }
        steps
    }
}

/// The USB ID boxes Zadig shows for a connection that may take WinUSB. The
/// PODxt Live parent has none: WinUSB on the whole device is not the route.
pub fn usb_id(node: DriverNode) -> Option<&'static str> {
    match node {
        DriverNode::PodxtLive => None,
        DriverNode::PodxtLiveInterface0 => Some("0E41 4650 00"),
        DriverNode::PodxtLiveInterface1 => Some("0E41 4650 01"),
        DriverNode::VariaxUsbInterface => Some("0E41 534D"),
    }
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
    let check = Check::new(bindings);
    if check.present() {
        let ready = check.ready();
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

    use DriverNode::{PodxtLive, PodxtLiveInterface0 as Mi0, PodxtLiveInterface1 as Mi1};
    use DriverService::{Line6PodxtLive, Other, WinUsb};

    #[test]
    fn parent_only_inventory_is_not_ready_and_never_offers_zadig_for_the_parent() {
        for service in [Line6PodxtLive, WinUsb] {
            let check = Check::new(&[binding(PodxtLive, service)]);
            assert!(check.whole_device && !check.ready() && !check.can_open_zadig());
            assert!(check.summary().contains("whole PODxt Live"));
            let steps = check.steps().join(" ");
            assert!(steps.contains("USB Composite Device") && !steps.contains("Zadig."));
            assert!(!steps.contains("0E41 4650 "), "{steps}");
        }
    }

    #[test]
    fn one_listed_interface_is_never_ready() {
        for (present, absent) in [(Mi0, Mi1), (Mi1, Mi0)] {
            let check = Check::new(&[binding(PodxtLive, Other), binding(present, WinUsb)]);
            assert_eq!(check.missing, [absent]);
            assert!(!check.ready() && !check.can_open_zadig());
            assert!(
                check
                    .summary()
                    .contains(&format!("Windows has not listed: {}.", absent.label()))
            );
            assert!(check.steps()[0].starts_with("Unplug the PODxt Live"));
        }
        let check = Check::new(&[binding(Mi0, Line6PodxtLive)]);
        assert_eq!(
            (check.needs_winusb.as_slice(), check.missing.as_slice()),
            ([Mi0].as_slice(), [Mi1].as_slice())
        );
        assert!(
            check
                .steps()
                .iter()
                .any(|step| step.contains("0E41 4650 00"))
        );
    }

    #[test]
    fn parent_only_podxt_beside_a_variax_still_gets_the_variax_zadig_steps() {
        let check = Check::new(&[
            binding(PodxtLive, Line6PodxtLive),
            binding(DriverNode::VariaxUsbInterface, DriverService::None),
        ]);
        assert!(check.whole_device && check.can_open_zadig() && !check.ready());
        let steps = check.steps();
        assert!(steps[0].starts_with("Open Device Manager and find the PODxt Live."));
        assert!(
            steps
                .iter()
                .any(|step| step.contains("0E41 534D (Variax USB Interface)"))
        );
        assert!(!steps.iter().any(|step| step.contains("0E41 4650")));
        assert!(steps.last().unwrap().starts_with("Close Zadig."));
    }

    #[test]
    fn whole_device_setup_keeps_the_line6_package_and_restore_reports_each_outcome() {
        let whole = WHOLE_DEVICE_STEPS.join(" ");
        assert!(whole.contains("USB Composite Device") && whole.contains("stays on this PC"));
        assert!(!whole.contains("removes the driver"));
        assert!(EFFECT.contains("None of these steps deletes the Line 6 driver"));

        // Fake flow: Line 6 on the whole device, then composite with WinUSB, then restore.
        let line6 = [binding(PodxtLive, Line6PodxtLive)];
        assert!(Check::new(&line6).whole_device);
        assert_eq!(
            restore_status(&line6),
            ["PODxt Live: the Line 6 driver is in use."]
        );

        let setup = [
            binding(PodxtLive, Other),
            binding(Mi0, WinUsb),
            binding(Mi1, WinUsb),
        ];
        assert!(Check::new(&setup).ready());
        assert_eq!(
            restore_status(&setup),
            [
                "PODxt Live: WinUSB is still in use on PODxt Live interface 0, PODxt Live interface 1. Restoring is not complete."
            ]
        );

        // Mixed: Line 6 back on the whole device while an interface still reports WinUSB.
        let mixed = [binding(PodxtLive, Line6PodxtLive), binding(Mi1, WinUsb)];
        assert_eq!(
            restore_status(&mixed),
            [
                "PODxt Live: WinUSB is still in use on PODxt Live interface 1. Restoring is not complete.",
                "PODxt Live: the Line 6 driver is in use on PODxt Live.",
            ]
        );

        let restored = [binding(PodxtLive, Line6PodxtLive)];
        assert_eq!(
            restore_status(&restored),
            ["PODxt Live: the Line 6 driver is in use."]
        );

        // The Line 6 package is no longer on the PC: no driver, interfaces listed bare.
        for unavailable in [
            vec![binding(PodxtLive, DriverService::None)],
            vec![
                binding(PodxtLive, Other),
                binding(Mi0, DriverService::None),
                binding(Mi1, DriverService::None),
            ],
        ] {
            let status = restore_status(&unavailable).join(" ");
            assert!(
                status.contains("not in use")
                    && status.contains("reinstall it with Line 6's driver installer"),
                "{status}"
            );
        }
        let variax = [binding(DriverNode::VariaxUsbInterface, DriverService::None)];
        assert!(restore_status(&variax)[0].contains("reinstall it with Line 6's driver installer"));
        let restore = RESTORE_STEPS.join(" ");
        assert!(restore.contains("removes only Zadig's WinUSB package"));
        assert!(restore.contains("no longer on this PC"));
    }

    #[test]
    fn both_interfaces_on_winusb_are_ready_and_reported() {
        let check = Check::new(&[
            binding(PodxtLive, Other),
            binding(Mi0, WinUsb),
            binding(Mi1, WinUsb),
        ]);
        assert!(check.ready() && check.steps().is_empty());
        assert_eq!(
            check.summary(),
            "Every connection the app uses has the WinUSB driver: PODxt Live interface 0, PODxt Live interface 1."
        );
    }

    #[test]
    fn wrong_drivers_get_zadig_steps_per_interface_and_variax() {
        let check = Check::new(&[
            binding(PodxtLive, Other),
            binding(Mi0, WinUsb),
            binding(Mi1, Line6PodxtLive),
            binding(DriverNode::VariaxUsbInterface, DriverService::None),
        ]);
        assert_eq!(check.needs_winusb, [Mi1, DriverNode::VariaxUsbInterface]);
        assert_eq!(
            check.summary(),
            "WinUSB is still needed for: PODxt Live interface 1, Variax USB Interface. Already on WinUSB: PODxt Live interface 0."
        );
        let steps = check.steps();
        assert!(steps.iter().any(|step| step.contains("0E41 4650 01")));
        assert!(steps.iter().any(|step| step.contains("0E41 534D")));
        assert!(steps.last().unwrap().starts_with("Close Zadig."));
        assert!(!Check::new(&[]).present());
        assert_eq!(
            Check::new(&[]).summary(),
            "No supported Line 6 USB device is present."
        );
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
