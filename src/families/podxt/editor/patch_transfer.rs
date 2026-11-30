use super::*;
use diagnostics::{CommandLog, PodxtClick, PodxtCommandInput};
use line6_devices::family::podxt::{Location, TonePayload};
use live_panel::PatchExchange;
use variax_workbench::podxt_patch_transfer::{self as transfer, Action, Change};
use variax_workbench::session_log::Disposition;

#[derive(Default)]
pub(super) struct TargetedTransfers {
    dialog: Option<Dialog>,
    setup_prompt: Option<(bool, transfer::SetupApplication, CommandLog)>,
    pending: Option<(Completion, CommandLog)>,
}

struct Dialog {
    action: Action,
    current: pod_preset::PodTone,
    current_slot: Option<Location>,
    device_tone: bool,
    slot: Location,
    name: String,
    ask_flash: bool,
    error: Option<String>,
    log: CommandLog,
}

enum Completion {
    Current {
        device: bool,
        tone: Box<pod_preset::PodTone>,
        payload: TonePayload,
    },
    Flash {
        slot: Location,
        attachment: detection::DeviceKey,
    },
}

impl TargetedTransfers {
    pub(super) fn pending(&self) -> bool {
        self.dialog.is_some() || self.setup_prompt.is_some() || self.pending.is_some()
    }
}

impl PodxtEditor {
    pub(super) fn apply_locker_setup(
        &mut self,
        ctx: &egui::Context,
        setup: pod_preset::PodTone,
        log: CommandLog,
    ) {
        if let Err(error) = transfer::buffer_admission() {
            log.finish(Disposition::Blocked);
            self.live.patch_error(error);
            return;
        }
        let result = (|| {
            if self.edit_buffer.pending()
                || self.targeted_transfers.pending()
                || !self.live.can_exchange_patch()
            {
                return Err("The PODxt Live is busy or unavailable.".into());
            }
            let device = self.stage_is_current();
            let current = if device {
                self.live.stage_tone()?.map(|(tone, _)| tone)
            } else {
                self.pod_selected
                    .and_then(|index| self.pod_library.tone(index))
                    .cloned()
            }
            .ok_or("Select a current tone first.")?;
            let plan = transfer::apply_librarian_setup(&current, setup, self.live.cached_packs())?;
            if plan.unavailable_models.is_empty() {
                self.queue_targeted_buffer(ctx, device, plan.tone, plan.payload, &log)
            } else {
                self.live.patch_prompt = true;
                self.targeted_transfers.setup_prompt = Some((device, plan, log.clone()));
                Ok(())
            }
        })();
        if let Err(error) = result {
            log.result(false);
            self.live.patch_error(error);
        }
    }

    fn targeted_transfer_menu_available(&self, action: Action) -> bool {
        match action {
            Action::Send | Action::SaveFx => {
                self.live.menu_device_ready() && !self.live.menu_busy()
            }
            Action::Get | Action::SaveAmp => self.live.patch_menu_available(),
        }
    }

    pub(super) fn patch_transfer_commands(&mut self, ui: &mut egui::Ui) {
        if !self.live.connected() {
            return;
        }
        for action in Action::ALL {
            let admission = match action {
                Action::Get => transfer::buffer_admission(),
                Action::SaveAmp => transfer::flash_admission(),
                Action::Send | Action::SaveFx => Ok(()),
            };
            let status = if let Err(reason) = &admission {
                MenuCommand::Unavailable(reason)
            } else if !self.targeted_transfer_menu_available(action)
                || !self.live.has_library_bank(action.bank())
                || self.edit_buffer.pending()
                || self.targeted_transfers.pending()
            {
                MenuCommand::Unavailable(
                    "Wait for the PODxt Live and its Tone Locker bank to be ready.",
                )
            } else if matches!(action, Action::Send | Action::SaveFx) {
                MenuCommand::AvailableWithHint(
                    "Stages the change in Tone Locker without writing to the PODxt Live.",
                )
            } else {
                MenuCommand::Available
            };
            if let Some(log) = status
                .show(ui, action.label())
                .podxt_command(action.command())
            {
                if self.live.wait_for_live_send() {
                    log.finish(Disposition::Blocked);
                } else if let Err(error) = self.open_patch_transfer(action, log.clone()) {
                    self.live.patch_error(error);
                    log.result(false);
                }
                ui.close();
            }
        }
    }

    fn open_patch_transfer(&mut self, action: Action, log: CommandLog) -> Result<(), String> {
        let device_tone = self.stage_is_current();
        let current = if device_tone {
            self.live.stage_tone()?.map(|(tone, _)| tone)
        } else {
            self.pod_selected
                .and_then(|index| self.pod_library.tone(index))
                .cloned()
        }
        .ok_or("Select a current tone first.")?;
        let current_slot = device_tone.then(|| self.live.playing_channel()).flatten();
        let slot = if action == Action::SaveAmp {
            let slot = transfer::amp_slot(&current)?;
            self.live.locker_cached_patch(slot)?;
            slot
        } else {
            Location::new(action.bank(), 0).expect("nonempty original bank")
        };
        self.live.patch_prompt = true;
        self.targeted_transfers.dialog = Some(Dialog {
            action,
            current,
            current_slot,
            device_tone,
            slot,
            name: String::new(),
            ask_flash: false,
            error: None,
            log,
        });
        Ok(())
    }

