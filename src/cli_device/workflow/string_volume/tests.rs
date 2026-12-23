use super::*;
use line6_devices::{
    backup::BackupFolder,
    family::variax::string_levels::{BACKUP_FILE, Levels, StoreRequestSent},
};
use std::{cell::Cell, path::Path};

struct FakeEdit {
    original: Levels,
    ram: Levels,
    backup: PathBuf,
    writes: Vec<Levels>,
    stores: usize,
}

impl FakeEdit {
    fn new(root: &Path) -> Self {
        let original = Levels::from_wire_words([1, 2, 3, 4, 5, 6]).unwrap();
        let mut backup = BackupFolder::create(root, "levels").unwrap();
        backup.file(BACKUP_FILE, &original.backup_bytes()).unwrap();
        Self {
            original,
            ram: original,
            backup: backup.finish(true).unwrap(),
            writes: Vec::new(),
            stores: 0,
        }
    }
}

impl EditSession for FakeEdit {
    fn original(&self) -> Levels {
        self.original
    }

    fn backup_folder(&self) -> &Path {
        &self.backup
    }

    fn set_ram(&mut self, levels: Levels) -> Result<Levels, String> {
        self.writes.push(levels);
        self.ram = levels;
        Ok(levels)
    }

    fn restore_ram(&mut self) -> Result<(), String> {
        self.set_ram(self.original)?;
        Ok(())
    }

    fn request_store(&mut self) -> Result<StoreRequestSent, String> {
        assert_eq!(
            std::fs::read(store_evidence_path(&self.backup)).unwrap(),
            self.ram.backup_bytes()
        );
        self.stores += 1;
        Ok(StoreRequestSent {
            ram_before_request: self.ram,
        })
    }
}

#[test]
fn preview_restores_the_exact_backup_words_on_close_or_interrupt() {
    for cancel in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let mut edit = FakeEdit::new(folder.path());
        let stop = Cell::new(false);
        let trace = Trace::begin(Endpoint::Variax);
        let levels = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
        let result = apply(&mut edit, levels, false, &trace, &|| stop.get(), |_| {
            stop.set(cancel);
            Ok(())
        })
        .unwrap();
        assert_eq!(
            result,
            if cancel {
                Outcome::Cancelled(edit.backup.clone())
            } else {
                Outcome::Restored(edit.backup.clone())
            }
        );
        assert_eq!(
            edit.writes,
            [
                edit.original.with_workbench_levels(levels).unwrap(),
                edit.original
            ]
        );
        assert_eq!(edit.stores, 0);
    }
}

#[test]
fn stores_once_after_evidence_and_refuses_a_damaged_backup() {
    let folder = tempfile::tempdir().unwrap();
    let mut edit = FakeEdit::new(folder.path());
    let trace = Trace::begin(Endpoint::Variax);
    let outcome = apply(
        &mut edit,
        [0.3; 6],
        true,
        &trace,
        &|| false,
        |_| unreachable!(),
    )
    .unwrap();
    assert!(matches!(outcome, Outcome::Stored { words, .. } if words == edit.ram.wire_words()));
    assert_eq!(edit.stores, 1);
    assert_eq!(edit.writes.len(), 1);
    let mut damaged = BackupFolder::create(folder.path(), "damaged-levels").unwrap();
    damaged.file(BACKUP_FILE, b"corrupt").unwrap();
    edit.backup = damaged.finish(true).unwrap();
    let error = apply(
        &mut edit,
        [0.4; 6],
        true,
        &trace,
        &|| false,
        |_| unreachable!(),
    )
    .unwrap_err();
    assert!(error.contains("RAM backup did not verify"));
    assert_eq!(edit.stores, 1);
    assert_eq!(edit.writes.len(), 1);
}

