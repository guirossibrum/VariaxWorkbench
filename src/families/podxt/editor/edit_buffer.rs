use super::*;
use diagnostics::{CommandLog, PodxtClick};
use line6_devices::family::podxt::TonePayload;
use live_panel::PatchExchange;
use variax_workbench::podxt_edit_buffer::{self as patch, Command, SwapBuffer};

#[derive(Default)]
pub(super) struct EditorTransfers {
    swap: SwapBuffer,
    pending: Option<Pending>,
}

impl EditorTransfers {
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }
}

enum AfterSend {
    Report,
    InitialRefresh,
    Locker(Box<stage::StageDocument>, CommandLog),
    LockerBundle,
    Select(Option<pod_preset::PodTone>),
    ApplyModels {
        device_tone: bool,
        tone: Box<pod_preset::PodTone>,
        payload: TonePayload,
    },
}

enum Pending {
    Reading {
        current: pod_preset::PodTone,
        ask_save: bool,
        log: CommandLog,
    },
    AskSave {
        incoming: pod_preset::PodTone,
        outgoing: Box<pod_preset::PodTone>,
        unavailable_models: Vec<&'static str>,
        ask_save: bool,
        log: CommandLog,
    },
    Sending {
        after: AfterSend,
        log: CommandLog,
    },
}

impl PodxtEditor {
    pub(super) fn send_file_after_cancelled_refresh(
        &mut self,
        ctx: &egui::Context,
        input: Option<diagnostics::PodxtCommandInput>,
    ) {
        let log = CommandLog::begin(ctx, PodxtAction::SendEditBuffer)
            .with_input(input.unwrap_or(diagnostics::PodxtCommandInput::Other));
        let result = self
            .pod_selected
            .and_then(|index| self.pod_library.tone(index))
            .cloned()
            .ok_or_else(|| "Select a tone first.".to_string())
            .and_then(|tone| patch::encode(&tone))
            .and_then(|payload| {
                self.live
                    .start_patch(ctx, PatchExchange::Send(payload), &log)
            });
        match result {
            Ok(()) => {
                self.edit_buffer.pending = Some(Pending::Sending {
                    after: AfterSend::InitialRefresh,
                    log,
                })
            }
            Err(error) => {
                log.result(false);
                self.initial_refresh_sent(Err(error), ctx);
            }
        }
    }
    pub(super) fn edit_buffer_menu(&mut self, ui: &mut egui::Ui) {
        if !self.live.connected() {
            return;
        }
        let popup = ui.menu_button("Edit Buffer", |ui| {
            for command in Command::ALL {
                let sends = command.sends(&self.edit_buffer.swap);
                let status = if matches!(command, Command::Swap(patch::SwapAction::Paste)) && !sends
                {
                    MenuCommand::Unavailable(EMPTY_SWAP_BUFFER)
                } else if sends && let Err(reason) = patch::send_admission() {
                    MenuCommand::Unavailable(reason)
                } else if !self.live.patch_menu_available() || self.edit_buffer.pending() {
                    MenuCommand::Unavailable("Wait for the PODxt Live to be ready.")
                } else {
                    MenuCommand::Available
                };
                let response = status.show(ui, command.label());
                if let Some(log) = response.podxt_command(command.action()) {
                    if self.live.wait_for_live_send() {
                        log.finish(Disposition::Blocked);
                    } else if let Err(error) = self.begin_edit_buffer(command, ui.ctx(), &log) {
                        self.edit_buffer_error(error);
                        log.finish(Disposition::Failed);
                    }
                    ui.close();
                }
            }
        });
        diagnostics::popup_open(&popup, PodxtAction::EditBufferMenu);
    }

    fn edit_buffer_error(&mut self, error: String) {
        if self.stage_is_current() {
            self.live.patch_error(error);
        } else {
            self.pod_message = error;
        }
    }

