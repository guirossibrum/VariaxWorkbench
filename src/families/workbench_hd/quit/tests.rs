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
