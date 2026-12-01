use super::*;
use line6_devices::{
    backup::BackupFolder,
    family::podxt::{BankKind, Location as Slot, PodxtRequest},
};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scenario {
    Verified,
    WrongOriginal,
    Silent,
    WrongReadback,
    CancelBeforeDispatch,
    CancelAfterDispatch,
}

fn slot() -> Slot {
    crate::families::podxt::parse_channel("17B").unwrap()
}

pub(super) fn tone() -> Vec<u8> {
    let mut raw = vec![0; podxt::EDIT_BUFFER_LEN];
    raw[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    raw[7..19].copy_from_slice(b"Private tone");
    raw[167] = 0xf7;
    raw
}

impl Scenario {
    pub(super) fn steps(self, identity: Vec<u8>) -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
        let mut steps = vec![(PodxtRequest::Identity.bytes(), Some(identity.clone()))];
        if identity != crate::identity_stage::bridge_reply() {
            return steps;
        }
        let read = PodxtRequest::Stored(slot()).bytes();
        let raw = tone();
        let mut changed = raw.clone();
        changed[39 + 13] = 1;
        let original = if self == Self::WrongOriginal {
            changed.clone()
        } else {
            raw.clone()
        };
        steps.push((read.clone(), Some(original)));
        if matches!(self, Self::WrongOriginal | Self::CancelBeforeDispatch) {
            return steps;
        }
        let mut store = vec![0xf0, 0, 1, 0x0c, 3, 0x71, 0x0a, 1, 65];
        store.extend_from_slice(&raw[7..]);
        steps.push((store, None));
        let ack = (self != Self::Silent).then(|| vec![0xf0, 0, 1, 0x0c, 3, 0x50, 0xf7]);
        steps.push((vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7], ack));
        if self != Self::Silent {
            let readback = if self == Self::WrongReadback {
                changed
            } else {
                raw
            };
            steps.push((read, Some(readback)));
        }
        steps
    }

    pub(super) fn cancel_on(self, bytes: &[u8]) -> bool {
        match self {
            Self::CancelBeforeDispatch => bytes == PodxtRequest::Stored(slot()).bytes(),
            Self::CancelAfterDispatch => bytes.get(5) == Some(&0x71),
            _ => false,
        }
    }
}

pub(super) fn backup(root: &Path) -> std::path::PathBuf {
    let mut folder = BackupFolder::create(root, "private-backup").unwrap();
    folder.record("PODxt Live library backup at 2024-01-01 00:00:00 UTC.".into());
    folder
        .file("identity.syx", &crate::identity_stage::bridge_reply())
        .unwrap();
    let raw = tone();
    for location in Slot::all(&BankKind::ALL) {
        folder
            .file(&podxt::backup::podxt_entry_name(location), &raw)
            .unwrap();
    }
    folder.finish(true).unwrap()
}

fn request(backup: &Path, unit: Option<&str>) -> Request {
    let mut args = vec![
        "podxt".into(),
        "17B".into(),
        backup.as_os_str().into(),
        "--yes".into(),
        "--confirm".into(),
    ];
    if let Some(unit) = unit {
        args.extend(["--unit".into(), unit.into()]);
    }
    parse(W::DeviceStore, &args).unwrap()
}

fn admitted(
    request: &Request,
    trace: &Trace,
    fake: &Fake,
    inventory: impl FnOnce() -> Vec<Bridge>,
) -> Report {
    let Action::Store(slot, path) = &request.action else {
        unreachable!()
    };
    // Exercise the admitted workflow with scripted links. The production entry
    // point is tested separately and keeps the real approval switch closed.
    crate::hardware_gates::run_podxt_store(|| {
        super::super::store::run_admitted(
            request,
            *slot,
            path.as_deref(),
            trace,
            || Ok(inventory()),
            fake,
        )
    })
    .unwrap_or_else(Report::failed)
}