    pub(super) fn patch_transfer_prompt(&mut self, ctx: &egui::Context) {
        if let Some((device, plan, log)) = self.targeted_transfers.setup_prompt.take() {
            if !self.live.patch_prompt {
                log.finish(Disposition::Cancelled);
            } else if super::edit_buffer::model_packs_prompt(
                ctx,
                &plan.unavailable_models,
                &log,
                PodxtAction::LockerSetupModelPacksLink,
                PodxtAction::ContinueLockerSetupModels,
            ) {
                self.live.patch_prompt = false;
                if let Err(error) =
                    self.queue_targeted_buffer(ctx, device, plan.tone, plan.payload, &log)
                {
                    log.result(false);
                    self.live.patch_error(error);
                }
            } else {
                self.targeted_transfers.setup_prompt = Some((device, plan, log));
            }
            return;
        }
        let Some(mut dialog) = self.targeted_transfers.dialog.take() else {
            return;
        };
        if !self.live.patch_prompt {
            dialog.log.finish(Disposition::Cancelled);
            return;
        }
        let mut choice = None;
        let title = match (dialog.action, dialog.ask_flash) {
            (Action::Get, _) => "Get",
            (Action::Send, _) => "Send",
            (Action::SaveAmp, false) => "Overwrite?",
            (Action::SaveAmp, true) => "Write?",
            (Action::SaveFx, _) => "Save FX Setup",
        };
        egui::Modal::new(egui::Id::new("podxt-patch-transfer"))
            .show(ctx, |ui| {
                ui.heading(title);
                match (dialog.action, dialog.ask_flash) {
                    (Action::Get, _) => {
                        ui.label("Select the location to get patch data from.\nWarning: This will overwrite the current patch!");
                    }
                    (Action::Send, _) => {
                        ui.label("Select the location to send the current patch data to.\nWarning: This will overwrite the data stored there!");
                    }
                    (Action::SaveAmp, false) => {
                        let name = self.live.locker_cached_patch(dialog.slot)
                            .map(|tone| tone.name().to_owned()).unwrap_or_default();
                        ui.label(format!("Overwrite existing amp setup for '{name}' with the current settings?"));
                    }
                    (Action::SaveAmp, true) => {
                        ui.label("To become effective, the new setup must be written to flash. Would you like to write now?");
                    }
                    (Action::SaveFx, _) => {
                        ui.label("Please enter a name for the FX setup and select a location to save to:");
                        if ui.text_edit_singleline(&mut dialog.name).changed() {
                            // Record only the gesture, leaving setup names out of the session log.
                            dialog.log.child(PodxtAction::EditFxSetupName).record(Disposition::Applied);
                        }
                    }
                }
                if let Some(error) = &dialog.error {
                    ui.label(error);
                }
                if dialog.action != Action::SaveAmp {
                    self.patch_transfer_slots(ui, &mut dialog);
                }
                let (negative, negative_action, positive, positive_action) = match (dialog.action, dialog.ask_flash) {
                    (Action::SaveAmp, false) => ("No", PodxtAction::CancelPatchTransfer, "Yes", PodxtAction::ConfirmAmpOverwrite),
                    (Action::SaveAmp, true) => ("No", PodxtAction::DeclineAmpFlash, "Yes", PodxtAction::ConfirmAmpFlash),
                    _ => ("Cancel", PodxtAction::CancelPatchTransfer, "OK", PodxtAction::ConfirmPatchTransfer),
                };
                ui.horizontal(|ui| {
                    for (label, action) in [(negative, negative_action), (positive, positive_action)] {
                        if let Some(input) = diagnostics::click_input(&ui.button(label)) {
                            choice = Some(action);
                            dialog.log.child(action).with_input(input.into()).record(Disposition::Accepted);
                        }
                    }
                });
                if choice.is_none() {
                    let shortcut = ui.input_mut(|input| {
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                            Some(negative_action)
                        } else if input.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                            Some(positive_action)
                        } else {
                            None
                        }
                    });
                    if let Some(action) = shortcut {
                        choice = Some(action);
                        dialog.log.child(action).with_input(PodxtCommandInput::Keyboard).record(Disposition::Accepted);
                    }
                }
            });
        match choice {
            None => self.targeted_transfers.dialog = Some(dialog),
            Some(PodxtAction::ConfirmAmpOverwrite) => {
                dialog.ask_flash = true;
                self.targeted_transfers.dialog = Some(dialog);
            }
            Some(PodxtAction::CancelPatchTransfer) => {
                self.live.patch_prompt = false;
                dialog.log.finish(Disposition::Cancelled);
            }
            Some(action) => {
                self.live.patch_prompt = false;
                if let Err(error) = self.confirm_patch_transfer(
                    ctx,
                    &dialog,
                    action == PodxtAction::ConfirmAmpFlash,
                ) {
                    dialog.log.result(false);
                    if dialog.action == Action::SaveFx {
                        dialog.error = Some(error);
                        self.live.patch_prompt = true;
                        self.targeted_transfers.dialog = Some(dialog);
                    } else {
                        self.live.patch_error(error);
                    }
                }
            }
        }
    }

    fn patch_transfer_slots(&self, ui: &mut egui::Ui, dialog: &mut Dialog) {
        let label = |slot: Location| {
            let name = self
                .live
                .locker_cached_patch(slot)
                .map(|tone| tone.name().to_owned());
            let location = slot.slot_name();
            match name {
                Ok(name) => format!("{location} - {name}"),
                Err(_) => location,
            }
        };
        egui::ComboBox::from_id_salt("podxt-patch-transfer-slot")
            .selected_text(label(dialog.slot))
            .show_ui(ui, |ui| {
                for slot in Location::all(&[dialog.action.bank()]) {
                    let old = dialog.slot;
                    let response = ui.selectable_value(&mut dialog.slot, slot, label(slot));
                    if response.changed() {
                        let input = diagnostics::click_input(&response)
                            .map_or(PodxtCommandInput::Other, PodxtCommandInput::from);
                        dialog.log.operation.podxt_selection(
                            diagnostics::PodxtSelection::DeviceSlot {
                                old: Some(old),
                                new: Some(slot),
                            },
                            input,
                            Disposition::Applied,
                        );
                    }
                }
            });
    }

    fn confirm_patch_transfer(
        &mut self,
        ctx: &egui::Context,
        dialog: &Dialog,
        write: bool,
    ) -> Result<(), String> {
        if self.live.busy() || !self.targeted_transfer_menu_available(dialog.action) {
            return Err("The PODxt Live is busy or unavailable.".into());
        }
        if dialog.device_tone && dialog.current_slot != self.live.playing_channel() {
            return Err("The playing PODxt channel changed.".into());
        }
        let target = self.live.locker_cached_patch(dialog.slot)?;
        let change = transfer::plan(
            dialog.action,
            &dialog.current,
            dialog.current_slot,
            dialog.slot,
            &target,
            &dialog.name,
        )?;
        match change {
            Change::Unchanged => dialog.log.finish(Disposition::NoOp),
            Change::Current { tone, payload } => {
                transfer::buffer_admission()?;
                self.queue_targeted_buffer(ctx, dialog.device_tone, tone, payload, &dialog.log)?;
            }
            Change::Slot(candidate) => {
                self.live
                    .stage_locker_patch_marked(dialog.slot, &candidate)?;
                if write {
                    transfer::flash_admission()?;
                    let backup = self
                        .live
                        .locker_backup_directory()
                        .ok_or("Choose the verified PODxt library backup in Tone Locker.")?;
                    let payload = variax_workbench::podxt_edit_buffer::encode(&candidate)?;
                    let confirmed = transfer::prepare_flash(backup, dialog.slot, payload)?;
                    let attachment = self
                        .live
                        .patch_attachment()
                        .ok_or("The PODxt Live is unavailable.")?;
                    self.live
                        .start_patch(ctx, PatchExchange::AmpFlash(confirmed), &dialog.log)?;
                    self.targeted_transfers.pending = Some((
                        Completion::Flash {
                            slot: dialog.slot,
                            attachment,
                        },
                        dialog.log.clone(),
                    ));
                } else {
                    dialog.log.result(true);
                }
            }
        }
        Ok(())
    }

    fn queue_targeted_buffer(
        &mut self,
        ctx: &egui::Context,
        device: bool,
        tone: pod_preset::PodTone,
        payload: TonePayload,
        log: &CommandLog,
    ) -> Result<(), String> {
        self.live
            .start_patch(ctx, PatchExchange::TargetedSend(payload.clone()), log)?;
        self.targeted_transfers.pending = Some((
            Completion::Current {
                device,
                tone: Box::new(tone),
                payload,
            },
            log.clone(),
        ));
        Ok(())
    }

    pub(super) fn poll_patch_transfer(&mut self) {
        if self.targeted_transfers.pending.is_none() {
            return;
        }
        let Some((same_attachment, result)) = self.live.take_patch_result() else {
            return;
        };
        let (completion, log) = self
            .targeted_transfers
            .pending
            .take()
            .expect("pending transfer");
        if !same_attachment {
            log.finish(Disposition::Cancelled);
            return;
        }
        let result = match completion {
            Completion::Current {
                device,
                tone,
                payload,
            } => {
                self.live.patch_send_attempted();
                let applied = self.apply_patch_models(device, *tone, payload);
                result.map(|_| ()).and(applied)
            }
            Completion::Flash { slot, attachment } => result.and_then(|ack| {
                let payload = ack.ok_or("Missing Amp Setup store acknowledgement.")?;
                self.live.accept_locker_store(
                    &attachment,
                    line6_devices::family::podxt::StoredTone {
                        location: slot,
                        tone: payload.edit_dump(),
                    },
                );
                Ok(())
            }),
        };
        if let Err(error) = &result {
            self.live.patch_error(error.clone());
        }
        log.result(result.is_ok());
    }
}
