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

#[cfg(feature = "usb")]
#[test]
fn connected_swap_commands_keep_metadata_and_exchange_only_the_next_source() {
    use variax_workbench::podxt_edit_buffer::{SwapAction, SwapBuffer, encode};

    let working = tone("Working", "Editor", 41, 10);
    let saved = tone("Saved", "Library", 23, 15);
    let mut swap = SwapBuffer::default();

    assert!(swap.apply(SwapAction::Paste, &working).unwrap().is_none());
    assert!(swap.apply(SwapAction::Copy, &working).unwrap().is_none());
    let pasted = swap.apply(SwapAction::Paste, &saved).unwrap().unwrap();
    let exchanged = swap.apply(SwapAction::Exchange, &saved).unwrap().unwrap();
    for result in [pasted, exchanged] {
        assert_eq!(result.name(), "Saved");
        assert_eq!(
            result.metadata(PodMetadata::Author).unwrap().as_deref(),
            Some("Library")
        );
        assert_eq!(encode(&result).unwrap().as_bytes()[32 + 13], 41);
    }

    let restored = swap.apply(SwapAction::Paste, &working).unwrap().unwrap();
    assert_eq!(restored.name(), "Working");
    assert_eq!(
        restored.metadata(PodMetadata::Author).unwrap().as_deref(),
        Some("Editor")
    );
    assert_eq!(encode(&restored).unwrap().as_bytes()[32 + 13], 23);
    assert_eq!(encode(&saved).unwrap().as_bytes()[32 + 13], 23);
}

#[cfg(feature = "usb")]
#[test]
fn get_followup_encodes_the_accepted_or_outgoing_tone() {
    use variax_workbench::podxt_edit_buffer::{decode, get_followup};

    let outgoing = tone("Outgoing", "Editor", 41, 10);
    let incoming = tone("Incoming", "Wire", 23, 15);
    for (accepted, name, drive) in [(true, "Incoming", 23), (false, "Outgoing", 41)] {
        let payload = get_followup(&incoming, Some(&outgoing), accepted).unwrap();
        assert_eq!(payload.name(), name);
        assert_eq!(payload.as_bytes()[32 + 13], drive);
        assert_eq!(
            decode(&payload)
                .unwrap()
                .metadata(PodMetadata::Author)
                .unwrap(),
            None
        );
    }
}

#[cfg(feature = "usb")]
#[test]
fn model_application_remains_dirty_even_for_matching_bytes_until_save_or_revert() {
    use variax_workbench::pod_preset::{Library, save_podxt_draft_open};

    let current = tone("Same", "Editor", 41, 10);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tone.l6t");
    current.save_copy(&path).unwrap();
    let mut library = Library::default();
    let index = library.import_bytes(current.as_bytes().to_vec()).unwrap();
    library.mark_models_applied(index);
    assert!(library.is_dirty(index));
    assert_eq!(library.first_dirty(), Some(index));
    save_podxt_draft_open(&mut library, None, index, &path).unwrap();
    assert!(!library.any_dirty());
    library.mark_models_applied(index);
    std::fs::write(&path, b"External editor changes").unwrap();
    assert!(save_podxt_draft_open(&mut library, None, index, &path).is_err());
    assert!(library.is_dirty(index));
    assert_eq!(std::fs::read(path).unwrap(), b"External editor changes");
    library.revert_unsaved(index).unwrap();
    assert!(!library.any_dirty());
}

#[cfg(feature = "usb")]
#[test]
fn get_uses_cached_packs_for_original_model_fallbacks() {
    use line6_devices::family::podxt::{Packs, TonePayload, models};
    use variax_workbench::podxt_edit_buffer::{decode_get, encode};

    let mut payload = *encode(&tone("Packed tone", "Wire", 41, 10))
        .unwrap()
        .as_bytes();
    let amp = models::AMP_MODELS
        .iter()
        .position(|id| *id == 0x0003_0001)
        .unwrap();
    let stomp = models::STOMP_MODELS
        .iter()
        .position(|id| *id == 0x0200_0003)
        .unwrap();
    payload[32 + 12] = amp as u8;
    payload[32 + 75] = stomp as u8;
    payload[32 + 25] = 127;
    let payload = TonePayload::from_bytes(payload).unwrap();
    let (installed, warnings) = decode_get(&payload, Some(Packs(12))).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(installed.amp_model_id(), Some(0x0003_0001));
    assert_eq!(installed.stomp_model_id(), Some(0x0200_0003));

    let (fallback, warnings) = decode_get(&payload, Some(Packs(0))).unwrap();
    assert_eq!(warnings.len(), 2);
    assert_eq!(fallback.amp_model_id(), Some(0x0002_002e));
    assert_eq!(fallback.stomp_model_id(), Some(0x0205_0000));
    assert_eq!(encode(&fallback).unwrap().as_bytes()[32 + 25], 0);
    assert_eq!(encode(&fallback).unwrap().as_bytes()[32 + 13], 41);
    assert_eq!(fallback.name(), "Packed tone");
}
