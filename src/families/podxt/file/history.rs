//! History and Swap Buffer for applied offline PODxt tone edits.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use crate::{History, HistoryAction};

use super::{
    Library, PodBundleLibrary, PodControl, PodModelChange, PodTone, PodToneSettings, ToneError,
    podxt_bundle_tones,
};

#[derive(Default)]
pub struct PodxtToneHistory {
    histories: BTreeMap<usize, History<Revision>>,
    bundle: Option<PodxtBundleHistory>,
    clipboard: Option<SwapSettings>,
    gesture: Option<usize>,
    pub swap_buffer: Option<Arc<SwapSettings>>,
    pub unknown: BTreeMap<usize, BTreeSet<u32>>,
}

#[derive(Clone)]
struct Revision {
    bytes: Vec<u8>,
    unknown: BTreeSet<u32>,
    swap: Option<SwapTransition>,
}

impl Revision {
    fn same_tone(&self, other: &Self) -> bool {
        self.bytes == other.bytes && self.unknown == other.unknown
    }
}

#[derive(Clone)]
struct SwapTransition {
    before: Arc<SwapSettings>,
    after: Arc<SwapSettings>,
}

impl SwapTransition {
    fn restore(&self, buffer: &mut Option<Arc<SwapSettings>>, redo: bool) {
        let (expected, restore) = if redo {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        // A newer swap at another position owns the shared buffer.
        if buffer
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, expected))
        {
            *buffer = Some(Arc::clone(restore));
        }
    }
}

#[derive(PartialEq, Eq)]
pub struct SwapSettings {
    settings: PodToneSettings,
    unknown: BTreeSet<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PodxtSwap {
    Captured,
    Exchanged,
    NoChange,
}

#[derive(Clone, Copy)]
pub enum PodxtSettingsBuffer {
    Clipboard,
    Swap,
}

impl PodxtToneHistory {
    pub fn open_bundle(&mut self, bundle: Option<&PodBundleLibrary>) {
        self.clear_tones();
        self.bundle = bundle.map(PodxtBundleHistory::new);
    }

    fn clear_tones(&mut self) {
        self.histories.clear();
        self.gesture = None;
        self.unknown.clear();
    }

    pub fn clear_history(&mut self) {
        self.clear_tones();
        if let Some(bundle) = &mut self.bundle {
            bundle.0.clear_steps();
        }
    }

    pub fn can_restore_bundle(&self, bundle: &PodBundleLibrary, action: HistoryAction) -> bool {
        self.bundle
            .as_ref()
            .is_some_and(|history| history.can_restore(bundle, action))
    }

    pub fn restore_bundle(
        &mut self,
        library: &mut Library,
        bundle: &mut PodBundleLibrary,
        action: HistoryAction,
    ) -> Result<bool, ToneError> {
        let Some(mut history) = self.bundle.clone() else {
            return Ok(false);
        };
        if !history.can_restore(bundle, action) {
            return Ok(false);
        }
        let mut restored = bundle.clone();
        if !history.restore(&mut restored, action)? {
            return Ok(false);
        }
        let mut restored_tones = podxt_bundle_tones(&restored)?;
        let saved_bundle = PodBundleLibrary::parse(restored.saved.clone())?;
        for (index, entry) in restored_tones.tones.iter_mut().enumerate() {
            if let Some((bank, slot)) = restored.entry_location(index)
                && let Ok(saved) = saved_bundle.tone(bank, slot)
            {
                entry.saved = saved.into_bytes();
                entry.clean = None;
            }
        }
        self.clear_tones();
        self.bundle = Some(history);
        *library = restored_tones;
        *bundle = restored;
        Ok(true)
    }

    pub fn clear_tone_history(&mut self, index: usize) {
        if self.gesture == Some(index) {
            self.gesture = None;
        }
        self.histories.remove(&index);
        self.unknown.remove(&index);
    }

    pub fn begin_gesture(&mut self, index: usize, tone: &PodTone) {
        let current = self.revision(index, tone, None);
        self.gesture = Some(index);
        self.histories
            .entry(index)
            .or_insert_with(|| History::new(current.clone()))
            .begin_gesture(&current);
    }

