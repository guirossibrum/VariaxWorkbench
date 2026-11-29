use variax_workbench::pod_preset::{
    ContainerKind, PodMetadata, PodTone, PodxtSwap, PodxtToneHistory,
};

fn tone(name: &str, author: &str, drive: u8, link_model: u8) -> PodTone {
    let mut payload = PodTone::new_podxt_tone(name)
        .unwrap()
        .to_podxt_payload()
        .unwrap();
    payload[32 + 13] = drive;
    payload[32 + 101] = 0;
    payload[32 + 120] = link_model;
    let mut tone = PodTone::from_podxt_payload(&payload, ContainerKind::L6pa).unwrap();
    tone.set_metadata(PodMetadata::Author, author).unwrap();
    tone
}

#[test]
fn model_only_replacement_preserves_destination_name_and_tags_in_both_directions() {
    let working = tone("Working", "Editor", 41, 10);
    let saved = tone("Saved", "Library", 23, 15);

    for (destination, source, expected) in
        [(&saved, &working, (41, 10)), (&working, &saved, (23, 15))]
    {
        let result = destination.with_settings(&source.settings()).unwrap();
        assert_eq!(result.name(), destination.name());
        assert_eq!(result.container(), destination.container());
        assert_eq!(
            result.metadata(PodMetadata::Author).unwrap(),
            destination.metadata(PodMetadata::Author).unwrap(),
        );
        assert!(result.settings() == source.settings());
        let encoded = result.to_podxt_payload().unwrap();
        assert_eq!((encoded[32 + 13], encoded[32 + 120]), expected);
    }
    assert_eq!(working.to_podxt_payload().unwrap()[32 + 13], 41);
    assert_eq!(saved.to_podxt_payload().unwrap()[32 + 13], 23);
}

#[test]
fn local_swap_captures_then_replaces_model_data_and_leaves_the_saved_copy_intact() {
    let working = tone("Working", "Editor", 41, 10);
    let saved = tone("Saved", "Library", 23, 15);
    let mut history = PodxtToneHistory::default();
    assert!(
        history
            .swap(0, &working, |_| panic!("A capture must not replace a tone"))
            .unwrap()
            == PodxtSwap::Captured
    );
    let mut candidate = None;
    assert!(
        history
            .swap(1, &saved, |bytes| {
                candidate = Some(PodTone::parse(bytes)?);
                Ok(())
            })
            .unwrap()
            == PodxtSwap::Exchanged
    );
    let candidate = candidate.unwrap();
    assert!(candidate.settings() == working.settings());
    assert_eq!(candidate.name(), "Saved");
    assert_eq!(
        candidate.metadata(PodMetadata::Author).unwrap().as_deref(),
        Some("Library")
    );

    assert!(
        history
            .swap(1, &saved, |_| panic!("Equal settings are a local no-op"))
            .unwrap()
            == PodxtSwap::NoChange
    );
    assert_eq!(saved.to_podxt_payload().unwrap()[32 + 13], 23);
}
