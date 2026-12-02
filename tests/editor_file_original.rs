use std::{fs, path::PathBuf};
use variax_workbench::{pod_preset::PodTone, preset::PresetFile};

#[test]
#[ignore = "requires the local Workbench default model and Java summary"]
fn variax_new_model_matches_original_settings() {
    let path = PathBuf::from(std::env::var_os("VARIAX_ORIGINAL_DEFAULT_MODEL").unwrap());
    let original_bytes = fs::read(path).unwrap();
    let original = PresetFile::parse(original_bytes.clone()).unwrap();
    assert_eq!(original.as_bytes(), original_bytes);

    let java_summary =
        fs::read_to_string(std::env::var_os("VARIAX_DEFAULT_JAVA_SUMMARY").unwrap()).unwrap();
    assert_eq!(original.summary(), java_summary);
    let generated = PresetFile::default_legacy_model().unwrap();
    assert_eq!(generated.summary(), java_summary);
    if let Some(output) = std::env::var_os("VARIAX_GENERATED_DEFAULT_MODEL") {
        variax_workbench::document::save_new(&PathBuf::from(output), generated.as_bytes()).unwrap();
    }
}

#[test]
#[ignore = "requires the local Line 6 Edit Java encoder output"]
fn podxt_new_tone_controller_projection_records_remaining_differences() {
    let java_defaults =
        fs::read_to_string(std::env::var_os("PODXT_DEFAULT_JAVA_CONTROLLERS").unwrap()).unwrap();
    let mut expected = [0; 128];
    for line in java_defaults.lines() {
        let (controller, value) = line
            .trim_start_matches('(')
            .trim_end_matches("),")
            .split_once(", ")
            .unwrap();
        expected[controller.parse::<usize>().unwrap()] = value.parse::<u8>().unwrap();
    }
    let generated = PodTone::new_podxt_tone("Default Tone").unwrap();
    let payload = generated.to_podxt_payload().unwrap();
    let differences: Vec<_> = expected
        .iter()
        .zip(&payload[32..])
        .enumerate()
        .filter_map(|(cc, (&original, &rust))| (original != rust).then_some((cc, original, rust)))
        .collect();
    // Track the two observed default differences until the PODxt path is aligned.
    assert_eq!(differences, [(40, 64, 0), (101, 0, 127)]);
}

#[test]
#[ignore = "requires the local original Line 6 Edit default PODxt file"]
fn podxt_editor_import_can_explicitly_translate_the_original_default_tone() {
    let path = PathBuf::from(std::env::var_os("PODXT_ORIGINAL_DEFAULT_TONE").unwrap());
    let original = fs::read(&path).unwrap();
    let (tone, retagged) = PodTone::import_editor_tone(original.clone()).unwrap();
    if !retagged {
        assert_eq!(tone.as_bytes(), original);
    }
    let tone = tone.into_live_target();
    assert_eq!(tone.device_id(), 0x0003_000a);
    assert_eq!(tone.name(), "Default Tone");
    assert_eq!(fs::read(path).unwrap(), original);
}
