//! Shared PODxt staging and unsaved-change evidence.

use crate::pod_preset::{ContainerKind, PODXT_BANKS, PodBundleLibrary, PodTone};
use line6_devices::family::podxt::{
    BankKind, EditBuffer, EditorBuffer, LiveTarget, Location, TonePayload,
};
use std::collections::{BTreeMap, HashMap};

pub fn stage_control(targets: &mut Vec<LiveTarget>, target: LiveTarget) {
    match targets
        .iter_mut()
        .find(|entry| entry.control() == target.control())
    {
        Some(entry) => *entry = target,
        None => targets.push(target),
    }
}

pub fn pending_changes(
    locker: bool,
    staged: bool,
    (attached, previous): (usize, usize),
) -> Vec<String> {
    let mut pending = Vec::new();
    if locker {
        pending.push("Staged Tone Locker changes".into());
    }
    if staged {
        pending.push("Staged PODxt working-buffer controls".into());
    }
    if attached + previous != 0 {
        pending.push(format!(
            "{} unsaved PODxt channel drafts (working-buffer edits)",
            attached + previous
        ));
    }
    pending
}

#[derive(Default)]
pub struct Drafts {
    // LivePanel rotates this map whenever the verified attachment changes.
    pub attached: HashMap<u16, SessionDraft>,
    pub previous_attachments: Vec<HashMap<u16, SessionDraft>>,
}

pub struct SessionDraft {
    pub payload: TonePayload,
    pub imported: bool,
}

impl Drafts {
    pub fn end_attachment(&mut self) {
        if !self.attached.is_empty() {
            self.previous_attachments
                .push(std::mem::take(&mut self.attached));
        }
    }

    pub fn counts(&self) -> (usize, usize) {
        (
            self.attached.len(),
            self.previous_attachments.iter().map(HashMap::len).sum(),
        )
    }

    pub fn discard(&mut self) {
        self.attached.clear();
        self.previous_attachments.clear();
    }

    pub fn record_edit(
        &mut self,
        original: &EditorBuffer,
        current: &EditorBuffer,
        observed: &EditorBuffer,
    ) {
        let slot = observed.channel;
        let (Some(after), Ok(original)) = (
            observed.changed_draft_from(current),
            TonePayload::from_dump(&original.tone),
        ) else {
            return;
        };
        if after == original {
            self.attached.remove(&slot.address());
        } else {
            self.attached.insert(
                slot.address(),
                SessionDraft {
                    payload: after,
                    imported: false,
                },
            );
        }
    }
}

#[derive(Default)]
pub struct LockerDrafts {
    pub slots: BTreeMap<u16, StagedTone>,
}

impl LockerDrafts {
    pub fn discard(&mut self) {
        self.slots.clear();
    }

    pub fn discard_slot(&mut self, slot: Location) -> bool {
        self.slots.remove(&slot.address()).is_some()
    }
}

#[derive(Clone)]
pub struct StagedTone {
    pub original: TonePayload,
    pub candidate: TonePayload,
}

fn kind(bank: BankKind) -> ContainerKind {
    match bank {
        BankKind::Tones => ContainerKind::L6pa,
        BankKind::AmpSetups => ContainerKind::L6as,
        BankKind::FxSetups => ContainerKind::L6fs,
    }
}

pub fn decode(payload: &TonePayload, location: Location) -> Result<PodTone, String> {
    PodTone::from_podxt_payload(payload.as_bytes(), kind(location.kind()))
        .map_err(|error| error.detail())
}

pub fn stage_bundle(
    bundle: &PodBundleLibrary,
    library: &BTreeMap<u16, EditBuffer>,
) -> Result<BTreeMap<u16, StagedTone>, String> {
    if bundle.bank_count() != PODXT_BANKS.len() || library.len() != 299 {
        return Err(
            "Send bundle requires a complete device read and an L6BA with all three banks.".into(),
        );
    }
    if bundle.as_bytes().get(8..12) != Some(b"L6BA") {
        return Err("Send bundle needs a fixed L6BA bundle.".into());
    }
    let mut staged = BTreeMap::new();
    for (index, (name, _, count)) in PODXT_BANKS.into_iter().enumerate() {
        if bundle.bank_name(index) != Some(name) || bundle.preset_count(index) != Some(count) {
            return Err(format!("Send bundle needs {count} entries in {name}."));
        }
        for slot in Location::all(&[BankKind::ALL[index]]) {
            let tone = bundle
                .tone(index, usize::from(slot.index()))
                .map_err(|error| error.detail())?;
            let original = library
                .get(&slot.address())
                .ok_or("Device slot is missing.")?;
            if let Some(tone) = changed_payload(&tone, slot, original)? {
                staged.insert(slot.address(), tone);
            }
        }
    }
    Ok(staged)
}

pub fn changed_payload(
    file: &PodTone,
    slot: Location,
    original: &EditBuffer,
) -> Result<Option<StagedTone>, String> {
    if file.container() != kind(slot.kind()) {
        return Err(format!(
            "{} accepts {} files.",
            slot.slot_name(),
            kind(slot.kind()).tag()
        ));
    }
    let original = TonePayload::from_dump(original)?;
    // Patch known fields over the captured raw bytes. A Java-format backup
    // cannot carry the device's unassigned bytes or physical pedal position.
    let canonical = decode(&original, slot)?
        .to_podxt_payload()
        .map_err(|error| error.detail())?;
    let changed = file.to_podxt_payload().map_err(|error| error.detail())?;
    let mut target = *original.as_bytes();
    for (index, (old, new)) in canonical.into_iter().zip(changed).enumerate() {
        if old != new {
            target[index] = new;
        }
    }
    let target = TonePayload::from_bytes(target)?;
    Ok((target != original).then_some(StagedTone {
        original,
        candidate: target,
    }))
}
