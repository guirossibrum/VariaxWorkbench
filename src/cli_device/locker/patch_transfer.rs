use super::*;
use crate::{
    podxt_edit_buffer,
    podxt_patch_transfer::{self as transfer, Action, Change},
};

#[cfg(all(
    not(test),
    feature = "usb",
    any(target_os = "linux", target_os = "macos")
))]
use crate::{
    cli_device::{
        native::Native,
        system_inventory,
        workflow::{Backend, Failure, locker::with_locker_unit},
    },
    hardware_gates,
};
use line6_devices::family::podxt::{ConfirmedStore, TonePayload};

pub(super) const HELP: &str = "  get-current-patch CHANNEL --yes --confirm [--unit ID]
  send-current-patch CHANNEL --confirm
  save-amp-setup --confirm --stage
  save-amp-setup --confirm --write --yes [--unit ID]
  save-fx-setup fx:N [NAME] --confirm
  apply-setup amp:N|fx:N --yes --confirm [--unit ID]
  ACTION --cancel                          Cancel a patch transfer or setup save

Targeted Get uses a cached Tone slot and sends the working buffer. Targeted
Send and FX Setup stage for Sync. Amp Setup chooses the current amp's slot.
Use backup DIRECTORY before an immediate Amp Setup write.
";

pub(super) fn action(command: &str) -> Option<Action> {
    Some(match command {
        "get-current-patch" => Action::Get,
        "send-current-patch" => Action::Send,
        "save-amp-setup" => Action::SaveAmp,
        "save-fx-setup" => Action::SaveFx,
        _ => return None,
    })
}

impl Locker {
    pub(super) fn apply_locker_setup(
        &mut self,
        args: &[String],
        current: impl FnOnce() -> Result<PodTone, String>,
        trace: &Operation,
    ) -> Result<Output, String> {
        let action = PodxtAction::ApplyLockerSetup;
        let [label, flags @ ..] = args else {
            return Err(HELP.into());
        };
        let unit = consent(flags)?;
        self.idle()?;
        let slot = self.slot(label)?;
        if slot.kind() == BankKind::Tones {
            return Err("Choose an Amp Setup or FX Setup slot.".into());
        }
        if let Err(error) = transfer::buffer_admission() {
            trace.podxt_command(action, INPUT, Disposition::Blocked);
            return Err(error);
        }
        trace.podxt_command(action, INPUT, Disposition::Accepted);
        let result = (|| {
            self.check_transfer_attachment()?;
            let plan = transfer::apply_librarian_setup(&current()?, self.tone(slot)?, None)?;
            let sent = self.transfer_buffer(&plan.payload, unit, trace);
            Ok(Output::ApplyPatch(plan.tone, sent))
        })();
        let disposition = match &result {
            Ok(Output::ApplyPatch(_, Ok(()))) => Disposition::Applied,
            _ => Disposition::Failed,
        };
        trace.podxt_command(action, INPUT, disposition);
        result
    }

    pub(super) fn patch_transfer(
        &mut self,
        action: Action,
        args: &[String],
        current: impl FnOnce() -> Result<PodTone, String>,
        trace: &Operation,
    ) -> Result<Output, String> {
        if args == ["--cancel"] {
            trace.podxt_command(
                PodxtAction::CancelPatchTransfer,
                INPUT,
                Disposition::Cancelled,
            );
            trace.podxt_command(action.command(), INPUT, Disposition::Cancelled);
            return Ok(Output::Text("Patch transfer cancelled.\n".into()));
        }
        trace.podxt_command(action.command(), INPUT, Disposition::Accepted);
        let result = self.transfer_confirmed(action, args, current, trace);
        let disposition = match &result {
            Ok(Output::ApplyPatch(_, Err(_))) | Err(_) => Disposition::Failed,
            _ => Disposition::Applied,
        };
        trace.podxt_command(action.command(), INPUT, disposition);
        result
    }

