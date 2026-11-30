use super::*;
use line6_devices::{
    backup::BackupFolder,
    family::podxt::PodxtRequest,
    session::{Path as MidiPath, Quiet, Request},
};
use std::{
    collections::{BTreeMap, VecDeque},
    time::Duration,
};

fn slot(bank: BankKind, index: u16) -> Location {
    Location::new(bank, index).unwrap()
}

fn tone(name: &str) -> PodTone {
    let mut payload = [0; 160];
    payload[32 + 12] = 1;
    let mut tone = PodTone::from_podxt_payload(&payload, ContainerKind::L6pa).unwrap();
    tone.rename(name).unwrap();
    tone
}

fn setup(current: &PodTone, name: &str, container: ContainerKind) -> PodTone {
    let mut setup =
        PodTone::from_podxt_payload(&current.to_podxt_payload().unwrap(), container).unwrap();
    setup.rename(name).unwrap();
    setup
}

fn candidate(change: Change) -> PodTone {
    match change {
        Change::Slot(tone) => tone,
        _ => panic!("expected staged patch"),
    }
}

#[test]
fn targeted_get_copies_models_without_changing_current_name_or_location() {
    let current = tone("Current name");
    let mut source = tone("Source name");
    source.set_amp_drive_fraction(0.8).unwrap();
    let current_slot = slot(BankKind::Tones, 0);
    let source_slot = slot(BankKind::Tones, 127);
    let Change::Current {
        tone: result,
        payload,
    } = plan(
        Action::Get,
        &current,
        Some(current_slot),
        source_slot,
        &source,
        "",
    )
    .unwrap()
    else {
        panic!("expected a working-buffer send");
    };
    assert_eq!(result.name(), "Current name");
    assert_eq!(
        result.amp_drive_fraction().unwrap(),
        source.amp_drive_fraction().unwrap()
    );
    assert_eq!(payload.name(), "Current name");
    assert!(matches!(
        plan(
            Action::Get,
            &current,
            Some(current_slot),
            current_slot,
            &current,
            ""
        )
        .unwrap(),
        Change::Unchanged
    ));
    assert!(matches!(
        plan(
            Action::Send,
            &current,
            Some(current_slot),
            current_slot,
            &current,
            ""
        )
        .unwrap(),
        Change::Unchanged
    ));
}

#[test]
fn targeted_send_stages_the_full_tone_even_when_it_matches_flash() {
    let current = tone("Current name");
    let target = slot(BankKind::Tones, 127);
    let candidate = candidate(
        plan(
            Action::Send,
            &current,
            None,
            target,
            &tone("Prior name"),
            "",
        )
        .unwrap(),
    );
    assert_eq!(candidate.as_bytes(), current.as_bytes());
    let payload = edit_buffer::encode(&candidate).unwrap();
    let mut drafts = crate::podxt_live_drafts::LockerDrafts::default();
    let library = BTreeMap::from([(target.address(), payload.edit_dump())]);
    drafts
        .stage_locker_patch_marked(target, &candidate, &library)
        .unwrap();
    let draft = &drafts.slots[&target.address()];
    assert_eq!(draft.original, draft.candidate);
}

#[test]
fn setup_saves_copy_models_and_keep_or_choose_the_destination_name() {
    let mut current = tone("Current name");
    current.set_amp_drive_fraction(0.8).unwrap();
    let amp = setup(&current, "Fixed amp", ContainerKind::L6as);
    let amp_slot = amp_slot(&current).unwrap();
    assert_eq!(
        usize::from(amp_slot.index()),
        usize::from(edit_buffer::encode(&current).unwrap().as_bytes()[44])
    );
    let amp_saved =
        candidate(plan(Action::SaveAmp, &current, None, amp_slot, &amp, "Ignored").unwrap());
    assert_eq!(amp_saved.name(), "Fixed amp");
    assert_eq!(amp_saved.container(), ContainerKind::L6as);
    let fx = setup(&current, "Previous FX", ContainerKind::L6fs);
    let fx_slot = slot(BankKind::FxSetups, 63);
    for (input, expected) in [("", "Previous FX"), ("New FX", "New FX")] {
        let fx_saved =
            candidate(plan(Action::SaveFx, &current, None, fx_slot, &fx, input).unwrap());
        assert_eq!(fx_saved.name(), expected);
        assert_eq!(
            fx_saved.amp_drive_fraction().unwrap(),
            current.amp_drive_fraction().unwrap()
        );
        assert_eq!(fx_saved.container(), ContainerKind::L6fs);
    }
    assert!(plan(Action::SaveFx, &current, None, fx_slot, &tone("Not FX"), "").is_err());
    assert!(plan(Action::Get, &current, None, fx_slot, &fx, "").is_err());
    let empty = setup(&current, "", ContainerKind::L6fs);
    assert!(plan(Action::SaveFx, &current, None, fx_slot, &empty, "").is_err());
}