fn run_case(fake: &Fake) -> Report {
    let temp = tempfile::tempdir().unwrap();
    let backup = backup(temp.path());
    invoke(
        W::DeviceStore,
        &[
            "podxt",
            "17B",
            backup.to_str().unwrap(),
            "--yes",
            "--confirm",
        ],
        fake,
        fixture,
    )
}

#[test]
fn consent_refuses_before_discovery_or_backup_verification() {
    let fake = Fake::default();
    for (flags, expected) in [
        (&["--yes"][..], STORE_CONSENT),
        (&["--confirm"], STORE_CONSENT),
    ] {
        let mut args = vec!["podxt", "17B", "missing-backup"];
        args.extend_from_slice(flags);
        let result = invoke(W::DeviceStore, &args, &fake, || {
            panic!("unexpected discovery")
        });
        assert_eq!(result.error.as_deref(), Some(expected));
        assert!(fake.opened.borrow().is_empty());
    }
}

#[test]
fn missing_backup_refuses_before_discovery_or_open() {
    let temp = tempfile::tempdir().unwrap();
    let fake = Fake::default();
    let result = admitted(
        &request(&temp.path().join("absent"), None),
        &Trace::begin(Endpoint::Podxt),
        &fake,
        || panic!("discovery without a verified backup"),
    );
    assert!(result.error.unwrap().contains("MANIFEST.sha256"));
    assert!(fake.opened.borrow().is_empty());
}

#[test]
fn verifies_addressed_readback_and_checked_release() {
    let fake = Fake {
        store: Some(Scenario::Verified),
        ..Fake::default()
    };
    let result = run_case(&fake);
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(fake.closed.get(), 1);
    let json: serde_json::Value = serde_json::from_str(&result.render(true).unwrap()).unwrap();
    assert_eq!(json["units"][0]["state"], "verified");
    assert_eq!(json["units"][0]["stored_slot"], "17B");
}

#[test]
fn mismatched_identity_or_slot_refuses_before_dispatch() {
    for (unverified_pod, scenario, wanted) in [
        (
            true,
            Scenario::Verified,
            "The verified target is PODxt Live firmware 3.01.",
        ),
        (
            false,
            Scenario::WrongOriginal,
            "differs from its verified backup",
        ),
    ] {
        let fake = Fake {
            unverified_pod,
            store: Some(scenario),
            ..Fake::default()
        };
        let result = run_case(&fake);
        assert_eq!(fake.closed.get(), 1);
        let row = &result.units[0];
        assert_eq!(row.state, State::Refused);
        assert!(row.detail.as_deref().unwrap().contains(wanted), "{row:?}");
        assert!(row.stored_slot.is_none());
    }
}

#[test]
fn uncertainty_stops_traffic_and_survives_a_release_failure() {
    for (scenario, message) in [
        (
            Scenario::Silent,
            "No PODxt store reply (03 50/03 51) within 7 seconds.",
        ),
        (Scenario::WrongReadback, "did not read back byte for byte"),
    ] {
        for release_fails in [None, Some(ProductProfile::PodxtLive)] {
            let fake = Fake {
                store: Some(scenario),
                release_fails,
                ..Fake::default()
            };
            let result = run_case(&fake);
            let row = &result.units[0];
            assert_eq!(fake.closed.get(), 1);
            assert_eq!(
                row.state,
                if release_fails.is_some() {
                    State::CleanupFailed
                } else {
                    State::SlotStateUnknown
                }
            );
            assert!(result.error.is_some() && row.stored_slot.is_none());
            let detail = row.detail.as_deref().unwrap();
            assert!(detail.starts_with("Slot 17B state unknown."), "{detail}");
            assert!(detail.contains(message), "{detail}");
            if release_fails.is_some() {
                assert!(detail.contains("Checked release also failed"), "{detail}");
            }
        }
    }
}