#[test]
fn normal_cli_uses_the_dialog_actions_in_order() {
    let trace = Trace::begin(Endpoint::Variax);
    let starting = [0.5; 6];
    let changed = [0.25; 6];
    for (values, store, interrupt, expected, outcome) in [
        (
            Some(changed),
            false,
            false,
            vec![EditorRequest::Preview(changed), EditorRequest::Cancel],
            RunOutcome::Restored,
        ),
        (
            Some(changed),
            false,
            true,
            vec![EditorRequest::Preview(changed), EditorRequest::Cancel],
            RunOutcome::Cancelled,
        ),
        (
            Some(changed),
            true,
            false,
            vec![EditorRequest::Preview(changed), EditorRequest::Store],
            RunOutcome::Stored(starting),
        ),
        (
            None,
            true,
            false,
            vec![EditorRequest::Store],
            RunOutcome::Stored(starting),
        ),
    ] {
        let stop = Cell::new(false);
        let mut sent = Vec::new();
        assert_eq!(
            apply_editor(
                values,
                starting,
                store,
                &trace,
                &|| stop.get(),
                &mut |action| {
                    sent.push(action);
                    Ok(())
                },
                |levels| {
                    assert!(!store);
                    assert_eq!(levels, starting);
                    stop.set(interrupt);
                    Ok(())
                }
            )
            .unwrap(),
            outcome,
        );
        assert_eq!(sent, expected);
    }
}

#[derive(Clone, Copy, Debug)]
struct WireRequest<'a>(&'a [u8]);

impl line6_devices::session::Request for WireRequest<'_> {
    fn bytes(self) -> Vec<u8> {
        self.0.to_vec()
    }

    fn path(self) -> line6_devices::session::Path {
        line6_devices::session::Path::VariaxViaPodxt
    }

    fn operation(self) -> line6_devices::gate::Operation {
        line6_devices::gate::Operation::VariaxRead
    }
}

struct FakeWindowsVdi {
    opened: Cell<usize>,
    released: Cell<usize>,
    cancelled: Cell<bool>,
    store: bool,
    fail_release: bool,
    variax_500: bool,
}

impl Backend for FakeWindowsVdi {
    type Lease = ();

    fn begin(&self) -> Result<(), Failure> {
        Ok(())
    }

    fn stopping(&self) -> bool {
        self.cancelled.get()
    }

    fn with_link<T>(
        &self,
        _: &(),
        _: &Location,
        _: ProductProfile,
        _: &Trace,
        _: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        panic!("String Volume Setup must use the checked WinUSB route")
    }

    fn with_status_link<T>(
        &self,
        _: &(),
        location: &Location,
        profile: ProductProfile,
        trace: &Trace,
        run: impl FnOnce(&mut dyn Link) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        use crate::session_log::tests::ScriptedLink;
        use line6_devices::session::{Path, RouteClass};

        assert_eq!((&*location.path, location.address), ("8-2.2", 7));
        assert!(!location.standalone_variax);
        assert_eq!(profile, ProductProfile::Variax600);
        self.opened.set(self.opened.get() + 1);

        let mut levels = vec![0xf0, 0, 1, 0x0c, 7, 4, 0x57];
        levels.extend([0; 36]);
        levels.push(0xf7);
        let mut original = vec![0xf0, 0, 1, 0x0c, 7, 0, 0x54];
        original.extend([0; 36]);
        original.push(0xf7);
        let mut preview = original.clone();
        preview[37..43].copy_from_slice(&[15, 15, 15, 15, 15, 3]);

        let mut script: Vec<(&[u8], Option<Vec<u8>>)> = vec![
            (
                &line6_devices::identity::REQUEST,
                Some(crate::identity_stage::guitar_reply()),
            ),
            (&[0xf0, 0, 1, 0x0c, 3, 0x23, 1, 0xf7], None),
            (&[0xf0, 0, 1, 0x0c, 7, 0, 0x2a, 1, 0xf7], None),
            (&[0xf0, 0, 1, 0x0c, 7, 0, 0x57, 0xf7], Some(levels)),
        ];
        if self.store {
            script.push((&[0xf0, 0, 1, 0x0c, 7, 0, 0x56, 0xf7], None));
        } else {
            script.extend([(preview.as_slice(), None), (original.as_slice(), None)]);
        }
        script.extend([
            (&[0xf0, 0, 1, 0x0c, 7, 0, 0x2a, 0, 0xf7][..], None),
            (&[0xf0, 0, 1, 0x0c, 3, 0x23, 0, 0xf7][..], None),
        ]);
        if self.variax_500 {
            let mut reply = crate::identity_stage::guitar_reply();
            reply[10] = 0;
            script[0].1 = Some(reply);
            script.truncate(1);
        }
        let mut link = ScriptedLink::new(
            Path::VariaxViaPodxt,
            script
                .into_iter()
                .map(|(bytes, reply)| (WireRequest(bytes), reply)),
        );
        link.route = RouteClass::WindowsVariaxViaPodxtUsb;
        checked_link(link, trace, run, |link| {
            link.assert_finished();
            self.released.set(self.released.get() + 1);
            if self.fail_release {
                Err("simulated WinUSB release failure".into())
            } else {
                Ok(())
            }
        })
    }
}