struct Script {
    frames: VecDeque<(Vec<u8>, Option<Vec<u8>>)>,
    reply: Option<Vec<u8>>,
    elapsed: Duration,
}

impl Script {
    fn new(frames: impl IntoIterator<Item = (Vec<u8>, Option<Vec<u8>>)>) -> Self {
        Self {
            frames: frames.into_iter().collect(),
            reply: None,
            elapsed: Duration::ZERO,
        }
    }
}

impl Link for Script {
    fn path(&self) -> MidiPath {
        MidiPath::PodxtMidi
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let (expected, reply) = self.frames.pop_front().expect("unexpected outgoing MIDI");
        assert_eq!(bytes, expected);
        assert!(self.reply.is_none());
        self.reply = reply;
        Ok(())
    }

    fn read(&mut self, duration: Duration) -> Result<Option<Vec<u8>>, String> {
        self.elapsed += duration;
        Ok(self.reply.take())
    }

    fn elapsed(&self) -> Duration {
        self.elapsed
    }

    fn pause(&mut self, duration: Duration) {
        self.elapsed += duration;
    }
}

fn identity() -> (Vec<u8>, Option<Vec<u8>>) {
    (
        PodxtRequest::Identity.bytes(),
        Some(crate::identity_stage::bridge_reply()),
    )
}

#[test]
fn manual_edit_buffer_send_admits_one_original_frame() {
    let payload = edit_buffer::encode(&tone("Working")).unwrap();
    let mut expected = vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a];
    expected.extend_from_slice(payload.as_bytes());
    expected.push(0xf7);
    let mut quiet = Quiet;
    let mut session = Session::new(
        Script::new([identity(), (expected, None)]),
        &edit_buffer::Policy,
        &mut quiet,
    );
    assert_eq!(
        edit_buffer::Exchange::Send(&payload)
            .run(&mut session, || false, &mut false)
            .unwrap(),
        None
    );
    assert!(session.link.frames.is_empty());
}

#[test]
fn targeted_working_buffer_sends_only_identity_and_one_edit_frame() {
    let payload = edit_buffer::encode(&tone("Working")).unwrap();
    let mut expected = vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a];
    expected.extend_from_slice(payload.as_bytes());
    expected.push(0xf7);
    let mut quiet = Quiet;
    let mut session = Session::new(
        Script::new([identity(), (expected, None)]),
        &BufferPolicy,
        &mut quiet,
    );
    send_buffer(&mut session, &payload, || false).unwrap();
    assert!(session.link.frames.is_empty());
    let mut blocked = Session::new(Script::new([identity()]), &BufferPolicy, &mut quiet);
    assert!(send_buffer(&mut blocked, &payload, || true).is_err());
}

#[test]
fn amp_flash_sends_one_addressed_tone_and_commit_and_obeys_ack() {
    let current = tone("Settings");
    let slot = amp_slot(&current).unwrap();
    let amp = setup(&current, "Fixed amp", ContainerKind::L6as);
    let payload = edit_buffer::encode(&amp).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut backup = BackupFolder::create(dir.path(), "backup").unwrap();
    backup.record("PODxt Live library backup at 2024-01-01 00:00:00 UTC.".into());
    backup
        .file("identity.syx", &crate::identity_stage::bridge_reply())
        .unwrap();
    for entry in Location::all(&BankKind::ALL) {
        backup
            .file(
                &podxt::backup::podxt_entry_name(entry),
                &payload.edit_dump().raw,
            )
            .unwrap();
    }
    let backup = backup.finish(true).unwrap();
    let address = slot.address();
    let mut addressed = vec![
        0xf0,
        0,
        1,
        0x0c,
        3,
        0x71,
        0x0a,
        (address >> 7) as u8,
        (address & 127) as u8,
    ];
    addressed.extend_from_slice(payload.as_bytes());
    addressed.push(0xf7);
    let commit = vec![0xf0, 0, 1, 0x0c, 3, 0x72, 0xf7];
    for response in [None, Some(0x51), Some(0x50)] {
        let ack = response.map(|value| vec![0xf0, 0, 1, 0x0c, 3, value, 0xf7]);
        let mut quiet = Quiet;
        let mut session = Session::new(
            Script::new([identity(), (addressed.clone(), None), (commit.clone(), ack)]),
            &hardware_gates::PodxtStorePolicy,
            &mut quiet,
        );
        let prepared = prepare_flash(&backup, slot, payload.clone()).unwrap();
        let result = send_flash(&mut session, prepared, &StoreControl::default());
        if response == Some(0x50) {
            assert_eq!(result.unwrap().raw, payload.edit_dump().raw);
        } else {
            assert!(result.unwrap_err().contains("state unknown"));
        }
        assert!(session.link.frames.is_empty());
    }
    let mut quiet = Quiet;
    let mut blocked = Session::new(
        Script::new([]),
        &hardware_gates::PodxtStorePolicy,
        &mut quiet,
    );
    let prepared = prepare_flash(&backup, slot, payload).unwrap();
    let control = StoreControl::default();
    control.cancel();
    assert!(send_flash(&mut blocked, prepared, &control).is_err());
}