    fn begin_edit_buffer(
        &mut self,
        command: Command,
        ctx: &egui::Context,
        log: &CommandLog,
    ) -> Result<(), String> {
        let device_tone = self.stage_is_current();
        let current = if device_tone {
            self.live.stage_tone()?.map(|(tone, _)| tone)
        } else {
            self.pod_selected
                .and_then(|index| self.pod_library.tone(index))
                .cloned()
        }
        .ok_or("Select a tone first.")?;
        current
            .require_live_target()
            .map_err(|error| error.detail())?;
        if command.sends(&self.edit_buffer.swap) {
            patch::send_admission()?;
        }
        log.record(Disposition::Accepted);
        match command {
            Command::Get => {
                self.live.start_patch(ctx, PatchExchange::Read, log)?;
                self.edit_buffer.pending = Some(Pending::Reading {
                    current,
                    ask_save: !device_tone && self.pod_dirty(),
                    log: log.clone(),
                });
            }
            Command::Send => self.send_patch(ctx, &current, log.clone())?,
            Command::Swap(action) => {
                if let Some(replacement) = self.edit_buffer.swap.apply(action, &current)? {
                    let payload = patch::encode(&replacement)?;
                    if let Err(error) =
                        self.live
                            .start_patch(ctx, PatchExchange::Send(payload.clone()), log)
                    {
                        self.apply_patch_models(device_tone, replacement, payload)?;
                        return Err(error);
                    }
                    self.edit_buffer.pending = Some(Pending::Sending {
                        after: AfterSend::ApplyModels {
                            device_tone,
                            tone: Box::new(replacement),
                            payload,
                        },
                        log: log.clone(),
                    });
                } else {
                    log.finish(if action == patch::SwapAction::Paste {
                        Disposition::NoOp
                    } else {
                        Disposition::Applied
                    });
                }
            }
        }
        Ok(())
    }

    pub(super) fn apply_patch_models(
        &mut self,
        device_tone: bool,
        replacement: pod_preset::PodTone,
        payload: TonePayload,
    ) -> Result<(), String> {
        if device_tone {
            self.live.apply_patch_models(replacement, payload);
        } else {
            let index = self.pod_selected.ok_or("Select a tone first.")?;
            let prior = self.pod_library.tone(index).cloned();
            pod_preset::replace_podxt_draft_tone(
                &mut self.pod_library,
                &mut self.pod_bundle,
                index,
                replacement.into_bytes(),
            )
            .map_err(|error| error.detail())?;
            self.pod_library.mark_models_applied(index);
            self.pod_tone_replaced(index, prior.as_ref());
        }
        Ok(())
    }

    fn send_patch(
        &mut self,
        ctx: &egui::Context,
        tone: &pod_preset::PodTone,
        log: CommandLog,
    ) -> Result<(), String> {
        self.live
            .start_patch(ctx, PatchExchange::Send(patch::encode(tone)?), &log)?;
        self.edit_buffer.pending = Some(Pending::Sending {
            after: AfterSend::Report,
            log,
        });
        Ok(())
    }

    pub(super) fn send_locker_document(
        &mut self,
        ctx: &egui::Context,
        document: stage::StageDocument,
        payload: TonePayload,
        log: CommandLog,
    ) -> Result<(), String> {
        if self.edit_buffer.pending() || self.targeted_transfers.pending() {
            return Err("The PODxt Live is busy or unavailable.".into());
        }
        let audition = log
            .child(PodxtAction::AuditionConnectedLockerTone)
            .with_input(log.input.unwrap_or(diagnostics::PodxtCommandInput::Other));
        if let Err(error) = self
            .live
            .start_patch(ctx, PatchExchange::Send(payload), &audition)
        {
            audition.result(false);
            return Err(error);
        }
        self.edit_buffer.pending = Some(Pending::Sending {
            after: AfterSend::Locker(Box::new(document), log),
            log: audition,
        });
        Ok(())
    }

    pub(super) fn send_locker_bundle_audition(
        &mut self,
        ctx: &egui::Context,
        payload: TonePayload,
        log: CommandLog,
    ) {
        match self
            .live
            .start_patch(ctx, PatchExchange::Send(payload), &log)
        {
            Ok(()) => {
                self.edit_buffer.pending = Some(Pending::Sending {
                    after: AfterSend::LockerBundle,
                    log,
                })
            }
            Err(error) => {
                log.result(false);
                self.live.finish_bundle_audition(Err(error));
            }
        }
    }

    fn finish_get(
        &mut self,
        ctx: &egui::Context,
        incoming: pod_preset::PodTone,
        outgoing: &pod_preset::PodTone,
        accepted: bool,
        log: CommandLog,
    ) -> Result<(), String> {
        let payload = patch::get_followup(&incoming, Some(outgoing), accepted)?;
        self.live
            .start_patch(ctx, PatchExchange::Send(payload), &log)?;
        self.edit_buffer.pending = Some(Pending::Sending {
            after: AfterSend::Select(accepted.then_some(incoming)),
            log,
        });
        Ok(())
    }

