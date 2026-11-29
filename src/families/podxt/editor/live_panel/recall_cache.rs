use super::*;
use detection::FreshSavedSlot;
#[cfg(any(test, target_os = "linux", target_os = "macos"))]
use detection::SavedSlotRefresh;
use std::collections::BTreeMap;

/// A detached observer is only used by the scripted legacy-route fixtures.
#[cfg(test)]
pub(super) struct Observer {
    pub(super) listener: Arc<detection::SaveListener>,
    pub(super) ingress: Arc<detection::PodxtSaveIngress>,
}

#[cfg(test)]
impl Observer {
    pub(super) fn begin_bank(
        &self,
        ingress: &Arc<detection::PodxtSaveIngress>,
    ) -> Option<BankRead> {
        if !Arc::ptr_eq(ingress, &self.ingress) {
            return None;
        }
        BankRead::begin(ingress, &self.listener)
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
pub(super) struct BankRead {
    ingress: Arc<detection::PodxtSaveIngress>,
    slots: Vec<(Location, SavedSlotRefresh)>,
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
impl BankRead {
    pub(super) fn begin(
        ingress: &Arc<detection::PodxtSaveIngress>,
        listener: &detection::SaveListener,
    ) -> Option<Self> {
        let slots = Location::all(&[BankKind::Tones])
            .map(|slot| {
                listener
                    .begin_saved_slot_refresh(slot)
                    .map(|proof| (slot, proof))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            ingress: Arc::clone(ingress),
            slots,
        })
    }

    /// Bind a complete addressed download while the same stream is covered.
    pub(super) fn finish(self, snapshot: &Snapshot) -> Option<Arc<Bank>> {
        snapshot.complete_tone_bank()?;
        let completed_at = self.ingress.revision();
        let slots = self
            .slots
            .into_iter()
            .map(|(location, refresh)| {
                let tone = snapshot.library.get(&location.address())?.clone();
                let stored = podxt::StoredTone { location, tone };
                self.ingress
                    .reconcile_saved_slot(refresh, stored)
                    .map(|proof| (location.address(), proof))
            })
            .collect::<Option<_>>()?;
        (self.ingress.revision() == completed_at).then(|| {
            Arc::new(Bank {
                ingress: self.ingress,
                completed_at,
                slots,
                unusable: AtomicBool::new(false),
            })
        })
    }
}

pub(super) struct Bank {
    completed_at: u64,
    ingress: Arc<detection::PodxtSaveIngress>,
    slots: BTreeMap<u16, FreshSavedSlot>,
    unusable: AtomicBool,
}

impl std::fmt::Debug for Bank {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bank")
            .field("completed_at", &self.completed_at)
            .finish_non_exhaustive()
    }
}

impl Bank {
    pub(super) fn slot(&self, slot: Location) -> Option<&podxt::StoredTone> {
        if self.unusable.load(Ordering::Acquire) {
            return None;
        }
        self.ingress
            .fresh_saved_slot(slot, self.slots.get(&slot.address())?)
    }

    pub(super) fn candidate(
        self: &Arc<Self>,
        ingress: &Arc<detection::PodxtSaveIngress>,
        snapshot: &Snapshot,
        target: Location,
    ) -> Option<Arc<Self>> {
        snapshot.complete_tone_bank()?;
        let source = snapshot.channel?;
        let playing = snapshot.tone.as_ref()?;
        if !self
            .slot(source)
            .is_some_and(|stored| podxt::same_recall_source(playing, &stored.tone))
        {
            return None;
        }
        (Arc::ptr_eq(ingress, &self.ingress)
            && [source, target].into_iter().all(|slot| {
                self.slot(slot).is_some_and(|stored| {
                    snapshot.library.get(&slot.address()) == Some(&stored.tone)
                })
            }))
        .then(|| Arc::clone(self))
    }

    pub(super) fn needs_verification(&self) -> bool {
        self.unusable.load(Ordering::Acquire) || self.ingress.revision() != self.completed_at
    }

    pub(super) fn observes_pair(&self, source: Location, target: Location) -> bool {
        let revision = self.ingress.revision();
        self.slot(source).is_some()
            && self.slot(target).is_some()
            && self.ingress.revision() == revision
    }

    pub(super) fn invalidate(&self) {
        self.unusable.store(true, Ordering::Release);
    }
}
