//! Device commands with explicit consent. The native adapter is excluded from unit tests.
use serde::Serialize;
use std::{ffi::OsString, fmt::Write as _, path::PathBuf};

use crate::{
    cli_actions::{WorkbenchCommand, family_id},
    rig::{DeviceFamily, ProductProfile},
};

#[cfg(all(
    not(test),
    feature = "usb",
    any(target_os = "linux", target_os = "macos")
))]
mod native;
#[cfg(any(
    test,
    all(feature = "usb", any(target_os = "linux", target_os = "macos"))
))]
mod workflow;

mod podxt_edit;
pub use podxt_edit::print_podxt_edit_help;
mod variax_live;
pub use variax_live::VariaxLiveEdit;

#[derive(Debug, PartialEq, Eq)]
enum Action {
    List,
    Status,
    ReadCurrent,
    Recall(line6_devices::family::podxt::Location),
    Backup,
    PodxtEdit(podxt_edit::Request),
    Store(line6_devices::family::podxt::Location, PathBuf),
}

#[derive(Debug, PartialEq, Eq)]
struct Request {
    action: Action,
    family: Option<DeviceFamily>,
    unit: Option<String>,
    json: bool,
    yes: bool,
    confirm: bool,
    output: Option<std::path::PathBuf>,
}

fn parse(command: WorkbenchCommand, args: &[OsString]) -> Result<Request, String> {
    use WorkbenchCommand as W;
    let usage = || format!("Usage: variax-workbench {}", command.spec().usage());
    let tone_slot =
        |slot: &OsString| crate::families::podxt::parse_channel(slot.to_str().ok_or_else(usage)?);
    let (action, family, args) = match command {
        W::DeviceList => (Action::List, None, args),
        W::DeviceStatus => (Action::Status, None, args),
        W::DeviceReadCurrent => (Action::ReadCurrent, None, args),
        W::DeviceBackup => (Action::Backup, None, args),
        W::DeviceRecall => match args {
            [family, channel, rest @ ..] if family == "podxt" => (
                Action::Recall(tone_slot(channel)?),
                Some(DeviceFamily::PodXt),
                rest,
            ),
            _ => return Err(usage()),
        },
        W::DeviceStore => match args {
            [family, slot, backup, rest @ ..]
                if family == "podxt"
                    && !backup.is_empty()
                    && !backup.as_encoded_bytes().starts_with(b"-") =>
            {
                (
                    Action::Store(tone_slot(slot)?, backup.into()),
                    Some(DeviceFamily::PodXt),
                    rest,
                )
            }
            _ => return Err(usage()),
        },
        W::DevicePodxtStage | W::DevicePodxtEdit => {
            let (edit, rest) =
                podxt_edit::Request::parse(args, command == W::DevicePodxtStage, usage)?;
            (Action::PodxtEdit(edit), Some(DeviceFamily::PodXt), rest)
        }
        _ => return Err(usage()),
    };
    let confirmed_action = matches!(
        action,
        Action::Recall(_) | Action::PodxtEdit(_) | Action::Store(..)
    );
    let mut request = Request {
        action,
        family,
        unit: None,
        json: false,
        yes: false,
        confirm: false,
        output: None,
    };
    let action = &request.action;
    let mut args = args.iter().map(|arg| {
        arg.to_str()
            .ok_or("Device arguments must be valid Unicode.")
    });
    while let Some(arg) = args.next().transpose()? {
        match arg {
            "--confirm" if confirmed_action && !request.confirm => {
                request.confirm = true;
            }
            "--json" if !request.json => request.json = true,
            "--yes" if *action != Action::List && !request.yes => request.yes = true,
            "--output" if *action == Action::Backup && request.output.is_none() => {
                let root = args
                    .next()
                    .transpose()?
                    .filter(|root| !root.is_empty() && !root.starts_with('-'))
                    .ok_or_else(usage)?;
                request.output = Some(root.into());
            }
            "--unit" if *action != Action::List && request.unit.is_none() => {
                let id = args
                    .next()
                    .transpose()?
                    .filter(|id| !id.is_empty() && !id.starts_with('-'))
                    .ok_or_else(usage)?;
                request.unit = Some(id.into());
            }
            family
                if *action != Action::List
                    && request.family.is_none()
                    && !family.starts_with('-') =>
            {
                request.family = Some(ProductProfile::ALL.into_iter()
                    .map(ProductProfile::family)
                    .find(|&known| family_id(known) == family)
                    .ok_or_else(|| format!("Unknown family {family:?}. Run 'variax-workbench device capabilities'."))?);
            }
            _ => return Err(usage()),
        }
    }
    if matches!(action, Action::ReadCurrent | Action::Backup)
        && !matches!(
            request.family,
            Some(DeviceFamily::VariaxWorkbench | DeviceFamily::PodXt)
        )
        || *action == Action::Backup && request.output.is_none()
    {
        return Err(usage());
    }
    Ok(request)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Observed,
    BridgeCandidate,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    Verified,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    Staged,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    Unverified,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    Incomplete,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    CleanupFailed,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    SlotStateUnknown,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    Cancelled,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    Refused,
}

