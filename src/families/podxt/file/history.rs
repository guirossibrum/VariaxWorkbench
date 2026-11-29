//! History and Swap Buffer for applied offline PODxt tone edits.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use super::{PodControl, PodModelChange, PodTone, PodToneSettings, ToneError};

#[derive(Default)]
pub struct PodxtToneHistory {
    histories: BTreeMap<usize, ToneHistory>,
    clipboard: Option<SwapSettings>,
    pub swap_buffer: Option<Arc<SwapSettings>>,
    pub unknown: BTreeMap<usize, BTreeSet<u32>>,
}

#[derive(Default)]
struct ToneHistory {
    undo: Vec<Revision>,
    redo: Vec<Revision>,
}

struct Revision {
    bytes: Vec<u8>,
    unknown: BTreeSet<u32>,
    swap: Option<SwapTransition>,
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

impl ToneHistory {
    fn stack(&mut self, redo: bool) -> &mut Vec<Revision> {
        if redo { &mut self.redo } else { &mut self.undo }
    }

    fn push(&mut self, redo: bool, revision: Revision) {
        let stack = self.stack(redo);
        stack.push(revision);
        if stack.len() > 32 {
            stack.remove(0);
        }
    }
}

#[derive(Clone, Copy)]
pub enum PodxtSettingsBuffer {
    Clipboard,
    Swap,
}

impl PodxtToneHistory {
    pub fn clear_history(&mut self) {
        self.histories.clear();
        self.unknown.clear();
    }

    pub fn clear_tone_history(&mut self, index: usize) {
        self.histories.remove(&index);
        self.unknown.remove(&index);
    }

    pub fn can_history(&self, index: Option<usize>, redo: bool) -> bool {
        index
            .and_then(|index| self.histories.get(&index))
            .is_some_and(|history| !if redo { &history.redo } else { &history.undo }.is_empty())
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

    fn record_edit(
        &mut self,
        index: usize,
        prior: &PodTone,
        unknown: BTreeSet<u32>,
        swap: Option<SwapTransition>,
    ) {
        let revision = self.revision(index, prior, swap);
        self.unknown.insert(index, unknown);
        let history = self.histories.entry(index).or_default();
        history.push(false, revision);
        history.redo.clear();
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
        redo: bool,
        replace: impl FnOnce(Vec<u8>) -> Result<(), ToneError>,
    ) -> Result<bool, ToneError> {
        let Some(revision) = self
            .histories
            .get_mut(&index)
            .and_then(|history| history.stack(redo).last())
        else {
            return Ok(false);
        };
        replace(revision.bytes.clone())?;
        let revision = self
            .histories
            .entry(index)
            .or_default()
            .stack(redo)
            .pop()
            .unwrap();
        let inverse = self.revision(index, current, revision.swap.clone());
        if let Some(swap) = revision.swap {
            swap.restore(&mut self.swap_buffer, redo);
        }
        self.unknown.insert(index, revision.unknown);
        self.histories
            .entry(index)
            .or_default()
            .push(!redo, inverse);
        Ok(true)
    }
}
