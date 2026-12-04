use super::*;
use crate::{
    cli_device::startup_backup,
    session_log::{SessionLog, Severity},
};

const SELECT: &[&str] = &[
    "Custom 1",
    "3",
    "--yes",
    "--confirm",
    "--unit",
    "variax:8-3",
];

struct SelectionBackend {
    current: Location,
    attempted: RefCell<Vec<Location>>,
    transport: CaptureBackend,
}

impl Backend for SelectionBackend {
    type Lease = ();

    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }

    fn stopping(&self) -> bool {
        false
    }

    fn with_link<T>(
        &self,
        lease: &(),
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        read: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        self.attempted.borrow_mut().push(location.clone());
        assert_eq!(profile, ProductProfile::Variax600);
        // Model the native opener's exact-attachment check before any exchange.
        if location != &self.current {
            return Err(Failure::refused("The selected attachment changed."));
        }
        self.transport
            .with_link(lease, location, profile, trace, read)
    }
}

#[test]
fn native_variax_selection_withholds_startup_until_exact_saved_slot_can_be_restored() {
    let selected = Location {
        standalone_variax: true,
        path: "8-3".into(),
        address: 9,
    };
    let inventory = || {
        let mut bridges = fixture();
        bridges.push(Bridge {
            standalone_variax: true,
            id: selected.path.clone(),
            location: Some(selected.clone()),
            detail: None,
        });
        Ok(bridges)
    };
    let args: Vec<_> = SELECT.iter().map(OsString::from).collect();
    let request = parse(W::DeviceSelectVariax, &args).unwrap();

    for (state, detail) in [
        (State::Sent, "Program Change sent for Custom 1 slot 3."),
        (State::Refused, "The selected attachment changed."),
        (
            State::CleanupFailed,
            "Checked release failed: Fake release failed.",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        std::fs::create_dir(&data).unwrap();
        let (log, guard) =
            SessionLog::open_lossless_for_test(Some(temp.path().join("logs")), Severity::Trace);
        let trace = Trace::with_log(&log, Endpoint::Workbench);

        let mut current = selected.clone();
        let mut transport = if state == State::Refused {
            // The same port now has a different address. The command must
            // retain the original coordinates and refuse before sending.
            current.address += 1;
            CaptureBackend::default()
        } else {
            // The production command gets identity and sends the target PC.
            // There is no selector witness or saved-slot restore exchange.
            CaptureBackend::new(vec![guitar(vec![variax_identity(), (vec![0xc0, 2], None)])])
        };
        transport.state.preset_select = Some((2, false));
        transport.variax_route = Some(crate::cli_device::declared_route(
            ProductProfile::Variax600,
            true,
        ));
        if state == State::CleanupFailed {
            transport.state.release_fails = Some(ProductProfile::Variax600);
        }
        let backend = SelectionBackend {
            current,
            attempted: RefCell::default(),
            transport,
        };
        let report =
            startup_backup::run(&request, &trace, inventory, &backend, Some(&data), |_| {
                panic!("unsafe startup backup handoff for {state:?}")
            })
            .unwrap();

        let [unit] = report.units.as_slice() else {
            panic!("expected the selected unit")
        };
        assert_eq!(unit.id, "variax:8-3");
        assert_eq!(unit.state, state);
        assert_eq!(unit.detail.as_deref(), Some(detail));
        assert_eq!(report.error.is_some(), state != State::Sent);
        assert!(unit.variax_recall.is_none() && unit.backup.is_none());
        assert_eq!(
            backend.attempted.borrow().as_slice(),
            std::slice::from_ref(&selected)
        );
        backend
            .transport
            .assert_finished(usize::from(state != State::Refused));

        drop(guard);
        let events = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        for phase in [
            "startup_offer",
            "startup_selection",
            "startup_choice",
            "worker_started",
        ] {
            assert!(
                !events.contains(&format!(r#""phase":"{phase}""#)),
                "{events}"
            );
        }
        let release: Vec<_> = events
            .lines()
            .filter(|row| row.contains(r#""category":"checked_release""#))
            .collect();
        assert_eq!(release.len(), usize::from(state != State::Refused));
        if let [row] = release.as_slice() {
            let success = state == State::Sent;
            assert!(row.contains(&format!(r#""success":{success}"#)), "{row}");
        }
        // An accepted choice without a verified backup would still leave a
        // record on disk, even though startup_backup_decided returns false.
        assert!(data.read_dir().unwrap().next().is_none());
        assert!(!crate::startup_backup_decided(&data, "variax"));
    }
}

#[test]
fn native_variax_selection_does_not_admit_an_explicit_startup_choice() {
    for choice in ["--startup-backup", "--skip-startup-backup"] {
        let args: Vec<_> = SELECT
            .iter()
            .copied()
            .chain([choice])
            .map(OsString::from)
            .collect();
        assert!(parse(W::DeviceSelectVariax, &args).is_err(), "{choice}");
    }
}