#[derive(Debug, Serialize)]
struct UnitReport {
    id: String,
    family: &'static str,
    model: &'static str,
    firmware: Option<String>,
    route: &'static str,
    state: State,
    operations: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings: Option<Settings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recall: Option<Recall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tone: Option<ToneReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backup: Option<BackupReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edit: Option<podxt_edit::ResultRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stored_slot: Option<String>,
}

#[derive(Debug, Serialize)]
struct Recall {
    channel: String,
    tone: String,
    linked_variax: String,
}

#[derive(Debug, Serialize)]
struct Settings {
    scope: &'static str,
    name: String,
    parameters: std::collections::BTreeMap<&'static str, serde_json::Value>,
}

#[derive(Debug, Serialize)]
struct ToneReport {
    name: String,
    summary: Vec<String>,
    controller_values: Vec<u8>,
}

#[derive(Debug, Serialize)]
struct BackupReport {
    path: std::path::PathBuf,
    complete: bool,
    captured_entries: usize,
}

#[derive(Debug, Serialize)]
struct Report {
    units: Vec<UnitReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl Report {
    fn failed(error: impl Into<String>) -> Self {
        Self {
            units: vec![],
            error: Some(error.into()),
        }
    }

    fn render(&self, json: bool) -> Result<String, String> {
        if json {
            return serde_json::to_string_pretty(self).map_err(|error| error.to_string());
        }
        let mut output = String::new();
        for unit in &self.units {
            writeln!(
                output,
                "{}  {}  firmware {}  {}  [{:?}]",
                unit.id,
                unit.model,
                unit.firmware.as_deref().unwrap_or("unknown"),
                unit.route,
                unit.state
            )
            .unwrap();
            if let Some(detail) = &unit.detail {
                writeln!(output, "  {detail}").unwrap();
            }
            if !unit.operations.is_empty() {
                writeln!(output, "  Operations: {}", unit.operations.join(", ")).unwrap();
            }
            if let Some(recall) = &unit.recall {
                writeln!(
                    output,
                    "  Verified channel {}: {:?}",
                    recall.channel, recall.tone
                )
                .unwrap();
                writeln!(
                    output,
                    "  Linked Variax setting in tone: {}",
                    recall.linked_variax
                )
                .unwrap();
            }
            if let Some(tone) = &unit.tone {
                for line in &tone.summary {
                    writeln!(output, "  {line}").unwrap();
                }
            }
            if let Some(backup) = &unit.backup {
                let status = if backup.complete {
                    "Complete"
                } else {
                    "Partial"
                };
                writeln!(output, "  {status} backup: {}", backup.path.display()).unwrap();
            }
            if let Some(edit) = &unit.edit {
                writeln!(output, "  {}", edit.summary()).unwrap();
            }
            if let Some(settings) = &unit.settings {
                writeln!(output, "  {}: {:?}", settings.scope, settings.name).unwrap();
                for (key, value) in &settings.parameters {
                    writeln!(output, "  {key}: {value}").unwrap();
                }
            }
        }
        if let Some(error) = &self.error {
            writeln!(output, "{error}").unwrap();
        } else if self.units.is_empty() {
            writeln!(output, "No supported USB units observed.").unwrap();
        }
        Ok(output.trim_end().into())
    }
}

#[derive(Debug)]
struct Bridge {
    id: String,
    #[cfg(any(
        test,
        all(feature = "usb", any(target_os = "linux", target_os = "macos"))
    ))]
    location: Option<Location>,
    detail: Option<String>,
}