    fn transfer_confirmed(
        &mut self,
        action: Action,
        args: &[String],
        current: impl FnOnce() -> Result<PodTone, String>,
        trace: &Operation,
    ) -> Result<Output, String> {
        self.idle()?;
        let current = current()?;
        let mut unit = None;
        let mut write = false;
        let mut name = "";
        let slot = match (action, args) {
            (Action::Get, [label, flags @ ..]) => {
                unit = consent(flags)?;
                crate::families::podxt::parse_channel(label)?
            }
            (Action::Send, [label, confirm]) if confirm == "--confirm" => {
                crate::families::podxt::parse_channel(label)?
            }
            (Action::SaveAmp, [confirm, stage]) if confirm == "--confirm" && stage == "--stage" => {
                transfer::amp_slot(&current)?
            }
            (Action::SaveAmp, [confirm, flash, flags @ ..])
                if confirm == "--confirm" && flash == "--write" =>
            {
                // The leading --confirm corresponds to the overwrite prompt.
                // --write and --yes accept the separate Write? prompt.
                let [yes, tail @ ..] = flags else {
                    return Err("Supply --yes to confirm the Amp Setup flash write.".into());
                };
                if yes != "--yes" {
                    return Err("Supply --yes to confirm the Amp Setup flash write.".into());
                }
                unit = match tail {
                    [] => None,
                    [flag, id] if flag == "--unit" => Some(id.as_str()),
                    _ => return Err("Expected optional --unit ID after --yes.".into()),
                };
                write = true;
                transfer::amp_slot(&current)?
            }
            (Action::SaveFx, [label, confirm]) if confirm == "--confirm" => self.slot(label)?,
            (Action::SaveFx, [label, value, confirm]) if confirm == "--confirm" => {
                name = value;
                trace.podxt_command(PodxtAction::EditFxSetupName, INPUT, Disposition::Applied);
                self.slot(label)?
            }
            _ => return Err(HELP.into()),
        };
        if action == Action::SaveAmp {
            trace.podxt_command(
                PodxtAction::ConfirmAmpOverwrite,
                INPUT,
                Disposition::Applied,
            );
            let choice = if write {
                PodxtAction::ConfirmAmpFlash
            } else {
                PodxtAction::DeclineAmpFlash
            };
            trace.podxt_command(choice, INPUT, Disposition::Applied);
        } else {
            trace.podxt_command(
                PodxtAction::ConfirmPatchTransfer,
                INPUT,
                Disposition::Applied,
            );
        }

        let cached = self.tone(slot)?;
        match transfer::plan(action, &current, None, slot, &cached, name)? {
            Change::Current { tone, payload } => {
                transfer::buffer_admission()?;
                self.check_transfer_attachment()?;
                let result = self.transfer_buffer(&payload, unit, trace);
                Ok(Output::ApplyPatch(tone, result))
            }
            Change::Slot(candidate) => {
                self.staging
                    .revise_marked(slot, &candidate, &self.library)?;
                if write {
                    transfer::flash_admission()?;
                    self.check_transfer_attachment()?;
                    let backup = self
                        .backup
                        .as_deref()
                        .ok_or("Choose a verified PODxt library backup first.")?;
                    let payload = podxt_edit_buffer::encode(&candidate)?;
                    let confirmed = transfer::prepare_flash(backup, slot, payload)?;
                    let acknowledged = self.transfer_flash(confirmed, unit, trace)?;
                    self.library.insert(slot.address(), acknowledged);
                    self.staging.accept_stored(slot);
                    Ok(Output::Text(format!(
                        "{} acknowledged.\n",
                        slot.slot_name()
                    )))
                } else {
                    Ok(Output::Text(format!(
                        "{} staged for Sync.\n",
                        slot.slot_name()
                    )))
                }
            }
            Change::Unchanged => Ok(Output::Text(
                "The selected slot is already the current patch.\n".into(),
            )),
        }
    }

