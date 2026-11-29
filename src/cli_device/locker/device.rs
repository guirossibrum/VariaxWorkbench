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
        slot: Option<Slot>,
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
        self.read_slots_with(slots, None, unit, trace, inventory, backend)
    }

    pub(in crate::cli_device) fn read_slots_with<B: Backend>(
        &mut self,
        slots: &[Slot],
        revert: Option<PodxtAction>,
        unit: Option<&str>,
        trace: &Operation,
        inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
        backend: &B,
    ) -> Result<String, String> {
        self.idle()?;
        let action = revert.unwrap_or(PodxtAction::ReadLibrary);
        trace.podxt_command(action, INPUT, Disposition::Accepted);
        let result = self
            .capture_slots(slots, unit, trace, inventory, backend)
            .and_then(|(tones, result)| {
                let count = tones.len();
                if revert.is_some() || result.is_ok() {
                    for tone in tones {
                        if revert.is_some() {
                            self.staging.revert(Some(tone.location));
                        }
                        self.library.insert(tone.location.address(), tone.tone);
                    }
                }
                result.map_err(|failure| self.device_failure(failure))?;
                Ok(format!("Read {count} device slots.\n"))
            });
        trace.podxt_command(action, INPUT, outcome(&result));
        result
    }

    fn capture_slots<B: Backend>(
        &mut self,
        slots: &[Slot],
        unit: Option<&str>,
        trace: &Operation,
        inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
        backend: &B,
    ) -> Result<
        (
            Vec<line6_devices::family::podxt::StoredTone>,
            Result<(), Failure>,
        ),
        String,
    > {
        if self.stopped {
            return Err(STOPPED.into());
        }
        run_if_unlocked(Gate::FullBackupRead, || {
            run_if_unlocked(Gate::CurrentSettingsRead, || {
                workflow::with_locker_unit(
                    &mut self.attachment,
                    unit,
                    trace,
                    inventory,
                    backend,
                    |link| Ok(workflow::read_on(link, slots, || backend.stopping(), trace)),
                )
                .map_err(|failure| self.device_failure(failure))
            })
        })
    }

    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    pub(super) fn revert_native(
        &mut self,
        slots: &[Slot],
        action: PodxtAction,
        unit: Option<&str>,
        trace: &Operation,
    ) -> Result<String, String> {
        self.read_slots_with(slots, Some(action), unit, trace, system_inventory, &Native)
    }

    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    pub(super) fn backup_native(
        &mut self,
        path: &Path,
        unit: Option<&str>,
        trace: &Operation,
    ) -> Result<String, String> {
        let slots: Vec<_> = Slot::all(&BankKind::ALL).collect();
        let (tones, result) = self.capture_slots(&slots, unit, trace, system_inventory, &Native)?;
        result.map_err(|failure| self.device_failure(failure))?;
        let library = tones
            .into_iter()
            .map(|tone| (tone.location.address(), tone.tone))
            .collect();
        LockerDrafts::default()
            .bundle(&library)?
            .save_copy(path)
            .map_err(|error| error.detail())?;
        Ok("Saved the PODxt Live backup bundle.\n".into())
    }

    // Native dispatch checks the owner switches. This entry point also accepts
    // scripted links so the block and release can be verified offline.
    pub(in crate::cli_device) fn store_with<B: Backend>(
        &mut self,
        slot: Option<Slot>,
        unit: Option<&str>,
        trace: &Operation,
        inventory: impl FnOnce() -> Result<Vec<Bridge>, String>,
        backend: &B,
    ) -> Result<String, String> {
        if self.stopped {
            return Err(STOPPED.into());
        }
        let action = PodxtAction::StoreSyncSlot;
        if self.prepared.is_none() || !self.matches_store_target(slot) {
            trace.podxt_command(action, INPUT, Disposition::Blocked);
            return Err("Prepare the queued block and confirm that same target.".into());
        }
        trace.podxt_command(action, INPUT, Disposition::Accepted);
        let result = run_podxt_store(|| {
            let prepared = self.prepared.take().expect("checked prepared block");
            workflow::with_locker_unit(
                &mut self.attachment,
                unit,
                trace,
                inventory,
                backend,
                |link| workflow::store_on(link, prepared, || backend.stopping(), trace),
            )
            .map_err(|failure| {
                if failure.state == State::Cancelled {
                    trace.podxt_command(PodxtAction::CancelSync, INPUT, Disposition::Cancelled);
                }
                self.device_failure(failure)
            })
        });
        trace.podxt_command(action, INPUT, outcome(&result));
        match result {
            Ok(entries) => {
                let count = entries.len();
                for stored in entries {
                    self.library.insert(stored.location.address(), stored.tone);
                    self.staging.verified(stored.location);
                }
                let complete = self.staging.queue.is_empty();
                self.end(if complete {
                    Disposition::Applied
                } else {
                    Disposition::Cancelled
                });
                Ok(format!(
                    "{count} slots acknowledged. {} slots still staged.\n",
                    self.staging.slots.len()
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