#[cfg(any(
    test,
    all(feature = "usb", any(target_os = "linux", target_os = "macos"))
))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct Location {
    path: String,
    address: u8,
    #[cfg(all(not(test), target_os = "macos"))]
    registry_id: u64,
}

impl Bridge {
    fn report(&self, profile: ProductProfile) -> UnitReport {
        let family = family_id(profile.family());
        let pod = profile == ProductProfile::PodxtLive;
        UnitReport {
            id: format!("{family}:{}", self.id),
            family,
            model: if pod {
                profile.label()
            } else {
                "Variax 300/600"
            },
            firmware: None,
            route: match (cfg!(target_os = "macos"), pod) {
                (true, true) => "macOS USB interface 0",
                (true, false) => "macOS USB interface 1 via PODxt Live",
                (false, true) => "Linux ALSA raw MIDI via PODxt Live USB",
                (false, false) => "Linux USB interface 1 via PODxt Live",
            },
            state: if pod {
                State::Observed
            } else {
                State::BridgeCandidate
            },
            operations: Vec::new(),
            detail: self.detail.clone(),
            settings: None,
            recall: None,
            tone: None,
            backup: None,
            edit: None,
            stored_slot: None,
        }
    }
}

fn list(bridges: &[Bridge]) -> Report {
    let units = bridges
        .iter()
        .flat_map(|bridge| {
            [
                bridge.report(ProductProfile::PodxtLive),
                bridge.report(ProductProfile::Variax600),
            ]
        })
        .collect();
    Report { units, error: None }
}

#[cfg(target_os = "linux")]
fn linux_inventory(
    source: &dyn crate::device_probe::OsMetadataSource,
    address: impl Fn(&str) -> Option<u8>,
) -> Result<Vec<Bridge>, String> {
    use crate::device_probe::{PODXT_LIVE_USB, expected_driver_binding};
    let mut bridges = Vec::new();
    for device in source.usb_devices().map_err(|error| error.to_string())? {
        if (device.vendor_id, device.product_id) != PODXT_LIVE_USB {
            continue;
        }
        let address = address(&device.sysfs_name);
        let drivers_ready = expected_driver_binding(&device);
        let detail = match (address, drivers_ready) {
            (None, _) => Some("USB address unavailable in the OS scan.".into()),
            (_, false) => {
                Some("The expected PODxt Live and Variax drivers are not both bound.".into())
            }
            _ => None,
        };
        bridges.push(Bridge {
            #[cfg(any(test, feature = "usb"))]
            location: address.map(|address| Location {
                path: device.sysfs_name.clone(),
                address,
            }),
            id: device.sysfs_name,
            detail,
        });
    }
    Ok(bridges)
}

fn system_inventory() -> Result<Vec<Bridge>, String> {
    #[cfg(test)]
    return Err("Test builds require an injected device inventory.".into());
    #[cfg(all(not(test), target_os = "linux"))]
    {
        let source = crate::device_probe::LinuxSysfs::new();
        linux_inventory(&source, |path| source.usb_device_address(path))
    }
    #[cfg(all(not(test), feature = "usb", target_os = "macos"))]
    return native::mac_inventory();
    #[cfg(all(
        not(test),
        not(target_os = "linux"),
        not(all(feature = "usb", target_os = "macos"))
    ))]
    Err(crate::offline_device_notice()
        .unwrap_or("Device discovery is unavailable in this build.")
        .into())
}

