//! Shared PODxt staging and unsaved-change evidence.

use crate::{
    History, HistoryAction,
    families::podxt::swap_librarian_rows,
    pod_preset::{ContainerKind, PODXT_BANKS, PodBundleLibrary, PodTone, pod_bundle_from_tones},
    podxt_live_actions::restore::same_tone,
    session_patch::SessionCopies,
};
use line6_devices::family::podxt::{
    self, BankKind, EditBuffer, EditorBuffer, LiveTarget, Location, PreparedStore, TonePayload,
};
use std::collections::{BTreeMap, HashMap, VecDeque};

/// One Undo held behind an in-flight direct edit, bound to its observed state.
/// The caller owns admission, cancellation, logging and receiver validation.
pub struct PendingDirectUndo<Binding, Log> {
    pub binding: Binding,
    pub target: EditorBuffer,
    pub previous_target: Option<EditorBuffer>,
    pub history_revision: u64,
    pub log: Log,
}

impl<Binding, Log> PendingDirectUndo<Binding, Log> {
    /// A no-op edit falls back to the preceding completed Undo, if any.
    pub fn target_after(&self, current: &EditorBuffer) -> Option<&EditorBuffer> {
        if current.packs != self.target.packs || !same_tone(current, &self.target) {
            Some(&self.target)
        } else {
            self.previous_target.as_ref()
        }
    }
}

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
    pub attached: BTreeMap<u16, SessionDraft>,
    pub previous_attachments: Vec<BTreeMap<u16, SessionDraft>>,
    history: HashMap<u16, History<EditorBuffer>>,
    gesture: Option<u16>,
    history_revision: u64,
}

pub struct SessionDraft {
    pub payload: TonePayload,
    pub imported: bool,
}

impl<Patch> SessionCopies<Location> for BTreeMap<u16, Patch> {
    type Patch = Patch;

    fn modified_copy(&self, slot: Location) -> Option<&Patch> {
        self.get(&slot.address())
    }
}

impl Drafts {
    /// Changes whenever an Undo/Redo state or its playing snapshot can change.
    pub fn history_revision(&self) -> u64 {
        self.history_revision
    }

    /// Invalidate history decisions bound to an earlier playing observation.
    pub fn observe_playing_snapshot(&mut self) {
        self.history_revision = self.history_revision.wrapping_add(1);
    }

    pub fn end_attachment(&mut self) {
        self.clear_history();
        if !self.attached.is_empty() {
            self.previous_attachments
                .push(std::mem::take(&mut self.attached));
        }
    }

    pub fn counts(&self) -> (usize, usize) {
        (
            self.attached.len(),
            self.previous_attachments.iter().map(BTreeMap::len).sum(),
        )
    }

    pub fn discard(&mut self) {
        self.clear_history();
        self.attached.clear();
        self.previous_attachments.clear();
    }

    pub fn clear_history(&mut self) {
        self.history_revision = self.history_revision.wrapping_add(1);
        self.history.clear();
        self.gesture = None;
    }

    pub fn reset_history(&mut self, slot: Location) {
        self.history_revision = self.history_revision.wrapping_add(1);
        self.history.remove(&slot.address());
        if self.gesture == Some(slot.address()) {
            self.gesture = None;
        }
    }

    pub fn set_history_baseline(&mut self, buffer: &EditorBuffer) {
        self.reset_history(buffer.channel);
        self.history
            .insert(buffer.channel.address(), History::new(buffer.clone()));
    }

    pub fn end_gesture(&mut self, current: &EditorBuffer) {
        let address = current.channel.address();
        if self.gesture == Some(address) {
            self.history_revision = self.history_revision.wrapping_add(1);
            self.gesture = None;
            if let Some(history) = self.history.get_mut(&address) {
                history.end_gesture(current, same_tone);
            }
        }
    }