#[test]
fn verified_readback_with_failed_release_refuses_success() {
    let fake = Fake {
        store: Some(Scenario::Verified),
        release_fails: Some(ProductProfile::PodxtLive),
        ..Fake::default()
    };
    let result = run_case(&fake);
    assert!(result.error.is_some());
    assert_eq!(fake.closed.get(), 1);
    assert_eq!(result.units[0].state, State::CleanupFailed);
    assert!(result.units[0].stored_slot.is_none());
}

#[test]
fn cancellation_ends_at_dispatch_and_cleanup_is_checked() {
    for (scenario, expected) in [
        (Scenario::CancelBeforeDispatch, State::Cancelled),
        (Scenario::CancelAfterDispatch, State::Verified),
    ] {
        let fake = Fake {
            store: Some(scenario),
            ..Fake::default()
        };
        let result = run_case(&fake);
        assert!(fake.cancelled.get());
        assert_eq!(fake.closed.get(), 1);
        assert_eq!(result.units[0].state, expected, "{result:?}");
    }
}

#[test]
fn multiple_units_require_the_exact_podxt_unit_id() {
    let temp = tempfile::tempdir().unwrap();
    let backup = backup(temp.path());
    let fake = Fake {
        store: Some(Scenario::Verified),
        ..Fake::default()
    };
    let trace = Trace::begin(Endpoint::Podxt);
    let inventory = || {
        let mut bridges = fixture();
        bridges.push(Bridge {
            standalone_variax: false,
            id: "8-3".into(),
            location: Some(Location {
                standalone_variax: false,
                path: "8-3".into(),
                address: 8,
            }),
            detail: None,
        });
        bridges
    };
    for unit in [None, Some("variax:8-3")] {
        let result = admitted(&request(&backup, unit), &trace, &fake, inventory);
        assert!(result.error.is_some() && fake.opened.borrow().is_empty());
    }
    let result = admitted(
        &request(&backup, Some("podxt:8-3")),
        &trace,
        &fake,
        inventory,
    );
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(result.units[0].id, "podxt:8-3");
    assert_eq!(
        *fake.opened.borrow(),
        [("8-3".into(), ProductProfile::PodxtLive)]
    );
    assert_eq!(fake.closed.get(), 1);
}

#[test]
fn log_keeps_the_correlated_uncertainty_without_private_payloads() {
    use crate::session_log::{SessionLog, Severity};
    let root = tempfile::tempdir().unwrap();
    let (log, guard) =
        SessionLog::open_lossless_for_test(Some(root.path().into()), Severity::Trace);
    let trace = Trace::with_log(&log, Endpoint::Podxt);
    let fake = Fake {
        store: Some(Scenario::Silent),
        ..Fake::default()
    };
    let result = admitted(&request(&backup(root.path()), None), &trace, &fake, fixture);
    assert_eq!(result.units[0].state, State::SlotStateUnknown);
    drop(guard);
    let content = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
    for private in ["private-backup", "Private tone", "8-2.1"] {
        assert!(!content.contains(private));
    }
    let rows: Vec<serde_json::Value> = content
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let outcome = rows
        .iter()
        .find(|row| row["category"] == "podxt_store")
        .unwrap();
    assert_eq!(outcome["outcome"], "slot_state_unknown");
    assert_eq!(outcome["slot_index"], 65);
    let released = rows
        .iter()
        .find(|row| row["category"] == "checked_release")
        .unwrap();
    assert_eq!(released["success"], true);
    assert_eq!(released["operation_id"], outcome["operation_id"]);
}

#[test]
fn confirmed_saved_slot_store_needs_no_backup() {
    let fake = Fake {
        store: Some(Scenario::Verified),
        ..Fake::default()
    };
    let result = invoke(
        W::DeviceStore,
        &["podxt", "17B", "--yes", "--confirm"],
        &fake,
        fixture,
    );
    assert!(result.error.is_none(), "{result:?}");
    assert_eq!(fake.closed.get(), 1);
}