const CONSENT: &str = "Device access declined by default. Use --yes to let Workbench open the selected route and send read-only requests.";

const RECALL_CONSENT: &str = "Channel recall is declined by default. Supply --yes for device access and --confirm to recall the selected channel.";

pub fn print_recall_help() {
    println!(
        "{RECALL_CONSENT}\nUse a channel from 1A to 32D. Unsaved playing-tone edits block the switch. A saved tone can recall a model on the linked Variax.\nPress Ctrl+C to stop and allow checked release."
    );
}

const STORE_CONSENT: &str = "PODxt Live store is declined by default. Supply --yes for device access and --confirm to store the selected slot.";

fn store_refusal(request: &Request) -> Option<&'static str> {
    if !request.yes || !request.confirm {
        Some(STORE_CONSENT)
    } else if !crate::hardware_gates::STORE_OWNER_APPROVED {
        Some(crate::hardware_gates::PODXT_STORE_APPROVAL_REQUIRED)
    } else {
        None
    }
}

pub fn print_store_help() {
    println!(
        "{STORE_CONSENT}\nUse a tone slot from 1A to 32D and a complete, verified PODxt Live library backup. The candidate comes from that slot's own backup entry.\nPress Ctrl+C to cancel before dispatch. After dispatch, wait for the result and checked release."
    );
}

pub fn print_help_notes() {
    println!("{CONSENT}\nPress Ctrl+C to stop and allow checked release.");
}

pub fn run(command: WorkbenchCommand, args: &[OsString]) -> Result<(), String> {
    let request = parse(command, args)?;
    let _guard = crate::session_log::start(crate::session_log::default_data_root());
    let trace = crate::session_log::Operation::begin(crate::session_log::Endpoint::Workbench);
    let report = match &request.action {
        Action::PodxtEdit(edit) => podxt_edit::run(&request, *edit, &trace),
        Action::List => {
            discover(&trace, system_inventory).map_or_else(Report::failed, |found| list(&found))
        }
        _ => {
            #[cfg(all(
                not(test),
                feature = "usb",
                any(target_os = "linux", target_os = "macos")
            ))]
            {
                workflow::run(&request, &trace, system_inventory, &native::Native)
            }
            #[cfg(not(all(
                not(test),
                feature = "usb",
                any(target_os = "linux", target_os = "macos")
            )))]
            {
                Report::failed(match &request.action {
                    Action::Recall(_) if !request.yes || !request.confirm => RECALL_CONSENT,
                    Action::Recall(_) => "Channel recall requires a supported USB build.",
                    Action::Store(..) => store_refusal(&request)
                        .unwrap_or("PODxt Live store requires a supported USB build."),
                    _ if request.yes => {
                        "Device verification and reads require a supported USB build."
                    }
                    _ => CONSENT,
                })
            }
        }
    };
    println!("{}", report.render(request.json)?);
    match report.error {
        Some(error) if request.json => Err(error),
        Some(_) => Err("Device command stopped.".into()),
        None => Ok(()),
    }
}

fn discover(
    trace: &crate::session_log::Operation,
    inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
) -> Result<Vec<Bridge>, String> {
    use crate::{
        hardware_gates::{Gate, run_if_unlocked},
        session_log::{ConnectionOutcome as Outcome, ConnectionRoute, ConnectionStage},
    };
    let record =
        |outcome| trace.connection(ConnectionRoute::Unspecified, ConnectionStage::Scan, outcome);
    record(Outcome::Started);
    let result = run_if_unlocked(Gate::OsDiscovery, inventory);
    record(match &result {
        Ok(bridges) if bridges.is_empty() => Outcome::NoDevice,
        Ok(_) => Outcome::Observed,
        Err(_) => Outcome::Failed,
    });
    result
}