    pub fn record_direct(
        &mut self,
        original: &EditorBuffer,
        before: &EditorBuffer,
        after: &EditorBuffer,
        grouped: bool,
    ) {
        self.history_revision = self.history_revision.wrapping_add(1);
        if !grouped {
            self.end_gesture(before);
        }
        if same_tone(before, after) {
            return;
        }
        let address = before.channel.address();
        let history = self
            .history
            .entry(address)
            .or_insert_with(|| History::new(original.clone()));
        if grouped {
            self.gesture = Some(address);
            history.begin_gesture(before);
        }
        history.record(before.clone());
    }

    /// The start of this slot's still-active grouped gesture.
    pub fn gesture_start(&self, current: &EditorBuffer) -> Option<&EditorBuffer> {
        let address = current.channel.address();
        (self.gesture == Some(address))
            .then(|| self.history.get(&address)?.gesture_start())
            .flatten()
    }

    /// The latest completed Undo step, excluding an ongoing gesture.
    pub fn previous_undo(&self, current: &EditorBuffer) -> Option<&EditorBuffer> {
        self.history
            .get(&current.channel.address())?
            .previous_undo()
    }

    pub fn history_target(
        &self,
        current: &EditorBuffer,
        action: HistoryAction,
    ) -> Option<&EditorBuffer> {
        self.history
            .get(&current.channel.address())?
            .target(action, current, same_tone)
    }

    pub fn accept_history(
        &mut self,
        original: &EditorBuffer,
        before: &EditorBuffer,
        restored: &EditorBuffer,
        action: HistoryAction,
    ) {
        self.history_revision = self.history_revision.wrapping_add(1);
        let mut current = before.clone();
        if let Some(history) = self.history.get_mut(&before.channel.address()) {
            history.apply(action, &mut current, same_tone);
        }
        self.gesture = None;
        if restored.channel.kind() == BankKind::Tones
            && Self::history_sync_changed(before, restored)
        {
            if Self::history_sync_changed(original, restored) {
                if let Ok(payload) = TonePayload::from_dump(&restored.tone) {
                    self.mark_unsynchronized(restored.channel, payload);
                }
            } else {
                self.attached.remove(&restored.channel.address());
            }
        }
    }

    fn history_sync_changed(before: &EditorBuffer, after: &EditorBuffer) -> bool {
        // The physical volume pedal byte is outside the ordinary draft marker.
        before.tone.raw[7..46] != after.tone.raw[7..46]
            || before.tone.raw[47..167] != after.tone.raw[47..167]
    }

