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
    drafts.revise_marked(target, &candidate, &library).unwrap();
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
    send_buffer_on(&mut session, &payload, || false).unwrap();
    assert!(session.link.frames.is_empty());
    let mut blocked = Session::new(Script::new([]), &BufferPolicy, &mut quiet);
    assert!(send_buffer(&mut blocked, &payload, || false).is_err());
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
        let result = send_flash_on(&mut session, prepared, &StoreControl::default());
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
    assert!(send_flash(&mut blocked, prepared, &StoreControl::default()).is_err());
}