    pub fn end_gesture(&mut self, tone: impl FnOnce(usize) -> Option<PodTone>) {
        if let Some(index) = self.gesture.take()
            && let Some(tone) = tone(index)
        {
            let current = self.revision(index, &tone, None);
            if let Some(history) = self.histories.get_mut(&index) {
                history.end_gesture(&current, Revision::same_tone);
            }
        }
    }

    pub fn can_step(&self, index: usize, tone: &PodTone, action: HistoryAction) -> bool {
        self.histories.get(&index).is_some_and(|history| {
            history
                .target(
                    action,
                    &self.revision(index, tone, None),
                    Revision::same_tone,
                )
                .is_some()
        })
    }

    pub fn edit(
        &mut self,
        index: usize,
        tone: &PodTone,
        packs: u8,
        edit: impl FnOnce(&mut PodTone) -> Result<PodModelChange, ToneError>,
        replace: impl FnOnce(Vec<u8>) -> Result<(), ToneError>,
    ) -> Result<bool, ToneError> {
        let mut candidate = tone.clone();
        let change = edit(&mut candidate)?;
        let prior_unknown = self.unknown.get(&index).cloned().unwrap_or_default();
        let old_controls = tone.table_controls(packs);
        let new_controls = candidate.table_controls(packs);
        let bits_for = |controls: &[PodControl<'_>], selector| {
            controls
                .iter()
                .find(|control| control.parameter.selector == Some(selector))
                .and_then(|control| control.bits)
        };
        let mut unknown = prior_unknown.clone();
        unknown.retain(|selector| {
            !change.affected.contains(selector)
                && bits_for(&old_controls, *selector) == bits_for(&new_controls, *selector)
        });
        unknown.extend(change.default_unknown);
        unknown.extend(
            change
                .preserved
                .into_iter()
                .filter_map(|(before, after)| prior_unknown.contains(&before).then_some(after)),
        );
        if candidate.as_bytes() == tone.as_bytes() && unknown == prior_unknown {
            return Ok(false);
        }
        replace(candidate.into_bytes())?;
        self.record_edit(index, tone, unknown, None);
        Ok(true)
    }

    pub fn record_replacement(&mut self, index: usize, before: &PodTone) {
        self.record_edit(index, before, BTreeSet::new(), None);
    }

    fn record_edit(
        &mut self,
        index: usize,
        prior: &PodTone,
        unknown: BTreeSet<u32>,
        swap: Option<SwapTransition>,
    ) {
        if let Some(bundle) = &mut self.bundle {
            bundle.0.clear_redo();
        }
        let revision = self.revision(index, prior, swap);
        self.unknown.insert(index, unknown);
        self.histories
            .entry(index)
            .or_insert_with(|| {
                History::new(Revision {
                    swap: None,
                    ..revision.clone()
                })
            })
            .record(revision);
    }

    fn revision(&self, index: usize, tone: &PodTone, swap: Option<SwapTransition>) -> Revision {
        Revision {
            bytes: tone.as_bytes().to_vec(),
            unknown: self.unknown.get(&index).cloned().unwrap_or_default(),
            swap,
        }
    }

    pub fn copy_settings(&mut self, index: usize, tone: &PodTone, buffer: PodxtSettingsBuffer) {
        let settings = SwapSettings {
            settings: tone.settings(),
            unknown: self.unknown.get(&index).cloned().unwrap_or_default(),
        };
        match buffer {
            PodxtSettingsBuffer::Clipboard => self.clipboard = Some(settings),
            PodxtSettingsBuffer::Swap => self.swap_buffer = Some(Arc::new(settings)),
        }
    }

