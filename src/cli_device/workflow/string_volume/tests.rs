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
