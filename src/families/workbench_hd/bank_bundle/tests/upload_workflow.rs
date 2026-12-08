use std::{cell::Cell, fs, path::Path};

use line6_devices::family::workbench_hd::PresetSlot;

use super::*;
use crate::shared::document::failure::{Stage, fail_at};

const LOCAL_NOON: LocalCalendar = LocalCalendar {
    year: 2026,
    month: 12,
    day: 4,
    hour: 12,
    minute: 3,
    second: 9,
};
const BASENAME: &str = "User Backup Dec-04-2026 12.03.09pm.bun";

enum FileAtCommit<'a> {
    Bytes(&'a Path, &'a [u8]),
    Absent(&'a Path),
    #[cfg(any(unix, windows))]
    OnlyBackup(&'a Path, &'a [u8]),
}

struct FakeTransport<'a> {
    slots: &'a [usize],
    file_at_commit: FileAtCommit<'a>,
    steps: &'a Cell<u8>,
    commit: Result<(), String>,
    release: Result<(), String>,
}

impl UploadTransport for FakeTransport<'_> {
    fn commit_presets(&mut self, presets: &[UploadPreset<'_>]) -> Result<(), String> {
        assert_eq!(self.steps.replace(1), 0);
        match self.file_at_commit {
            FileAtCommit::Bytes(path, expected) => assert_eq!(fs::read(path).unwrap(), expected),
            FileAtCommit::Absent(path) => assert!(!path.exists()),
            #[cfg(any(unix, windows))]
            FileAtCommit::OnlyBackup(directory, expected) => {
                let entries = fs::read_dir(directory)
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap();
                assert_eq!(entries.len(), 1);
                assert_eq!(fs::read(entries[0].path()).unwrap(), expected);
            }
        }
        assert_eq!(presets.len(), self.slots.len());
        for (item, &slot) in presets.iter().zip(self.slots) {
            assert_eq!(
                item.slot,
                PresetSlot::new(slot / PRESETS_PER_BANK, slot % PRESETS_PER_BANK).unwrap()
            );
            assert_eq!(item.record.preset().parameters[0].value_bits, slot as u32);
        }
        self.commit.clone()
    }

    fn checked_release(self) -> Result<(), String> {
        assert_eq!(self.steps.replace(2), 1);
        self.release
    }
}

#[test]
fn upload_all_attempts_a_dated_user_backup_before_each_commit_including_a_collision() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(BASENAME);
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let updated = Wb2Bundle::new(b"new backup header", library.banks().clone()).unwrap();
    let steps = Cell::new(0);
    let clock_reads = Cell::new(0);
    let slots: Vec<_> = (0..BANKS_PER_BUNDLE * PRESETS_PER_BANK).collect();
    for collision in [false, true] {
        steps.set(0);
        let result = upload_presets_with_calendar(
            Upload::All(if collision { &updated } else { &library }),
            temp.path(),
            || {
                assert_eq!(steps.get(), 0);
                clock_reads.set(clock_reads.get() + 1);
                Ok(LOCAL_NOON)
            },
            FakeTransport {
                slots: &slots,
                file_at_commit: FileAtCommit::Bytes(&path, &bytes),
                steps: &steps,
                commit: Ok(()),
                release: Ok(()),
            },
        );
        if collision {
            assert!(matches!(result.backup, Some(Err(_))));
        } else {
            assert_eq!(result.backup, Some(Ok(path.clone())));
        }
        assert_eq!(result.commit, Ok(()));
        assert_eq!(result.release, Ok(()));
        assert_eq!(steps.get(), 2);
    }

    assert_eq!(clock_reads.get(), 2);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
    let reopened = fs::read(path).unwrap();
    assert_eq!(
        Wb2Bundle::parse(&reopened).unwrap().to_bytes().unwrap(),
        bytes
    );
}