    pub fn paste_settings(
        &mut self,
        index: usize,
        tone: &PodTone,
        buffer: PodxtSettingsBuffer,
        replace: impl FnOnce(Vec<u8>) -> Result<(), ToneError>,
    ) -> Result<bool, ToneError> {
        let source = match buffer {
            PodxtSettingsBuffer::Clipboard => self.clipboard.as_ref(),
            PodxtSettingsBuffer::Swap => self.swap_buffer.as_deref(),
        };
        let Some(source) = source else {
            return Ok(false);
        };
        let candidate = tone.with_settings(&source.settings)?;
        let unknown = source.unknown.clone();
        if candidate.as_bytes() == tone.as_bytes()
            && self
                .unknown
                .get(&index)
                .map_or_else(|| unknown.is_empty(), |prior| *prior == unknown)
        {
            return Ok(false);
        }
        replace(candidate.into_bytes())?;
        self.record_edit(index, tone, unknown, None);
        Ok(true)
    }

    pub fn swap(
        &mut self,
        index: usize,
        tone: &PodTone,
        replace: impl FnOnce(Vec<u8>) -> Result<(), ToneError>,
    ) -> Result<PodxtSwap, ToneError> {
        let outgoing = SwapSettings {
            settings: tone.settings(),
            unknown: self.unknown.get(&index).cloned().unwrap_or_default(),
        };
        let Some(incoming) = &self.swap_buffer else {
            self.swap_buffer = Some(Arc::new(outgoing));
            return Ok(PodxtSwap::Captured);
        };
        if incoming.as_ref() == &outgoing {
            return Ok(PodxtSwap::NoChange);
        }
        let candidate = tone.with_settings(&incoming.settings)?;
        let unknown = incoming.unknown.clone();
        let outgoing = Arc::new(outgoing);
        let transition = SwapTransition {
            before: Arc::clone(incoming),
            after: Arc::clone(&outgoing),
        };
        replace(candidate.into_bytes())?;
        self.record_edit(index, tone, unknown, Some(transition));
        self.swap_buffer = Some(outgoing);
        Ok(PodxtSwap::Exchanged)
    }

    pub fn step(
        &mut self,
        index: usize,
        current: &PodTone,
        action: HistoryAction,
        replace: impl FnOnce(Vec<u8>) -> Result<(), ToneError>,
    ) -> Result<bool, ToneError> {
        let mut current = self.revision(index, current, None);
        let Some(history) = self.histories.get_mut(&index) else {
            return Ok(false);
        };
        let Some(target) = history.target(action, &current, Revision::same_tone) else {
            return Ok(false);
        };
        replace(target.bytes.clone())?;
        current.swap = target.swap.clone();
        history.apply(action, &mut current, Revision::same_tone);
        if let Some(swap) = current.swap {
            swap.restore(&mut self.swap_buffer, action == HistoryAction::Redo);
        }
        self.unknown.insert(index, current.unknown);
        Ok(true)
    }
}

/// Snapshots for the whole collection in a Tone Locker library browser.
#[derive(Clone)]
pub struct PodxtBundleHistory(History<Arc<[u8]>>);

impl PodxtBundleHistory {
    pub fn new(library: &PodBundleLibrary) -> Self {
        Self(History::new(Arc::from(library.as_bytes())))
    }

    pub fn record(&mut self, before: Arc<[u8]>, library: &PodBundleLibrary) {
        if before.as_ref() != library.as_bytes() {
            self.0.record(before);
        }
    }

    pub fn can_restore(&self, library: &PodBundleLibrary, action: HistoryAction) -> bool {
        match action {
            HistoryAction::Undo => self.0.has_undo_step(),
            HistoryAction::Redo => self.0.has_redo_step(),
            HistoryAction::RevertToOriginal => self.0.original().as_ref() != library.as_bytes(),
        }
    }

    pub fn restore(
        &mut self,
        library: &mut PodBundleLibrary,
        action: HistoryAction,
    ) -> Result<bool, ToneError> {
        let mut current = Arc::from(library.as_bytes());
        let Some(target) = self.0.target(action, &current, PartialEq::eq) else {
            return Ok(false);
        };
        let mut restored = PodBundleLibrary::parse(target.to_vec())?;
        restored.saved.clone_from(&library.saved);
        self.0.apply(action, &mut current, PartialEq::eq);
        *library = restored;
        Ok(true)
    }
}
