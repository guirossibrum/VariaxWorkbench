use super::*;
use crate::{
    cli_device::{
        Bridge, State,
        workflow::{Backend, Failure, locker as workflow},
    },
    hardware_gates::{Gate, run_if_unlocked, run_podxt_store},
};

#[cfg(all(
    not(test),
    feature = "usb",
    any(target_os = "linux", target_os = "macos")
))]
use crate::cli_device::{native::Native, system_inventory};

impl Locker {
    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    pub(super) fn read_native(
        &mut self,
        slots: &[Slot],
        unit: Option<&str>,
        trace: &Operation,
    ) -> Result<String, String> {
        self.read_with(slots, unit, trace, system_inventory, &Native)
    }

    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    pub(super) fn store_native(
        &mut self,
        slot: Slot,
        unit: Option<&str>,
        trace: &Operation,
    ) -> Result<String, String> {
        self.store_with(slot, unit, trace, system_inventory, &Native)
    }

    pub(in crate::cli_device) fn read_with<B: Backend>(
        &mut self,
        slots: &[Slot],
        unit: Option<&str>,
        trace: &Operation,
        inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
        backend: &B,
    ) -> Result<String, String> {
        if self.stopped {
            return Err(STOPPED.into());
        }
        self.idle()?;
        let action = PodxtAction::ReadLibrary;
        trace.podxt_command(action, INPUT, Disposition::Accepted);
        let result = run_if_unlocked(Gate::FullBackupRead, || {
            run_if_unlocked(Gate::CurrentSettingsRead, || {
                workflow::with_locker_unit(
                    &mut self.attachment,
                    unit,
                    trace,
                    inventory,
                    backend,
                    |link| workflow::read_on(link, slots, || backend.stopping(), trace),
                )
                .map_err(|failure| self.device_failure(failure))
            })
        });
        trace.podxt_command(action, INPUT, outcome(&result));
        let tones = result?;
        self.library.extend(
            tones
                .into_iter()
                .map(|tone| (tone.location.address(), tone.tone)),
        );
        Ok(format!("Read {} device slots.\n", slots.len()))
    }

    // The native entry point checks both compile-time approval switches before
    // reaching this shared transaction. Tests exercise it with scripted links.
    pub(in crate::cli_device) fn store_with<B: Backend>(
        &mut self,
        slot: Slot,
        unit: Option<&str>,
        trace: &Operation,
        inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
        backend: &B,
    ) -> Result<String, String> {
        if self.stopped {
            return Err(STOPPED.into());
        }
        let action = PodxtAction::StoreSyncSlot;
        if self.staging.queue.front() != Some(&slot)
            || self.prepared.as_ref().map(|(slot, _)| *slot) != Some(slot)
        {
            trace.podxt_command(action, INPUT, Disposition::Blocked);
            return Err("Prepare the explicitly named next queued slot first.".into());
        }
        trace.podxt_command(action, INPUT, Disposition::Accepted);
        let result = run_podxt_store(|| {
            let (_, prepared) = self.prepared.take().expect("checked prepared slot");
            let phrase = prepared.confirmation();
            let confirmation = prepared.confirm(&phrase)?;
            workflow::with_locker_unit(
                &mut self.attachment,
                unit,
                trace,
                inventory,
                backend,
                |link| workflow::store_on(link, confirmation, || backend.stopping(), trace),
            )
            .map_err(|failure| {
                if failure.state == State::Cancelled {
                    trace.podxt_command(PodxtAction::CancelStore, INPUT, Disposition::Cancelled);
                }
                self.device_failure(failure)
            })
        });
        trace.podxt_command(action, INPUT, outcome(&result));
        match result {
            Ok(stored) => {
                self.library.insert(stored.location.address(), stored.tone);
                self.staging.verified(stored.location);
                if backend.stopping() && !self.staging.queue.is_empty() {
                    trace.podxt_command(PodxtAction::CancelSync, INPUT, Disposition::Cancelled);
                    self.end(Disposition::Cancelled);
                    return Ok(format!(
                        "{} verified byte for byte. Sync cancelled. Remaining edits are staged.\n",
                        slot.slot_name()
                    ));
                }
                if self.staging.queue.is_empty() {
                    self.end(Disposition::Applied);
                }
                Ok(format!(
                    "{} verified byte for byte. {} slots still queued.\n",
                    slot.slot_name(),
                    self.staging.queue.len()
                ))
            }
            Err(error) => {
                self.end(Disposition::Failed);
                Err(format!(
                    "Sync stopped. {error} {} unverified slots remain staged.",
                    self.staging.slots.len()
                ))
            }
        }
    }

    fn device_failure(&mut self, failure: Failure) -> String {
        if matches!(
            failure.state,
            State::SlotStateUnknown | State::CleanupFailed | State::Incomplete
        ) {
            self.stopped = true;
            format!("{} {STOPPED}", failure.detail)
        } else {
            failure.detail
        }
    }
}