#[test]
fn windows_vdi_string_volume_cli_checks_consent_selection_and_release() {
    use crate::cli_device::string_volume::{parse, run_with};
    use std::ffi::OsString;

    let trace = Trace::begin(Endpoint::Variax);
    let bridge = |id: &str, standalone_variax| Bridge {
        standalone_variax,
        id: id.into(),
        location: Some(Location {
            standalone_variax,
            path: id.into(),
            address: 7,
        }),
        detail: None,
    };
    let mut discoveries = 0;
    for (mode, unit, confirm, cancel, fail_release, expected, opens) in [
        (
            "preview",
            "8-2.2",
            false,
            false,
            false,
            Some(Status::Refused),
            0,
        ),
        (
            "preview",
            "8-2.3",
            true,
            false,
            false,
            Some(Status::Refused),
            0,
        ),
        ("preview", "8-2.2", true, false, false, None, 1),
        (
            "preview",
            "8-2.2",
            true,
            true,
            false,
            Some(Status::Cancelled),
            1,
        ),
        (
            "preview",
            "8-2.2",
            true,
            true,
            true,
            Some(Status::Failed),
            1,
        ),
        ("store", "8-2.2", true, false, false, None, 1),
    ] {
        let backend = FakeWindowsVdi {
            opened: Cell::new(0),
            released: Cell::new(0),
            cancelled: Cell::new(false),
            store: mode == "store",
            fail_release,
            variax_500: false,
        };
        let mut args = vec![mode];
        if backend.store {
            args.push("--current");
        } else {
            args.extend(["0.5", "0", "0", "0", "0", "0"]);
        }
        let unit = format!("variax:{unit}");
        args.extend(["--unit", &unit, "--yes"]);
        if confirm {
            args.push("--confirm");
        }
        let args: Vec<_> = args.into_iter().map(OsString::from).collect();
        let result = run_with(
            parse(&args).unwrap(),
            &trace,
            || Ok(()),
            |setup, trace| {
                run_with_backend(
                    setup,
                    trace,
                    &backend,
                    || {
                        discoveries += 1;
                        Ok(vec![
                            bridge("8-2.1", false),
                            bridge("8-2.2", false),
                            bridge("8-2.3", true),
                        ])
                    },
                    |bridge| !bridge.standalone_variax,
                    || Ok(()),
                    |_, stopping| {
                        assert!(!backend.store);
                        assert!(!stopping());
                        backend.cancelled.set(cancel);
                        Ok(())
                    },
                )
            },
        );
        assert_eq!(
            result.as_ref().err().map(|error| error.status),
            expected,
            "{result:?}"
        );
        if fail_release {
            assert!(
                result
                    .unwrap_err()
                    .detail
                    .contains("simulated WinUSB release failure")
            );
        }
        assert_eq!(backend.opened.get(), opens);
        assert_eq!(backend.released.get(), opens);
    }
    assert_eq!(discoveries, 5, "no discovery without confirmation");
}

#[test]
fn variax_500_string_volume_refuses_before_preview_or_store_with_its_switch_closed() {
    if !crate::hardware_gates::VARIAX_500_STRING_VOLUME_LOCKED {
        return;
    }

    for store in [false, true] {
        let backend = FakeWindowsVdi {
            opened: Cell::new(0),
            released: Cell::new(0),
            cancelled: Cell::new(false),
            store,
            fail_release: false,
            variax_500: true,
        };
        let error = run_with_backend(
            Setup {
                evidence: None,
                values: Some([0.5; 6]),
                store,
                unit: None,
            },
            &Trace::begin(Endpoint::Variax),
            &backend,
            || {
                Ok(vec![Bridge {
                    id: "8-2.2".into(),
                    standalone_variax: false,
                    location: Some(Location {
                        path: "8-2.2".into(),
                        address: 7,
                        standalone_variax: false,
                    }),
                    detail: None,
                }])
            },
            |_| true,
            || Ok(()),
            |_, _| panic!("closed String Volume Setup must not begin"),
        )
        .unwrap_err();
        assert!(
            error
                .detail
                .contains("Variax 500/700 String Volume Setup is disabled")
        );
        assert_eq!(backend.opened.get(), 1);
        assert_eq!(backend.released.get(), 1);
    }
}
