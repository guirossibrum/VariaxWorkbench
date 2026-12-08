use super::*;
use crate::workbench_hd_bank_bundle::{Wb2Bank, Wb2PresetRecord};

const WBAT: &[u8] = b"FORM\0\0\0\x18WBATTINF\0\0\0\x0c\0\0\0\x02\x81\x23\x45\x67\xfe\xdc\xba\x98";

fn bundle() -> Vec<u8> {
    let preset = Wb2PresetRecord::parse(
        b"FORM\0\0\0\x24WB2PPINF\0\0\0\x0c\0\0\0\x03\0\0\0\0\0\0\0\0LIST\0\0\0\x04PRST",
    )
    .unwrap();
    let bank = Wb2Bank::new(&[0; 12], std::array::from_fn(|_| preset.clone())).unwrap();
    Wb2Bundle::new(&[0; 12], std::array::from_fn(|_| bank.clone()))
        .unwrap()
        .to_bytes()
        .unwrap()
}

#[test]
fn second_publish_failure_preserves_first_and_never_retries_or_rolls_back() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("workbench-hd");
    fs::create_dir(&directory).unwrap();
    let baseline = bundle();
    fs::write(directory.join(BASELINE), &baseline).unwrap();
    fs::write(directory.join(TUNINGS), WBAT).unwrap();
    let session = SessionFiles::load(root.path(), root.path());
    // The existing session sources are retained elsewhere before quit.
    for name in [BASELINE, TUNINGS] {
        fs::rename(directory.join(name), root.path().join(name)).unwrap();
    }
    let mut attempts = Vec::new();
    let results = session.publish(|path, bytes| {
        attempts.push(path.to_owned());
        if path.ends_with(TUNINGS) {
            crate::shared::document::failure::fail_at(
                crate::shared::document::failure::Stage::Publish,
                || document::save_new(path, bytes),
            )
        } else {
            document::save_new(path, bytes)
        }
    });
    assert_eq!(
        attempts,
        [directory.join(BASELINE), directory.join(TUNINGS)]
    );
    assert!(matches!(results[0].result, Outcome::Saved));
    assert!(matches!(results[1].result, Outcome::Failed(_)));
    assert_eq!(fs::read(directory.join(BASELINE)).unwrap(), baseline);
    assert!(!directory.join(TUNINGS).exists());
    assert_eq!(fs::read(root.path().join(TUNINGS)).unwrap(), WBAT);
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn replacement_preserves_original_and_failures_leave_the_current_file_intact() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(TUNINGS);
    fs::write(&path, WBAT).unwrap();
    let replacement = UserTuningCollection::default().to_bytes().unwrap();
    save_tunings(&path, &replacement, Some(WBAT)).unwrap();
    let backup = root.path().join("AltTunings.dat.original");
    assert_eq!(fs::read(&backup).unwrap(), WBAT);
    assert_eq!(fs::read(&path).unwrap(), replacement);
    for stage in crate::shared::document::failure::STAGES {
        let result = crate::shared::document::failure::fail_at(stage, || {
            save_tunings(&path, b"changed", Some(&replacement))
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), replacement);
        assert_eq!(fs::read(&backup).unwrap(), WBAT);
    }
}

#[test]
fn activating_hd_offers_to_save_an_initial_empty_collection() {
    let root = tempfile::tempdir().unwrap();
    let session = SessionFiles::load(root.path(), root.path());
    assert!(!session.has_input());
    session.activate_hd();
    assert!(session.has_available());
    let result = session.publish(|path, bytes| save_tunings(path, bytes, None));
    assert!(matches!(result[0].result, Outcome::Missing));
    assert!(matches!(result[1].result, Outcome::Saved));
    let file = fs::read(root.path().join("workbench-hd").join(TUNINGS)).unwrap();
    assert!(
        UserTuningCollection::parse(&file)
            .unwrap()
            .tunings
            .is_empty()
    );
}

#[test]
fn quit_rejects_external_changes_and_creation_at_destination() {
    use crate::session_log::{Endpoint, Operation, ShellInput};
    for existed in [false, true] {
        let source_root = tempfile::tempdir().unwrap();
        let destination_root = tempfile::tempdir().unwrap();
        let source = source_root.path().join("workbench-hd");
        let destination = destination_root.path().join("workbench-hd");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(source.join(TUNINGS), WBAT).unwrap();
        let target = destination.join(TUNINGS);
        if existed {
            fs::write(&target, b"different destination baseline").unwrap();
        }
        let session = SessionFiles::load(source_root.path(), destination_root.path());
        fs::write(&target, b"external update").unwrap();
        let outcomes = session.resolve(
            Decision::Save,
            &Operation::begin(Endpoint::WorkbenchHd),
            ShellInput::Cli,
        );
        assert!(matches!(outcomes[1].result, Outcome::Failed(_)));
        assert_eq!(fs::read(&target).unwrap(), b"external update");
        assert!(!destination.join("AltTunings.dat.original").exists());
        assert_eq!(fs::read(source.join(TUNINGS)).unwrap(), WBAT);
    }
}

#[test]
fn same_folder_session_rejects_changed_or_removed_destination() {
    use crate::session_log::{Endpoint, Operation, ShellInput};
    for removed in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("workbench-hd");
        fs::create_dir(&directory).unwrap();
        let target = directory.join(TUNINGS);
        fs::write(&target, WBAT).unwrap();
        let session = SessionFiles::load(root.path(), root.path());
        if removed {
            fs::remove_file(&target).unwrap();
        } else {
            fs::write(&target, b"newer data").unwrap();
        }
        let outcomes = session.resolve(
            Decision::Save,
            &Operation::begin(Endpoint::WorkbenchHd),
            ShellInput::Cli,
        );
        assert!(matches!(outcomes[1].result, Outcome::Failed(_)));
        if removed {
            assert!(!target.exists());
        } else {
            assert_eq!(fs::read(target).unwrap(), b"newer data");
        }
        assert!(!directory.join("AltTunings.dat.original").exists());
    }
}

#[test]
fn imported_source_and_destination_have_independent_baselines() {
    use crate::session_log::{Endpoint, Operation, ShellInput};
    let source_root = tempfile::tempdir().unwrap();
    let destination_root = tempfile::tempdir().unwrap();
    let source = source_root.path().join("workbench-hd");
    let destination = destination_root.path().join("workbench-hd");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(source.join(TUNINGS), WBAT).unwrap();
    let target = destination.join(TUNINGS);
    fs::write(&target, b"different destination baseline").unwrap();
    let session = SessionFiles::load(source_root.path(), destination_root.path());
    let outcomes = session.resolve(
        Decision::Save,
        &Operation::begin(Endpoint::WorkbenchHd),
        ShellInput::Cli,
    );
    assert!(matches!(outcomes[1].result, Outcome::Saved));
    assert_eq!(
        fs::read(destination.join("AltTunings.dat.original")).unwrap(),
        b"different destination baseline"
    );
    assert_eq!(fs::read(source.join(TUNINGS)).unwrap(), WBAT);
}
