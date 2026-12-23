//! Read-only Windows driver binding diagnostic shared by the desktop and CLI.

use crate::session_log::Operation;
pub use line6_devices::transport::windows_inventory::DriverBinding;

pub fn read() -> Result<Vec<DriverBinding>, String> {
    #[cfg(target_os = "windows")]
    {
        use crate::hardware_gates::{Gate, WINDOWS_DRIVER_STATUS_LOCKED, run_if_unlocked};
        if WINDOWS_DRIVER_STATUS_LOCKED {
            return Err("Windows USB driver status is unavailable in this build.".into());
        }
        run_if_unlocked(
            Gate::OsDiscovery,
            line6_devices::transport::windows_inventory::driver_bindings,
        )
    }
    #[cfg(not(target_os = "windows"))]
    Err("USB driver status is available on Windows only.".into())
}

pub fn describe(binding: &DriverBinding) -> String {
    format!("{} — {}", binding.node.label(), binding.service.label())
}

pub fn record(operation: &Operation, bindings: &[DriverBinding]) {
    for binding in bindings {
        operation.windows_driver_binding(binding.node.label(), binding.service.label());
    }
}

#[cfg(test)]
#[test]
fn windows_driver_status_formats_and_logs_redacted_fake_bindings() {
    use crate::session_log::{Endpoint, SessionLog, Severity};
    use line6_devices::transport::windows_inventory::{DriverNode, DriverService};

    let binding = DriverBinding {
        node: DriverNode::PodxtLiveInterface1,
        service: DriverService::WinUsb,
    };
    assert_eq!(describe(&binding), "PODxt Live interface 1 — WinUSB");

    let folder = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(folder.path().into()), Severity::Info);
    record(&Operation::with_log(&log, Endpoint::Workbench), &[binding]);
    drop(guard);
    let contents = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    let row = contents
        .lines()
        .map(|row| serde_json::from_str::<serde_json::Value>(row).unwrap())
        .find(|row| row["category"] == "windows_driver_binding")
        .unwrap();
    assert_eq!(row["node"], "PODxt Live interface 1");
    assert_eq!(row["service"], "WinUSB");
    assert!(row.get("instance").is_none());
}
