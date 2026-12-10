use super::*;
use variax_workbench::{
    pod_preset::{ContainerKind, PodMetadata},
    podxt_live_drafts::decode,
};

fn fixture(name: &str, link: u8) -> EditBuffer {
    let mut bytes = vec![0; podxt::EDIT_BUFFER_LEN];
    bytes[..7].copy_from_slice(&[0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a]);
    bytes[7..39].fill(b' ');
    bytes[7..7 + name.len()].copy_from_slice(name.as_bytes());
    bytes[39 + 120] = link;
    bytes[39 + 2] = 64; // Reserved byte absent from IFF.
    bytes[167] = 0xf7;
    EditBuffer::parse(bytes).unwrap()
}

#[test]
fn sync_prepares_the_latest_session_copy_without_a_backup() {
    use super::super::tests::valid_dump;

    let slot = Location::tone_from_label("1B").unwrap();
    let stored = valid_dump("Saved");
    let draft = TonePayload::from_dump(&valid_dump("Edited")).unwrap();
    let library = BTreeMap::from([(slot.address(), stored.clone())]);
    let prepared = LockerDrafts::default()
        .prepare_selected(&library, &[slot], |target| {
            (target == slot).then_some(&draft)
        })
        .unwrap();
    assert_eq!(prepared.len(), 1);
    assert_eq!(prepared[0].confirmation(), "STORE PODXT 1B");
    assert!(prepared[0].original_matches(&TonePayload::from_dump(&stored).unwrap()));
    assert_eq!(prepared[0].candidate_name(), "Edited");
}

#[test]
fn reverse_selection_order_is_preserved_for_in_tree_operations() {
    let slot = |index| Location::new(BankKind::Tones, index).unwrap();
    let library: BTreeMap<_, _> = ["A", "B", "C", "D", "E"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| (slot(index as u16).address(), fixture(name, 0)))
        .collect();
    let locker = Locker {
        selected_slots: [slot(0).address(), slot(2).address()].into(),
        selected_order: vec![slot(2).address(), slot(0).address()],
        ..Locker::default()
    };
    assert_eq!(locker.ordered_drag_slots(), [slot(2), slot(0)]);

    let mut swapped = LockerDrafts::default();
    swapped
        .swap_group(&locker.ordered_drag_slots(), slot(3), &library)
        .unwrap();
    for (index, name) in ["E", "B", "D", "C", "A"].into_iter().enumerate() {
        assert_eq!(
            swapped.tone(slot(index as u16), &library).unwrap().name(),
            name
        );
    }
    let mut reordered = LockerDrafts::default();
    reordered
        .reorder_group(&locker.ordered_drag_slots(), slot(4), true, &library)
        .unwrap();
    for (index, name) in ["B", "D", "E", "C", "A"].into_iter().enumerate() {
        assert_eq!(
            reordered.tone(slot(index as u16), &library).unwrap().name(),
            name
        );
    }
    let mut copied = LockerDrafts::default();
    let tones = locker
        .ordered_drag_slots()
        .into_iter()
        .map(|slot| copied.tone(slot, &library).unwrap())
        .collect::<Vec<_>>();
    copied.drop_tones(&tones, slot(3), &library).unwrap();
    assert_eq!(copied.tone(slot(3), &library).unwrap().name(), "C");
    assert_eq!(copied.tone(slot(4), &library).unwrap().name(), "A");
    assert!(copied.queue.is_empty() && reordered.queue.is_empty() && swapped.queue.is_empty());
    assert_eq!(library[&slot(0).address()].name(), "A");
}

#[test]
fn grouped_device_drop_uses_successive_positions_and_leaves_the_baseline_untouched() {
    let bank = BankKind::Tones;
    let slot = |index| Location::new(bank, index).unwrap();
    let library = [("A", 0), ("B", 1), ("C", 2), ("D", 3), ("E", 4)]
        .into_iter()
        .map(|(name, index)| (slot(index).address(), fixture(name, 0)))
        .collect();
    let mut edits = LockerDrafts::default();
    edits
        .swap_group(&[slot(0), slot(1)], slot(2), &library)
        .unwrap();
    for (index, name) in ["C", "D", "A", "B", "E"].into_iter().enumerate() {
        assert_eq!(
            edits.tone(slot(index as u16), &library).unwrap().name(),
            name
        );
    }
    edits
        .reorder_group(&[slot(0), slot(2)], slot(4), true, &library)
        .unwrap();
    for (index, name) in ["D", "B", "E", "C", "A"].into_iter().enumerate() {
        assert_eq!(
            edits.tone(slot(index as u16), &library).unwrap().name(),
            name
        );
    }
    assert!(edits.queue.is_empty());
    assert_eq!(library[&slot(0).address()].name(), "A");
}

#[test]
fn overlapping_drop_follows_moved_sources_and_keeps_valid_pairs_after_rejection() {
    let tone = |index| Location::new(BankKind::Tones, index).unwrap();
    let setup = Location::new(BankKind::AmpSetups, 0).unwrap();
    let library = ["A", "B", "C", "D", "E", "F"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| (tone(index as u16).address(), fixture(name, 0)))
        .collect();
    let mut edits = LockerDrafts::default();
    let result = edits.swap_group(&[tone(0), tone(1), tone(3), setup], tone(2), &library);
    assert!(result.is_err());
    for (index, name) in ["C", "E", "A", "B", "D", "F"].into_iter().enumerate() {
        assert_eq!(
            edits.tone(tone(index as u16), &library).unwrap().name(),
            name
        );
    }
    assert!(edits.queue.is_empty());
}