    pub(super) fn poll_edit_buffer(&mut self, ctx: &egui::Context) {
        let Some((same_attachment, result)) = self.live.take_patch_result() else {
            return;
        };
        let Some(pending) = self.edit_buffer.pending.take() else {
            return;
        };
        if !same_attachment {
            if matches!(
                &pending,
                Pending::Sending {
                    after: AfterSend::InitialRefresh,
                    ..
                }
            ) {
                self.initial_refresh_sent(Err("Device verification was lost.".into()), ctx);
            }
            match pending {
                Pending::Reading { log, .. }
                | Pending::AskSave { log, .. }
                | Pending::Sending { log, .. } => log.finish(Disposition::Cancelled),
            }
            return;
        }
        match pending {
            Pending::Reading {
                current,
                ask_save,
                log,
            } => {
                let result = result
                    .and_then(|payload| payload.ok_or("Missing PODxt edit-buffer reply.".into()))
                    .and_then(|payload| {
                        let (incoming, unavailable_models) =
                            patch::decode_get(&payload, self.live.cached_packs())?;
                        if ask_save || !unavailable_models.is_empty() {
                            if !unavailable_models.is_empty() {
                                log.child(PodxtAction::ReportGetEditBufferModels)
                                    .finish(Disposition::Applied);
                            }
                            self.live.patch_prompt = true;
                            self.edit_buffer.pending = Some(Pending::AskSave {
                                incoming,
                                outgoing: Box::new(current),
                                unavailable_models,
                                ask_save,
                                log: log.clone(),
                            });
                        } else {
                            self.finish_get(ctx, incoming, &current, true, log.clone())?;
                        }
                        Ok(())
                    });
                if let Err(error) = result {
                    self.edit_buffer_error(error);
                    log.result(false);
                }
            }
            Pending::Sending { after, log } => {
                self.live.patch_send_attempted();
                if matches!(after, AfterSend::InitialRefresh) {
                    log.result(result.is_ok());
                    self.initial_refresh_sent(result.map(|_| ()), ctx);
                    return;
                }
                if matches!(after, AfterSend::LockerBundle) {
                    log.result(result.is_ok());
                    self.live.finish_bundle_audition(result.map(|_| ()));
                    return;
                }
                let cancelled = matches!(after, AfterSend::Select(None));
                // The original updates the controls after returning from the
                // send. An I/O failure still leaves the chosen tone in memory.
                let adopted = match after {
                    AfterSend::Locker(document, request) => {
                        self.adopt_stage_document(*document);
                        request.result(result.is_ok());
                        Ok(())
                    }
                    AfterSend::Select(Some(tone)) => self.adopt_edit_buffer(tone),
                    AfterSend::ApplyModels {
                        device_tone,
                        tone,
                        payload,
                    } => self.apply_patch_models(device_tone, *tone, payload),
                    _ => Ok(()),
                };
                match result.map(|_| ()).and(adopted) {
                    Ok(()) if cancelled => log.finish(Disposition::Cancelled),
                    Ok(()) => log.result(true),
                    Err(error) => {
                        self.edit_buffer_error(error);
                        log.result(false);
                    }
                }
            }
            Pending::AskSave { .. } => {}
        }
    }