#[test]
fn upload_all_commits_after_failed_publication_and_keeps_the_source() {
    let temp = tempfile::tempdir().unwrap();
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let slots: Vec<_> = (0..BANKS_PER_BUNDLE * PRESETS_PER_BANK).collect();
    let steps = Cell::new(0);
    let result = fail_at(Stage::Publish, || {
        upload_presets_with_calendar(
            Upload::All(&library),
            temp.path(),
            || Ok(LOCAL_NOON),
            FakeTransport {
                slots: &slots,
                file_at_commit: FileAtCommit::Absent(&temp.path().join(BASENAME)),
                steps: &steps,
                commit: Ok(()),
                release: Ok(()),
            },
        )
    });

    assert!(matches!(result.backup, Some(Err(_))));
    assert_eq!(result.commit, Ok(()));
    assert_eq!(result.release, Ok(()));
    assert_eq!(steps.get(), 2);
    assert_eq!(library.to_bytes().unwrap(), bytes);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn upload_selected_skips_the_backup_and_preserves_commit_and_release_failures() {
    let temp = tempfile::tempdir().unwrap();
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let steps = Cell::new(0);
    let selected = [
        UploadPreset {
            slot: PresetSlot::new(0, 4).unwrap(),
            record: &library.banks()[0].presets()[4],
        },
        UploadPreset {
            slot: PresetSlot::new(11, 2).unwrap(),
            record: &library.banks()[11].presets()[2],
        },
    ];
    let result = upload_presets_with_calendar(
        Upload::Selected(&selected),
        temp.path(),
        || panic!("Upload Selected must not ask for a backup timestamp"),
        FakeTransport {
            slots: &[4, 57],
            file_at_commit: FileAtCommit::Absent(&temp.path().join(BASENAME)),
            steps: &steps,
            commit: Err("commit did not complete".into()),
            release: Err("release could not be verified".into()),
        },
    );

    assert_eq!(result.backup, None);
    assert_eq!(result.commit, Err("commit did not complete".into()));
    assert_eq!(result.release, Err("release could not be verified".into()));
    assert_eq!(steps.get(), 2);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[test]
fn upload_all_uses_the_supplied_local_day_and_collides_on_a_repeated_local_hour() {
    let temp = tempfile::tempdir().unwrap();
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let slots: Vec<_> = (0..BANKS_PER_BUNDLE * PRESETS_PER_BANK).collect();
    let local_new_year = LocalCalendar {
        year: 2026,
        month: 12,
        day: 31,
        hour: 22,
        minute: 0,
        second: 6,
    };
    let repeated_hour = LocalCalendar {
        year: 2026,
        month: 11,
        day: 1,
        hour: 1,
        minute: 30,
        second: 5,
    };
    let repeated_name = "User Backup Nov-01-2026 1.30.05am.bun";
    for (local, name, collision) in [
        // 2027-01-01 04:00:06 UTC at UTC-06 still names the prior local year.
        (
            local_new_year,
            "User Backup Dec-31-2026 10.00.06pm.bun",
            false,
        ),
        // 06:30:05 UTC at UTC-05 and 07:30:05 UTC at UTC-06 on the same day.
        (repeated_hour, repeated_name, false),
        (repeated_hour, repeated_name, true),
    ] {
        let path = temp.path().join(name);
        let steps = Cell::new(0);
        let result = upload_presets_with_calendar(
            Upload::All(&library),
            temp.path(),
            || Ok(local),
            FakeTransport {
                slots: &slots,
                file_at_commit: FileAtCommit::Bytes(&path, &bytes),
                steps: &steps,
                commit: Ok(()),
                release: Ok(()),
            },
        );
        if collision {
            assert!(matches!(result.backup, Some(Err(_))));
        } else {
            assert_eq!(result.backup, Some(Ok(path)));
        }
        assert_eq!(result.commit, Ok(()));
        assert_eq!(result.release, Ok(()));
        assert_eq!(steps.get(), 2);
    }
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
}

#[test]
fn upload_all_reports_clock_failure_and_still_commits_and_releases() {
    let temp = tempfile::tempdir().unwrap();
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let slots: Vec<_> = (0..BANKS_PER_BUNDLE * PRESETS_PER_BANK).collect();
    let steps = Cell::new(0);
    let result = upload_presets_with_calendar(
        Upload::All(&library),
        temp.path(),
        || {
            assert_eq!(steps.get(), 0);
            Err("fixture clock failure".into())
        },
        FakeTransport {
            slots: &slots,
            file_at_commit: FileAtCommit::Absent(&temp.path().join(BASENAME)),
            steps: &steps,
            commit: Ok(()),
            release: Ok(()),
        },
    );
    assert_eq!(result.backup, Some(Err("fixture clock failure".into())));
    assert_eq!(result.commit, Ok(()));
    assert_eq!(result.release, Ok(()));
    assert_eq!(steps.get(), 2);
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
}

#[cfg(any(unix, windows))]
#[test]
fn upload_all_shared_entry_point_publishes_and_reopens_a_host_dated_backup() {
    let temp = tempfile::tempdir().unwrap();
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let slots: Vec<_> = (0..BANKS_PER_BUNDLE * PRESETS_PER_BANK).collect();
    let steps = Cell::new(0);
    let result = upload_presets(
        Upload::All(&library),
        temp.path(),
        FakeTransport {
            slots: &slots,
            file_at_commit: FileAtCommit::OnlyBackup(temp.path(), &bytes),
            steps: &steps,
            commit: Ok(()),
            release: Ok(()),
        },
    );
    let path = result.backup.unwrap().unwrap();
    assert_eq!(path.parent(), Some(temp.path()));
    assert!(
        path.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("User Backup ")
    );
    assert_eq!(path.extension().unwrap(), "bun");
    let reopened = fs::read(path).unwrap();
    assert_eq!(
        Wb2Bundle::parse(&reopened).unwrap().to_bytes().unwrap(),
        bytes
    );
    assert_eq!(result.commit, Ok(()));
    assert_eq!(result.release, Ok(()));
    assert_eq!(steps.get(), 2);
}

#[test]
fn synthetic_upload_all_publishes_backup_before_sixty_traced_stores() {
    use line6_devices::family::workbench_hd::upload::{
        PROGRAM_WORDS, Reply, Transfer, TransferStatus, fake::Wire,
    };
    use std::{cell::RefCell, time::Duration};

    struct Trace<'a> {
        backup: &'a Path,
        bytes: &'a [u8],
        events: &'a RefCell<Vec<(u8, Duration)>>,
        released: &'a Cell<bool>,
    }
    impl UploadTransport for Trace<'_> {
        fn commit_presets(&mut self, presets: &[UploadPreset<'_>]) -> Result<(), String> {
            // The actual file must already exist before the first synthetic send.
            assert_eq!(fs::read(self.backup).unwrap(), self.bytes);
            assert_eq!(presets.len(), 60);
            for preset in presets {
                // These are intentionally synthetic images, not rendered vendor data.
                let words = [0; PROGRAM_WORDS];
                let mut transfer = Transfer::store(&words, preset.slot, 0x0200_006a)?;
                let mut wire = Wire {
                    replies: [Reply::Ack, Reply::Ack, Reply::Ack].into(),
                    ..Wire::default()
                };
                if wire.run(&mut transfer) != TransferStatus::Succeeded {
                    return Err("synthetic store failed".into());
                }
                self.events.borrow_mut().extend(
                    wire.sent
                        .into_iter()
                        .map(|event| (event.bytes[6], event.wait)),
                );
            }
            Ok(())
        }
        fn checked_release(self) -> Result<(), String> {
            self.released.set(true);
            Ok(())
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join(BASENAME);
    let bytes = bundle();
    let library = Wb2Bundle::parse(&bytes).unwrap();
    let events = RefCell::new(Vec::new());
    let released = Cell::new(false);
    let outcome = upload_presets_with_calendar(
        Upload::All(&library),
        temp.path(),
        || Ok(LOCAL_NOON),
        Trace {
            backup: &path,
            bytes: &bytes,
            events: &events,
            released: &released,
        },
    );
    assert_eq!(outcome.backup, Some(Ok(path)));
    assert_eq!(outcome.commit, Ok(()));
    assert_eq!(outcome.release, Ok(()));
    assert!(released.get());
    let events = events.borrow();
    assert_eq!(events.len(), 180);
    for transfer in events.as_chunks::<3>().0 {
        assert_eq!(
            transfer,
            &[
                (0x43, Duration::from_secs(5)),
                (0x61, Duration::from_secs(5)),
                (0x21, Duration::from_secs(5))
            ]
        );
    }
}

#[test]
fn owned_fake_worker_writes_bundle_before_upload_all() {
    use line6_devices::family::workbench_hd::{
        upload::{PROGRAM_WORDS, Reply, Transfer, fake::Wire},
        upload_worker::{Message, Mode, UploadWorker},
    };
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(BASENAME);
    let bytes = bundle();
    let snapshot = bytes.clone();
    let destination = path.clone();
    let transfers = (0..60)
        .map(|index| {
            Transfer::store(
                &[0; PROGRAM_WORDS],
                PresetSlot::new(index / 5, index % 5).unwrap(),
                0x0200_006a,
            )
            .unwrap()
        })
        .collect();
    let worker = UploadWorker::start(
        Mode::All,
        transfers,
        Wire {
            replies: vec![Reply::Ack; 180].into(),
            ..Wire::default()
        },
        Some(Box::new(move || {
            Wb2Bundle::parse(&snapshot)?.save_new(&destination)
        })),
        || Ok(()),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match worker.try_recv() {
            Ok(Message::Finished {
                result,
                backup,
                wire,
            }) => {
                assert_eq!(result, Ok(()));
                assert_eq!(backup, Some(Ok(())));
                assert_eq!(wire.sent.len(), 180);
                break;
            }
            Ok(Message::Progress { .. }) | Err(std::sync::mpsc::TryRecvError::Empty) => {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            Err(error) => panic!("worker failed: {error}"),
        }
    }
    worker.join().unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
}