    pub fn mark_unsynchronized(&mut self, slot: Location, payload: TonePayload) {
        self.attached.insert(
            slot.address(),
            SessionDraft {
                payload,
                imported: false,
            },
        );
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

pub struct LockerDrafts {
    pub slots: BTreeMap<u16, StagedTone>,
    history: History<BTreeMap<u16, StagedTone>>,
    retained: BTreeMap<u16, PodTone>,
    pub queue: VecDeque<Location>,
}

impl Default for LockerDrafts {
    fn default() -> Self {
        Self {
            slots: BTreeMap::new(),
            history: History::new(BTreeMap::new()),
            retained: BTreeMap::new(),
            queue: VecDeque::new(),
        }
    }
}

impl LockerDrafts {
    fn candidate(&self) -> Self {
        Self {
            slots: self.slots.clone(),
            retained: self.retained.clone(),
            ..Self::default()
        }
    }

    pub fn discard(&mut self) {
        self.history.clear_steps();
        self.slots.clear();
    }

    pub fn can_restore(&self, action: HistoryAction) -> bool {
        self.queue.is_empty()
            && self
                .history
                .target(action, &self.slots, PartialEq::eq)
                .is_some()
    }

    pub fn restore(&mut self, action: HistoryAction) -> bool {
        self.queue.is_empty() && self.history.apply(action, &mut self.slots, PartialEq::eq)
    }

    pub fn replace_staged(&mut self, slots: BTreeMap<u16, StagedTone>) {
        if self.slots != slots {
            self.history
                .record(std::mem::replace(&mut self.slots, slots));
        }
    }

    pub fn discard_slot(&mut self, slot: Location) -> bool {
        if self.slots.contains_key(&slot.address()) {
            let mut next = self.slots.clone();
            next.remove(&slot.address());
            self.replace_staged(next);
            true
        } else {
            false
        }
    }

    /// A store acknowledges the wire data. The bundle keeps the original
    /// document, including fields that the device cannot return.
    pub fn accept_stored(&mut self, slot: Location) {
        self.history.clear_steps();
        if let Some(staged) = self.slots.remove(&slot.address()) {
            self.retained.insert(slot.address(), staged.document);
        } else {
            self.retained.remove(&slot.address());
        }
    }

    pub fn accept_read(&mut self, slot: Location) {
        self.history.clear_steps();
        self.slots.remove(&slot.address());
        self.forget_retained(slot);
    }

    pub fn forget_retained(&mut self, slot: Location) {
        self.retained.remove(&slot.address());
    }

    pub fn clear_retained(&mut self) {
        self.retained.clear();
    }

    pub fn cached_name(&self, slot: Location) -> Option<&str> {
        self.document(slot).map(PodTone::name)
    }

    fn document(&self, slot: Location) -> Option<&PodTone> {
        self.slots
            .get(&slot.address())
            .map(|staged| &staged.document)
            .or_else(|| self.retained.get(&slot.address()))
    }

    pub fn payload(
        &self,
        slot: Location,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<TonePayload, String> {
        if let Some(staged) = self.slots.get(&slot.address()) {
            return Ok(staged.candidate.clone());
        }
        TonePayload::from_dump(
            library
                .get(&slot.address())
                .ok_or("Read this slot first.")?,
        )
    }

    pub fn revise(
        &mut self,
        slot: Location,
        source: &PodTone,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        self.revise_logged(slot, source, library, false)
    }

    /// Explicit targeted transfers mark the destination even for equal bytes.
    pub fn stage_locker_patch_marked(
        &mut self,
        slot: Location,
        source: &PodTone,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        self.revise_logged(slot, source, library, true)
    }

    fn revise_logged(
        &mut self,
        slot: Location,
        source: &PodTone,
        library: &BTreeMap<u16, EditBuffer>,
        mark: bool,
    ) -> Result<(), String> {
        let before = self.slots.clone();
        self.revise_with_mark(slot, source, library, mark)?;
        if self.slots != before {
            self.history.record(before);
        }
        Ok(())
    }

    fn revise_with_mark(
        &mut self,
        slot: Location,
        source: &PodTone,
        library: &BTreeMap<u16, EditBuffer>,
        force_unsync: bool,
    ) -> Result<(), String> {
        let original = library
            .get(&slot.address())
            .ok_or("Read this slot first.")?;
        let tone = validated_revision(source, slot, original)?;
        let differs = force_unsync
            || tone.candidate != tone.original
            || match self.retained.get(&slot.address()) {
                Some(retained) => source != retained,
                None => source != &decode(&tone.original, slot)?,
            };
        if differs {
            self.slots.insert(slot.address(), tone);
        } else {
            self.slots.remove(&slot.address());
        }
        Ok(())
    }

    pub fn tone(
        &self,
        slot: Location,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<PodTone, String> {
        match self.document(slot) {
            Some(document) => Ok(document.clone()),
            None => decode(&self.payload(slot, library)?, slot),
        }
    }

    pub fn bundle(&self, library: &BTreeMap<u16, EditBuffer>) -> Result<PodBundleLibrary, String> {
        let banks = BankKind::ALL
            .into_iter()
            .map(|bank| {
                let tones = Location::all(&[bank])
                    .map(|slot| self.tone(slot, library))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((bank.name(), tones))
            })
            .collect::<Result<Vec<_>, String>>()?;
        pod_bundle_from_tones(true, &banks).map_err(|error| error.detail())
    }

    pub fn stage_bank(
        &mut self,
        bundle: &PodBundleLibrary,
        source: usize,
        bank: BankKind,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        let mut next = self.candidate();
        next.stage_bank_rows(bundle, source, bank, library, false)?;
        self.replace_staged(next.slots);
        Ok(())
    }

    fn stage_bank_rows(
        &mut self,
        bundle: &PodBundleLibrary,
        source: usize,
        bank: BankKind,
        library: &BTreeMap<u16, EditBuffer>,
        mark: bool,
    ) -> Result<(), String> {
        if (!mark && bundle.is_collection())
            || bundle.preset_count(source) != Some(usize::from(bank.size()))
        {
            return Err(format!(
                "Select a fixed bank with {} compatible entries.",
                bank.size()
            ));
        }
        for slot in Location::all(&[bank]) {
            let tone = bundle
                .tone(source, usize::from(slot.index()))
                .map_err(|error| error.detail())?;
            self.revise_with_mark(slot, &tone, library, mark)?;
        }
        Ok(())
    }

    /// Pair selected rows with successive locations in the destination bank.
    pub fn swap_group(
        &mut self,
        sources: &[Location],
        target: Location,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        let destinations = (target.index()..target.kind().size())
            .filter_map(|index| Location::new(target.kind(), index));
        let mut next = self.candidate();
        let result = swap_librarian_rows(sources, target, destinations, |source, destination| {
            if source.kind() != target.kind() || source.kind() == BankKind::AmpSetups {
                return Err(
                    "Only tones or FX setups of the same bank type can be swapped.".to_owned(),
                );
            }
            let first = next.tone(source, library)?;
            let second = next.tone(destination, library)?;
            let mut pair = next.candidate();
            pair.revise_with_mark(source, &second, library, true)?;
            pair.revise_with_mark(destination, &first, library, true)?;
            next.slots = pair.slots;
            Ok(())
        });
        self.replace_staged(next.slots);
        result
    }

    pub fn reorder_group(
        &mut self,
        sources: &[Location],
        target: Location,
        after: bool,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        let bank = target.kind();
        if bank == BankKind::AmpSetups || sources.iter().any(|source| source.kind() != bank) {
            return Err("Only tones or FX setups in the same bank can be reordered.".into());
        }
        let mut positions = std::collections::BTreeSet::new();
        let selected: Vec<_> = sources
            .iter()
            .map(|slot| slot.index())
            .filter(|index| positions.insert(*index))
            .collect();
        let boundary = target.index() + u16::from(after);
        let start = usize::from(boundary) - positions.range(..boundary).count();
        let mut order: Vec<_> = (0..bank.size())
            .filter(|position| !positions.contains(position))
            .collect();
        order.splice(start..start, selected);
        let mut next = self.candidate();
        for (destination, source) in (0..bank.size()).zip(order) {
            if source != destination {
                let tone =
                    self.tone(Location::new(bank, source).expect("bank position"), library)?;
                let slot = Location::new(bank, destination).expect("bank position");
                next.revise_with_mark(slot, &tone, library, true)?;
            }
        }
        self.replace_staged(next.slots);
        Ok(())
    }

    pub fn drop_tones(
        &mut self,
        tones: &[PodTone],
        target: Location,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        let mut next = self.candidate();
        for (tone, index) in tones.iter().zip(target.index()..target.kind().size()) {
            let slot = Location::new(target.kind(), index).expect("valid bank index");
            next.revise_with_mark(slot, tone, library, true)?;
        }
        self.replace_staged(next.slots);
        Ok(())
    }

    pub fn drop_banks(
        &mut self,
        source: &PodBundleLibrary,
        banks: &[usize],
        target: BankKind,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        let mut next = self.candidate();
        let targets = BankKind::ALL.into_iter().skip_while(|&bank| bank != target);
        for (&bank, target) in banks.iter().zip(targets) {
            next.stage_bank_rows(source, bank, target, library, true)?;
        }
        self.replace_staged(next.slots);
        Ok(())
    }

    /// The PODxt Live has one bank per patch type. The original validator
    /// permits a bank swap only when every patch type and bank size matches.
    pub fn drop_device_bank(&self, source: BankKind, target: BankKind) -> Result<(), String> {
        if source == target {
            Ok(())
        } else {
            Err("Device banks have different patch types or sizes and cannot be swapped.".into())
        }
    }

    pub fn swap(
        &mut self,
        from: Location,
        to: Location,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        if from == to {
            return Ok(());
        }
        let source = self.tone(from, library)?;
        let target = self.tone(to, library)?;
        let mut next = self.candidate();
        next.revise_with_mark(to, &source, library, false)?;
        next.revise_with_mark(from, &target, library, false)?;
        self.replace_staged(next.slots);
        Ok(())
    }

    pub fn rename(
        &mut self,
        slot: Location,
        name: &str,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<(), String> {
        if name.is_empty() {
            return Err("Enter a name for the tone.".into());
        }
        let mut tone = self.tone(slot, library)?;
        if tone.name() == name {
            return Ok(());
        }
        tone.rename(name).map_err(|error| error.detail())?;
        self.revise(slot, &tone, library)
    }

    pub fn enqueue(&mut self, selected: Option<Location>) -> Result<(), String> {
        self.enqueue_matching(|slot| selected.is_none_or(|selected| selected == slot))
    }

    pub fn modified_items(&self) -> impl Iterator<Item = (Location, &StagedTone)> {
        self.slots.modified_items(Location::all(&BankKind::ALL))
    }

    pub fn modified_slots(&self, selected: impl Fn(Location) -> bool) -> Vec<Location> {
        self.modified_items()
            .map(|(slot, _)| slot)
            .filter(|&slot| selected(slot))
            .collect()
    }

    pub fn enqueue_matching(&mut self, selected: impl Fn(Location) -> bool) -> Result<(), String> {
        if !self.queue.is_empty() {
            return Err("Finish or cancel the queued Sync first.".into());
        }
        self.queue = self.modified_slots(selected).into();
        if self.queue.is_empty() {
            return Err("No changes are staged for the requested slots.".into());
        }
        Ok(())
    }

    pub fn revert(&mut self, slot: Option<Location>) {
        if let Some(slot) = slot {
            self.discard_slot(slot);
        } else {
            self.replace_staged(BTreeMap::new());
        }
    }

    pub fn verified(&mut self, slot: Location) {
        if self.queue.front() == Some(&slot) {
            self.queue.pop_front();
            self.accept_stored(slot);
        }
    }

    pub fn cancel(&mut self) {
        self.queue.clear();
    }

    pub fn prepare_block(
        &self,
        library: &BTreeMap<u16, EditBuffer>,
    ) -> Result<Vec<PreparedStore>, String> {
        self.prepare_selected(library, &self.queue, |_| None)
    }

    /// Prepare the existing Sync block with either a Locker candidate or the
    /// edited session copy for each selected slot.
    pub fn prepare_selected<'a>(
        &self,
        library: &BTreeMap<u16, EditBuffer>,
        slots: impl IntoIterator<Item = &'a Location>,
        session_draft: impl Fn(Location) -> Option<&'a TonePayload>,
    ) -> Result<Vec<PreparedStore>, String> {
        let entries = slots
            .into_iter()
            .map(|&slot| {
                let baseline = library
                    .get(&slot.address())
                    .ok_or("The queued slot has no stored baseline.")?;
                let baseline = TonePayload::from_dump(baseline)?;
                let candidate = if let Some(tone) = self.slots.get(&slot.address()) {
                    if baseline != tone.original {
                        return Err(
                            "The slot baseline changed. Refresh and review the staged change."
                                .into(),
                        );
                    }
                    &tone.candidate
                } else {
                    session_draft(slot).ok_or("The queued slot is no longer modified.")?
                };
                Ok((slot, baseline, candidate.clone()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        if entries.is_empty() {
            return Err("Queue staged slots first.".into());
        }
        podxt::prepare_editor_block(entries)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct StagedTone {
    pub original: TonePayload,
    pub candidate: TonePayload,
    document: PodTone,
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
    let mut staged = LockerDrafts::default();
    for (index, (name, _, count)) in PODXT_BANKS.into_iter().enumerate() {
        if bundle.bank_name(index) != Some(name) || bundle.preset_count(index) != Some(count) {
            return Err(format!("Send bundle needs {count} entries in {name}."));
        }
        for slot in Location::all(&[BankKind::ALL[index]]) {
            let tone = bundle
                .tone(index, usize::from(slot.index()))
                .map_err(|error| error.detail())?;
            staged.revise_with_mark(slot, &tone, library, true)?;
        }
    }
    Ok(staged.slots)
}

pub fn changed_payload(
    file: &PodTone,
    slot: Location,
    original: &EditBuffer,
) -> Result<Option<StagedTone>, String> {
    let tone = validated_revision(file, slot, original)?;
    Ok((tone.candidate != tone.original).then_some(tone))
}

fn validated_revision(
    file: &PodTone,
    slot: Location,
    original: &EditBuffer,
) -> Result<StagedTone, String> {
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
    if slot.kind() == BankKind::AmpSetups && canonical[32 + 12] != changed[32 + 12] {
        return Err("The amp model must match the fixed amp setup slot.".into());
    }
    let mut target = *original.as_bytes();
    for (index, (old, new)) in canonical.into_iter().zip(changed).enumerate() {
        if old != new {
            target[index] = new;
        }
    }
    Ok(StagedTone {
        original,
        candidate: TonePayload::from_bytes(target)?,
        document: file.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use HistoryAction::*;

    #[test]
    fn locker_history_restores_grouped_changes_and_store_resets_history() {
        let slot_a = Location::new(BankKind::Tones, 0).unwrap();
        let slot_b = Location::new(BankKind::Tones, 1).unwrap();
        let original = PodTone::new_podxt_tone("Stored").unwrap();
        let image = TonePayload::from_bytes(original.to_podxt_payload().unwrap())
            .unwrap()
            .edit_dump();
        let library =
            BTreeMap::from([(slot_a.address(), image.clone()), (slot_b.address(), image)]);
        let a = PodTone::new_podxt_tone("Draft A").unwrap();
        let b = PodTone::new_podxt_tone("Draft B").unwrap();
        let mut locker = LockerDrafts::default();
        locker
            .drop_tones(&[a.clone(), b], slot_a, &library)
            .unwrap();
        assert_eq!(locker.modified_slots(|_| true), [slot_a, slot_b]);
        assert!(locker.restore(Undo));
        assert!(locker.slots.is_empty());
        assert!(locker.restore(Redo));
        locker.revise(slot_b, &a, &library).unwrap();
        assert!(locker.restore(RevertToOriginal));
        assert!(locker.slots.is_empty());
        assert!(locker.restore(Undo));
        locker.enqueue(None).unwrap();
        assert!(!locker.restore(Undo));
        locker.verified(slot_a);
        locker.cancel();
        assert!(!locker.can_restore(Undo));
        assert_eq!(locker.tone(slot_a, &library).unwrap().name(), "Draft A");
        assert_eq!(locker.tone(slot_b, &library).unwrap().name(), "Draft A");
        assert!(locker.restore(RevertToOriginal));
        assert_eq!(locker.tone(slot_b, &library).unwrap().name(), "Stored");
    }
}