    pub(super) fn edit_buffer_prompt(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
    ) {
        if !matches!(self.edit_buffer.pending, Some(Pending::AskSave { .. })) {
            return;
        }
        if !self.live.patch_prompt {
            if let Some(Pending::AskSave { log, .. }) = self.edit_buffer.pending.take() {
                log.finish(Disposition::Cancelled);
            }
            return;
        }
        if self.get_models_prompt(ctx) {
            return;
        }
        egui::Window::new("Save Changes?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                if let Some(name) = self.stage.path.as_deref().and_then(Path::file_name) {
                    ui.label(format!(
                        "Do you want to save changes to {}?",
                        name.to_string_lossy()
                    ));
                } else {
                    ui.label("Do you want to save changes to the current tone to disk?");
                }
                ui.horizontal(|ui| {
                    for (text, action) in [
                        ("Yes", PodxtAction::SaveBeforeGetEditBuffer),
                        ("No", PodxtAction::DiscardBeforeGetEditBuffer),
                        ("Cancel", PodxtAction::CancelGetEditBuffer),
                    ] {
                        if let Some(input) = diagnostics::click_input(&ui.button(text)) {
                            self.finish_edit_buffer_prompt(ctx, services, action, input.into());
                            break;
                        }
                    }
                });
            });
    }

    fn get_models_prompt(&mut self, ctx: &egui::Context) -> bool {
        let Some(Pending::AskSave {
            unavailable_models,
            log,
            ..
        }) = &self.edit_buffer.pending
        else {
            return false;
        };
        if unavailable_models.is_empty() {
            return false;
        }
        let proceed = model_packs_prompt(
            ctx,
            unavailable_models,
            log,
            PodxtAction::GetEditBufferModelPacksLink,
            PodxtAction::ContinueGetEditBufferModels,
        );
        if proceed {
            let Some(Pending::AskSave {
                incoming,
                outgoing,
                ask_save,
                log,
                ..
            }) = self.edit_buffer.pending.take()
            else {
                return true;
            };
            if ask_save {
                self.edit_buffer.pending = Some(Pending::AskSave {
                    incoming,
                    outgoing,
                    unavailable_models: Vec::new(),
                    ask_save,
                    log,
                });
            } else {
                self.live.patch_prompt = false;
                if let Err(error) = self.finish_get(ctx, incoming, &outgoing, true, log.clone()) {
                    self.edit_buffer_error(error);
                    log.result(false);
                }
            }
        }
        true
    }

    fn finish_edit_buffer_prompt(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
        action: PodxtAction,
        input: diagnostics::PodxtCommandInput,
    ) {
        let Some(Pending::AskSave {
            incoming,
            outgoing,
            log,
            ..
        }) = self.edit_buffer.pending.take()
        else {
            return;
        };
        self.live.patch_prompt = false;
        let choice = log.child(action).with_input(input);
        if matches!(action, PodxtAction::SaveBeforeGetEditBuffer)
            && (self.stage.path.is_none() || self.pod_selected.is_none())
        {
            let continuation_ctx = ctx.clone();
            let index = self.pod_selected;
            self.queue_pod_copy(
                ctx,
                services,
                index,
                false,
                None,
                move |editor, _, outcome| {
                    choice.finish(outcome);
                    if let Err(error) = editor.finish_get(
                        &continuation_ctx,
                        incoming,
                        &outgoing,
                        outcome == Disposition::Applied,
                        log.clone(),
                    ) {
                        editor.edit_buffer_error(error);
                        log.result(false);
                    }
                },
            );
            return;
        }
        let outcome = match action {
            PodxtAction::SaveBeforeGetEditBuffer => {
                if let (Some(path), Some(index)) = (self.stage.path.as_deref(), self.pod_selected) {
                    match pod_preset::save_podxt_draft_open(
                        &mut self.pod_library,
                        self.pod_bundle.as_mut(),
                        index,
                        path,
                    ) {
                        Ok(()) => Disposition::Applied,
                        Err(error) => {
                            self.pod_message = error.detail();
                            Disposition::Failed
                        }
                    }
                } else {
                    unreachable!("unnamed saves use the asynchronous picker")
                }
            }
            PodxtAction::DiscardBeforeGetEditBuffer => Disposition::Applied,
            _ => Disposition::Cancelled,
        };
        choice.finish(outcome);
        let result = self.finish_get(
            ctx,
            incoming,
            &outgoing,
            outcome == Disposition::Applied,
            log.clone(),
        );
        if let Err(error) = result {
            self.edit_buffer_error(error);
            log.result(false);
        }
    }
}

pub(super) fn model_packs_prompt(
    ctx: &egui::Context,
    unavailable_models: &[&str],
    log: &CommandLog,
    link: PodxtAction,
    continue_action: PodxtAction,
) -> bool {
    let mut proceed = false;
    egui::Window::new("Model Packs")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("These models require packs that are not installed.");
            for name in unavailable_models {
                ui.label(*name);
            }
            ui.horizontal(|ui| {
                for (label, action) in [("Buy Model Packs", link), ("Continue", continue_action)] {
                    if let Some(input) = diagnostics::click_input(&ui.button(label)) {
                        log.child(action)
                            .with_input(input.into())
                            .finish(Disposition::Applied);
                        if action == link {
                            ctx.open_url(egui::OpenUrl::new_tab(patch::MODEL_PACKS_URL));
                        }
                        proceed = true;
                    }
                }
            });
        });

    proceed
}