#[test]
fn librarian_setup_uploads_only_the_original_amp_or_fx_subset() {
    use crate::pod_preset::PodMetadata;
    use crate::podxt_live_drafts::Drafts;

    // Independent byte offsets for the PODxt Live wire fields selected by
    // L6SharcToneEditor.OnSetCurrentPatch.
    let amp_offsets = [
        44, 45, 46, 47, 48, 53, 49, 103, 102, 108, 137, 52, 74, 92, 109, 146, 148, 149, 151,
    ];
    let fx_offsets = [
        58, 41, 37, 54, 55, 56, 57, 107, 111, 112, 113, 82, 88, 90, 83, 84, 85, 86, 87, 89, 61, 93,
        60, 66, 120, 63, 65, 67, 117, 118, 119, 62, 94, 70, 68, 50, 69, 73, 72, 71,
    ];
    let mut current_bytes = [0; 160];
    current_bytes[32 + 111] = 0;
    current_bytes[32 + 101] = 127; // EQ enabled is outside AMP.
    current_bytes[32 + 120] = 10; // Linked Variax choice is outside both.
    current_bytes[32 + 89] = 10; // Tempo is outside FX.
    let mut current = PodTone::from_podxt_payload(&current_bytes, ContainerKind::L6pa).unwrap();
    current.rename("Working tone").unwrap();
    current
        .set_metadata(PodMetadata::Notes, "Retained tone notes")
        .unwrap();

    let mut source_bytes = [64; 160];
    source_bytes[..32].fill(b' ');
    for (offset, value) in [
        (44, 2),
        (102, 1),
        (103, 2),
        (107, 3),
        (90, 3),
        (120, 3),
        (69, 3),
        (83, 4),
        (63, 4),
    ] {
        source_bytes[offset] = value;
    }
    for (kind, offsets) in [
        (ContainerKind::L6as, &amp_offsets[..]),
        (ContainerKind::L6fs, &fx_offsets[..]),
    ] {
        let mut source = PodTone::from_podxt_payload(&source_bytes, kind).unwrap();
        source.rename("Setup name").unwrap();
        source
            .set_metadata(PodMetadata::Notes, "Setup notes")
            .unwrap();
        let canonical_source = edit_buffer::encode(&source).unwrap();
        let canonical_current = edit_buffer::encode(&current).unwrap();
        let mut expected = *canonical_current.as_bytes();
        for &offset in offsets {
            expected[offset] = canonical_source.as_bytes()[offset];
        }
        let plan = apply_librarian_setup(&current, source, Some(podxt::Packs(15))).unwrap();
        assert_eq!(plan.payload.as_bytes(), &expected, "{kind:?}");
        assert_eq!(plan.tone.name(), current.name());
        assert_eq!(
            plan.tone.metadata(PodMetadata::Notes).unwrap(),
            current.metadata(PodMetadata::Notes).unwrap()
        );
        assert!(plan.unavailable_models.is_empty());

        let mut frame = vec![0xf0, 0, 1, 0x0c, 3, 0x74, 0x0a];
        frame.extend(expected);
        frame.push(0xf7);
        let mut quiet = Quiet;
        let mut session = Session::new(
            Script::new([identity(), (frame, None)]),
            &BufferPolicy,
            &mut quiet,
        );
        send_buffer(&mut session, &plan.payload, || false).unwrap();
        assert!(session.link.frames.is_empty());

        let channel = slot(BankKind::Tones, 17);
        let mut drafts = Drafts::default();
        drafts.mark_unsynchronized(channel, plan.payload.clone());
        assert_eq!(drafts.attached.len(), 1);
        assert_eq!(drafts.attached[&channel.address()].payload, plan.payload);
    }
}

#[test]
fn librarian_setup_resolves_unavailable_models_using_cached_packs() {
    let current = tone("Working tone");
    let mut amp = setup(&current, "Amp Setup", ContainerKind::L6as);
    let gated = pod_parameter_table()
        .catalog
        .iter()
        .find(|model| model.block == "amp" && model.pack != 0)
        .unwrap();
    amp.select_editor_model("AMP_MODEL", gated.id, 15).unwrap();

    let installed = apply_librarian_setup(&current, amp.clone(), Some(podxt::Packs(15))).unwrap();
    assert_eq!(installed.tone.amp_model_id(), Some(gated.id));
    assert!(installed.unavailable_models.is_empty());

    let unavailable = apply_librarian_setup(&current, amp, Some(podxt::Packs(0))).unwrap();
    assert_eq!(unavailable.tone.amp_model_id(), Some(0x0002_0000));
    assert_eq!(
        unavailable.unavailable_models,
        [podxt::models::name(gated.id).unwrap()]
    );
}
