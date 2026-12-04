//! Deterministic malformed-input coverage; no transport or external resources.
use variax_workbench::{bundle::BundleFile, midi::SysexDecoder, preset::PresetFile};

#[path = "common/vwm_mutations.rs"]
mod vwm_mutations;

#[test]
fn mutated_and_arbitrary_files_do_not_panic() {
    for (index, bytes) in vwm_mutations::mutated_inputs().enumerate() {
        let result = std::panic::catch_unwind(|| {
            let _ = PresetFile::parse(bytes.clone());
            let _ = BundleFile::parse(bytes.clone());
        });
        assert!(result.is_ok(), "parser panicked on mutation {index}");
    }
}

#[test]
fn oversized_sysex_is_rejected_and_framing_recovers() {
    let mut decoder = SysexDecoder::default();
    let mut oversized = vec![0; 8193];
    oversized[0] = 0xf0;
    assert!(decoder.feed(&oversized).is_err());
    assert_eq!(
        decoder.feed(&[0xf0, 1, 0xf7]).unwrap(),
        [vec![0xf0, 1, 0xf7]]
    );
}