#[test]
fn send_bundle_marks_every_slot_and_preserves_unassigned_device_bytes() {
    let snapshot = Snapshot {
        library: Location::all(&BankKind::ALL)
            .map(|slot| (slot.address(), fixture("Before", 10)))
            .collect(),
        ..Default::default()
    };
    let mut bundle = backup_bundle(&snapshot).unwrap();
    let identical = stage_bundle(&bundle, &snapshot.library).unwrap();
    assert_eq!(identical.len(), snapshot.library.len());
    assert!(
        identical
            .values()
            .all(|stage| stage.candidate == stage.original)
    );
    bundle
        .edit_tone(2, 0, |tone| tone.rename("New name"))
        .unwrap();

    let staged = stage_bundle(&bundle, &snapshot.library).unwrap();
    let target = Location::new(BankKind::FxSetups, 0).unwrap();
    let stage = &staged[&target.address()];
    assert_eq!(stage.candidate.name(), "New name");
    assert_eq!(stage.candidate.as_bytes()[32 + 2], 64);
    assert_eq!(stage.original.name(), "Before");
    assert_eq!(
        staged
            .values()
            .filter(|stage| stage.candidate != stage.original)
            .count(),
        1
    );
    assert!(stage_bundle(&bundle, &BTreeMap::new()).is_err());
}

#[test]
fn slot_type_is_checked_and_cancelling_sync_keeps_edits_staged() {
    let raw = fixture("Before", 0);
    let slot = Location::new(BankKind::AmpSetups, 8).unwrap();
    let snapshot = Snapshot {
        library: BTreeMap::from([(slot.address(), raw.clone())]),
        ..Default::default()
    };
    let source = TonePayload::from_dump(&raw).unwrap();
    let mut tone = decode(&source, slot).unwrap();
    tone.rename("Renamed").unwrap();

    let wrong = PodTone::from_podxt_payload(source.as_bytes(), ContainerKind::L6fs).unwrap();
    let mut locker = Locker::default();
    assert!(locker.revise(slot, &wrong, &snapshot).is_err());
    locker.revise(slot, &tone, &snapshot).unwrap();
    assert!(locker.dirty());

    locker.pending_sync = Some(PendingSync {
        direction: SyncDirection::Write,
        slots: vec![slot],
        log: CommandLog::begin(&egui::Context::default(), PodxtAction::QueueSelectedSlot),
    });
    locker.cancel();
    assert!(!locker.syncing());
    assert!(locker.dirty());
}

#[test]
fn channel_review_warns_only_for_a_different_linked_model() {
    let slot = Location::new(BankKind::Tones, 0).unwrap();
    let mut snapshot = Snapshot {
        tone: Some(fixture("Current", 15)),
        library: BTreeMap::from([(slot.address(), fixture("Other", 10))]),
        ..Default::default()
    };
    assert!(
        link_warning(&snapshot, slot)
            .unwrap()
            .contains("F-T-Model - 1")
    );
    snapshot.tone = Some(fixture("Current", 10));
    assert!(link_warning(&snapshot, slot).is_none());
    snapshot.library.insert(slot.address(), fixture("Keep", 0));
    assert!(link_warning(&snapshot, slot).is_none());
}

#[test]
fn locker_retains_the_full_document_through_acknowledgement_until_a_device_read() {
    let slot = Location::new(BankKind::FxSetups, 0).unwrap();
    let mut snapshot = Snapshot {
        library: Location::all(&BankKind::ALL)
            .map(|location| (location.address(), fixture("Before", 0)))
            .collect(),
        ..Default::default()
    };
    let mut locker = Locker::default();
    let mut document = locker.tone(slot, &snapshot).unwrap();
    let name = "12345678901234567890123456789012";
    document.rename(name).unwrap();
    document
        .set_metadata(PodMetadata::Notes, "File-only notes")
        .unwrap();
    locker.revise_marked(slot, &document, &snapshot).unwrap();
    assert_eq!(locker.tone(slot, &snapshot).unwrap(), document);

    let written = locker.staged(slot).unwrap().clone();
    assert_eq!(&written.as_bytes()[..32], name.as_bytes());
    assert_eq!(decode(&written, slot).unwrap().name(), &name[..16]);
    locker.accept_stored(slot);
    snapshot.library.insert(slot.address(), written.edit_dump());
    assert!(!locker.dirty());
    assert_eq!(locker.tone(slot, &snapshot).unwrap(), document);
    assert_eq!(
        locker
            .staging
            .bundle(&snapshot.library)
            .unwrap()
            .tone(2, 0)
            .unwrap(),
        document
    );

    locker.accept_read(slot);
    let refreshed = locker.tone(slot, &snapshot).unwrap();
    assert_eq!(refreshed.name(), &name[..16]);
    assert_eq!(refreshed.metadata(PodMetadata::Notes).unwrap(), None);
}