    fn check_transfer_attachment(&self) -> Result<(), String> {
        if let Some(blocker) = self.device_blocker() {
            return Err(blocker.into());
        }
        // The CLI may populate its image from an offline backup. A working
        // buffer send also requires a previously bound device attachment.
        #[cfg(all(
            not(test),
            feature = "usb",
            any(target_os = "linux", target_os = "macos")
        ))]
        if self.attachment.is_none() {
            return Err(
                "Read the PODxt Live slot to bind Tone Locker to its attachment first.".into(),
            );
        }
        Ok(())
    }

    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    fn transfer_buffer(
        &mut self,
        payload: &TonePayload,
        unit: Option<&str>,
        trace: &Operation,
    ) -> Result<(), String> {
        self.transfer_on(unit, trace, &transfer::BufferPolicy, |session| {
            transfer::send_buffer(session, payload, || Native.stopping())
        })
    }

    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    fn transfer_flash(
        &mut self,
        confirmed: ConfirmedStore,
        unit: Option<&str>,
        trace: &Operation,
    ) -> Result<EditBuffer, String> {
        use line6_devices::family::podxt::StoreControl;
        self.transfer_on(unit, trace, &hardware_gates::PodxtStorePolicy, |session| {
            let control = StoreControl::default();
            if Native.stopping() {
                control.cancel();
            }
            transfer::send_flash(session, confirmed, &control)
        })
    }

    #[cfg(all(
        not(test),
        feature = "usb",
        any(target_os = "linux", target_os = "macos")
    ))]
    fn transfer_on<T>(
        &mut self,
        unit: Option<&str>,
        trace: &Operation,
        policy: &dyn line6_devices::gate::GatePolicy,
        run: impl FnOnce(
            &mut line6_devices::session::Session<'_, &mut dyn line6_devices::session::Link>,
        ) -> Result<T, String>,
    ) -> Result<T, String> {
        hardware_gates::run_if_unlocked(hardware_gates::Gate::OsDiscovery, || {
            with_locker_unit(
                &mut self.attachment,
                unit,
                trace,
                system_inventory,
                &Native,
                |link| {
                    let mut log = trace.clone();
                    let mut session = line6_devices::session::Session::new(link, policy, &mut log);
                    session.log_packets = false;
                    run(&mut session).map_err(|error| Failure {
                        state: super::super::State::Incomplete,
                        detail: error,
                    })
                },
            )
            .map_err(|failure| self.device_failure(failure))
        })
    }

    #[cfg(any(
        test,
        not(all(feature = "usb", any(target_os = "linux", target_os = "macos")))
    ))]
    fn transfer_buffer(
        &mut self,
        _: &TonePayload,
        _: Option<&str>,
        _: &Operation,
    ) -> Result<(), String> {
        Err("PODxt patch transfer requires a supported USB route.".into())
    }

    #[cfg(any(
        test,
        not(all(feature = "usb", any(target_os = "linux", target_os = "macos")))
    ))]
    fn transfer_flash(
        &mut self,
        _: ConfirmedStore,
        _: Option<&str>,
        _: &Operation,
    ) -> Result<EditBuffer, String> {
        Err("PODxt patch transfer requires a supported USB route.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pod_preset::PodTone, session_log::Endpoint};

    #[test]
    fn confirmations_cancel_or_stage_without_a_device_connection() {
        let active = PodTone::new_podxt_tone("Active tone").unwrap();
        let slot = crate::families::podxt::parse_channel("32D").unwrap();
        let fx = Slot::new(BankKind::FxSetups, 63).unwrap();
        let amp = transfer::amp_slot(&active).unwrap();
        let payload = podxt_edit_buffer::encode(&active).unwrap();
        let mut locker = Locker::default();
        for location in [slot, fx, amp] {
            locker
                .library
                .insert(location.address(), payload.edit_dump());
        }
        let trace = Operation::begin(Endpoint::Podxt);
        let mut run = |args: &[&str]| {
            let args: Vec<_> = args.iter().map(|arg| (*arg).into()).collect();
            locker.command(&args, || Ok(active.clone()), &trace)
        };
        assert!(run(&["send-current-patch", "32D"]).is_err());
        assert!(run(&["save-fx-setup", "--cancel"]).is_ok());
        assert!(run(&["get-current-patch", "32D", "--yes", "--confirm"]).is_err());
        assert!(run(&["save-amp-setup", "--confirm", "--write"]).is_err());
        assert!(run(&["send-current-patch", "32D", "--confirm"]).is_ok());
        assert!(run(&["save-fx-setup", "fx:64", "New setup", "--confirm"]).is_ok());
        assert!(run(&["save-amp-setup", "--confirm", "--stage"]).is_ok());
        assert_eq!(locker.staging.slots.len(), 3);
        assert_eq!(locker.tone(slot).unwrap().name(), "Active tone");
        assert_eq!(locker.tone(fx).unwrap().name(), "New setup");
        assert_eq!(locker.tone(amp).unwrap().name(), "Active tone");

        assert!(
            locker
                .command(
                    &[
                        "save-amp-setup".into(),
                        "--confirm".into(),
                        "--write".into(),
                        "--yes".into()
                    ],
                    || Ok(active),
                    &trace
                )
                .is_err()
        );
        assert_eq!(locker.staging.slots.len(), 3);
    }
}
