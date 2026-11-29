use super::super::locker::{
    Document, Drag, FileBrowser, bank_group, list_height, read_file, read_library_button,
};
use super::*;
use diagnostics::{PodxtCommandInput, PodxtSelection};
use podxt::{StoredTone, TonePayload};
#[cfg(test)]
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use variax_workbench::pod_preset::{
    PodBundleLibrary, PodTone, pod_variax_link, podxt_channel_link_warning,
};
use variax_workbench::podxt_live_drafts::{LockerDrafts, decode, stage_bundle};
use variax_workbench::session_log::PodxtDropDirection;

#[derive(Default)]
pub(super) struct Locker {
    selected: Option<Location>,
    selected_slots: BTreeSet<u16>,
    selected_bank: Option<BankKind>,
    bundle_pending: Option<(PodBundleLibrary, CommandLog)>,
    offer_bundle_sync: bool,
    staging: LockerDrafts,
    sync_log: Option<CommandLog>,
    backup: Option<PathBuf>,
    awaiting: Option<Location>,
    new_name: String,
    rename_draft: Option<TraceOperation>,
    status: String,
    switch_preview: Option<Location>,
}

#[derive(Default)]
pub(super) struct Actions {
    pub(super) get: Option<PodxtCommandInput>,
    pub(super) open: Option<Document>,
}

pub(super) struct View<'a> {
    pub(super) snapshot: &'a Snapshot,
    pub(super) idle: bool,
    pub(super) can_get: bool,
    pub(super) editor_tone: Option<&'a PodTone>,
}

fn backup_bundle(snapshot: &Snapshot) -> Result<PodBundleLibrary, String> {
    LockerDrafts::default().bundle(&snapshot.library)
}

fn link_warning(snapshot: &Snapshot, slot: Location) -> Option<String> {
    let target = snapshot
        .library
        .get(&slot.address())
        .and_then(|tone| TonePayload::from_dump(tone).ok())?;
    let active = snapshot
        .tone
        .as_ref()
        .and_then(|tone| TonePayload::from_dump(tone).ok());
    podxt_channel_link_warning(
        slot,
        target.as_bytes(),
        active.as_ref().map(TonePayload::as_bytes),
    )
}

impl Locker {
    pub(super) fn dirty(&self) -> bool {
        !self.staging.slots.is_empty()
    }

    pub(super) fn syncing(&self) -> bool {
        !self.staging.queue.is_empty() || self.awaiting.is_some()
    }

    pub(super) fn discard(&mut self, store: &mut store::StorePanel) {
        self.staging.revert(None);
        self.end_sync(store, Disposition::Cancelled);
    }

    pub(super) fn sync_log(&self) -> Option<&CommandLog> {
        self.sync_log.as_ref()
    }

    fn end_sync(&mut self, store: &mut store::StorePanel, disposition: Disposition) {
        if let Some(log) = self.sync_log.take() {
            log.finish(disposition);
        }
        self.staging.cancel();
        self.awaiting = None;
        store.clear_preparation();
    }

    pub(super) fn result(
        &mut self,
        result: Result<StoredTone, ()>,
        snapshot: &mut Snapshot,
        store: &mut store::StorePanel,
    ) {
        match result {
            Ok(stored) => {
                let slot = stored.location;
                if self.awaiting == Some(slot) {
                    self.staging.verified(slot);
                    self.awaiting = None;
                    if self.staging.queue.is_empty()
                        && let Some(log) = self.sync_log.take()
                    {
                        log.result(true);
                    }
                    self.status = format!(
                        "{} verified. {} slots still queued.",
                        slot.slot_name(),
                        self.staging.queue.len()
                    );
                }
                snapshot.library.insert(slot.address(), stored.tone);
            }
            Err(()) if self.awaiting.is_some() => {
                self.end_sync(store, Disposition::Failed);
                self.status = match store.status() {
                    Some(status) => format!("Sync stopped. {status}"),
                    None => "Sync stopped. Unverified slots are still staged.".into(),
                };
            }
            Err(()) => {}
        }
    }

    pub(super) fn detach(&mut self, store: &mut store::StorePanel) {
        self.selected = None;
        self.selected_slots.clear();
        self.selected_bank = None;
        self.offer_bundle_sync = false;
        if let Some((_, log)) = self.bundle_pending.take() {
            log.record(Disposition::Cancelled);
        }
        self.record_rename_discard(PodxtCommandInput::Other);
        self.switch_preview = None;
        if !store.busy() {
            self.end_sync(store, Disposition::Cancelled);
        }
    }

    #[cfg(test)]
    pub(super) fn staged_payload(&self, slot: Location) -> &TonePayload {
        &self.staging.slots[&slot.address()].candidate
    }

    fn payload(&self, slot: Location, snapshot: &Snapshot) -> Result<TonePayload, String> {
        self.staging.payload(slot, &snapshot.library)
    }

    fn revise(
        &mut self,
        slot: Location,
        source: &PodTone,
        snapshot: &Snapshot,
    ) -> Result<(), String> {
        self.staging.revise(slot, source, &snapshot.library)
    }

    fn remember(&mut self, result: Result<(), String>, success: &str) {
        self.status = match result {
            Ok(()) => success.to_owned(),
            Err(error) => error,
        };
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        view: View<'_>,
        store: &mut store::StorePanel,
        files: &mut FileBrowser,
    ) -> Actions {
        let View {
            snapshot,
            idle,
            can_get,
            editor_tone,
        } = view;
        let mut action = Actions::default();
        ui.group(|ui| {
            self.toolbar(
                ui,
                services,
                snapshot,
                can_get && !self.syncing(),
                files.browser.as_ref().map(|browser| &browser.library),
                &mut action,
            );
            ui.columns(2, |columns| {
                action.open = files.show(
                    &mut columns[0],
                    services,
                    Some(&|slot| decode(&self.payload(slot, snapshot)?, slot)),
                );
                columns[1].strong("PODxt Live");
                if !BankKind::ALL.into_iter().all(|bank| {
                    Location::all(&[bank])
                        .all(|slot| snapshot.library.contains_key(&slot.address()))
                }) {
                    columns[1].weak("Use Read full library (Get bundle) to load all three banks.");
                }
                self.device_tree(&mut columns[1], snapshot);
            });
            self.selection(ui, snapshot, editor_tone, files, &mut action);
            self.transfers(ui, snapshot, files);
            if self.offer_bundle_sync {
                self.confirm_bundle_sync(ui.ctx(), store);
            } else {
                self.confirm_bundle(ui.ctx(), snapshot);
            }
            self.sync(ui, services, snapshot, store, idle);
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
        });
        action
    }

    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        snapshot: &Snapshot,
        idle: bool,
        browser_bundle: Option<&PodBundleLibrary>,
        action: &mut Actions,
    ) {
        ui.horizontal_wrapped(|ui| {
            action.get = diagnostics::click_input(&read_library_button(ui, idle)).map(Into::into);
            let complete = snapshot.library.len() == 299;
            let button = ui.add_enabled(complete, egui::Button::new("Save PODxt backup to file…"));
            if let Some(input) = diagnostics::click_input(&button) {
                let log = CommandLog::begin(ui.ctx(), PodxtAction::SaveDeviceBackup)
                    .with_input(input.into());
                let snapshot = snapshot.clone();
                diagnostics::pick_with_log(
                    services,
                    ui.ctx(),
                    log,
                    PickRequest::SaveTone {
                        name: "PODxt Live Backup.l6b".into(),
                    },
                    move |editor, path, _, log| {
                        let result = backup_bundle(&snapshot).and_then(|bundle| {
                            bundle.save_copy(&path).map_err(|error| error.detail())
                        });
                        log.result(result.is_ok());
                        editor
                            .live
                            .locker
                            .remember(result, "Saved Line 6 Edit backup bundle.");
                    },
                );
            }
            let button = ui.add_enabled(
                complete && !self.syncing(),
                egui::Button::new("Send bundle…"),
            );
            if let Some(log) = button.podxt_command(PodxtAction::StageDeviceBundle) {
                if let Some(bundle) = browser_bundle {
                    self.bundle_pending = Some((bundle.clone(), log));
                } else {
                    diagnostics::pick_with_log(
                        services,
                        ui.ctx(),
                        log,
                        PickRequest::OpenTone,
                        move |editor, path, _, log| {
                            let locker = &mut editor.live.locker;
                            let result = read_file(&path).and_then(|bytes| {
                                PodBundleLibrary::parse(bytes).map_err(|error| error.detail())
                            });
                            match result {
                                Ok(bundle) => locker.bundle_pending = Some((bundle, log.clone())),
                                Err(error) => {
                                    log.result(false);
                                    locker.status = error;
                                }
                            }
                        },
                    );
                }
            }
            for (label, action, extension) in [
                (
                    "Save current bundle…",
                    PodxtAction::SaveCurrentLockerBundle,
                    "l6b",
                ),
                ("Export HTML…", PodxtAction::ExportDeviceList, "html"),
            ] {
                if let Some(log) = ui
                    .add_enabled(complete, egui::Button::new(label))
                    .podxt_command(action)
                {
                    let bundle = self.staging.bundle(&snapshot.library);
                    diagnostics::pick_with_log(
                        services,
                        ui.ctx(),
                        log,
                        PickRequest::SaveWorkbenchFile {
                            name: format!("PODxt Live.{extension}"),
                            extension: extension.into(),
                        },
                        move |editor, path, _, log| {
                            let result = bundle.and_then(|bundle| {
                                if extension == "html" {
                                    bundle.save_html(&path)
                                } else {
                                    bundle.save_copy(&path)
                                }
                                .map_err(|error| error.detail())
                            });
                            log.result(result.is_ok());
                            editor
                                .live
                                .locker
                                .remember(result, "Saved the current library.");
                        },
                    );
                }
            }
        });
    }

    fn device_tree(&mut self, ui: &mut egui::Ui, snapshot: &Snapshot) {
        egui::ScrollArea::vertical()
            .id_salt("locker-device")
            .max_height(list_height(ui))
            .show(ui, |ui| {
                for bank in BankKind::ALL {
                    let loaded = Location::all(&[bank])
                        .filter(|slot| snapshot.library.contains_key(&slot.address()))
                        .count();
                    let heading = bank_group(ui, bank, loaded, |ui| {
                        for slot in Location::all(&[bank]) {
                            let Some(raw) = snapshot.library.get(&slot.address()) else {
                                continue;
                            };
                            let staged = self.staging.slots.get(&slot.address());
                            let name =
                                staged.map_or_else(|| raw.name(), |tone| tone.candidate.name());
                            let suffix = if staged.is_some() { " ! · staged" } else { "" };
                            let linked = staged
                                .map(|tone| tone.candidate.clone())
                                .or_else(|| TonePayload::from_dump(raw).ok())
                                .map(|tone| pod_variax_link(tone.as_bytes()))
                                .filter(|link| link.family != 127);
                            let label = linked.map_or_else(
                                || format!("{} · {name}{suffix}", slot.slot_name()),
                                |link| {
                                    format!(
                                        "{} · {name} · {}{suffix}",
                                        slot.slot_name(),
                                        link.label
                                    )
                                },
                            );
                            let response = ui.selectable_label(
                                self.selected_slots.contains(&slot.address()),
                                label,
                            );
                            let response = response
                                .interact(egui::Sense::click_and_drag())
                                .on_hover_text(format!(
                                    "Drop here to stage changes for {}.",
                                    slot.slot_name()
                                ));
                            diagnostics::drag_start(&response, PodxtAction::StartLockerDeviceDrag);
                            response.dnd_set_drag_payload(Drag::Device(slot));
                            if let Some(input) = diagnostics::click_input(&response) {
                                let old = self.selected;
                                self.selected_bank = None;
                                let modifiers = ui.input(|input| input.modifiers);
                                if modifiers.shift
                                    && let Some(anchor) =
                                        old.filter(|anchor| anchor.kind() == slot.kind())
                                {
                                    self.selected_slots = Location::all(&[slot.kind()])
                                        .filter(|item| {
                                            (anchor.index().min(slot.index())
                                                ..=anchor.index().max(slot.index()))
                                                .contains(&item.index())
                                        })
                                        .filter(|item| {
                                            snapshot.library.contains_key(&item.address())
                                        })
                                        .map(Location::address)
                                        .collect();
                                } else {
                                    if !modifiers.command {
                                        self.selected_slots.clear();
                                    }
                                    if !self.selected_slots.insert(slot.address()) {
                                        self.selected_slots.remove(&slot.address());
                                    }
                                }
                                self.selected = self
                                    .selected_slots
                                    .contains(&slot.address())
                                    .then_some(slot);
                                self.record_rename_discard(input.into());
                                self.new_name = name;
                                diagnostics::selection(
                                    ui.ctx(),
                                    PodxtSelection::DeviceSlot {
                                        old,
                                        new: self.selected,
                                    },
                                    input,
                                    old != self.selected || modifiers.command || modifiers.shift,
                                );
                            }
                            if let Some(payload) = response.dnd_release_payload::<Drag>() {
                                let operation = diagnostics::operation(ui.ctx());
                                let input = PodxtCommandInput::Pointer;
                                let direction = match payload.as_ref() {
                                    Drag::Device(_) => PodxtDropDirection::DeviceToDevice,
                                    Drag::File(_) => PodxtDropDirection::FileToDevice,
                                };
                                if self.syncing() || !ui.is_enabled() {
                                    operation.podxt_drop(direction, input, Disposition::Blocked);
                                    continue;
                                }
                                operation.podxt_drop(direction, input, Disposition::Accepted);
                                let result = match payload.as_ref() {
                                    Drag::Device(from) => {
                                        self.staging.swap(*from, slot, &snapshot.library)
                                    }
                                    Drag::File(path) => read_file(path)
                                        .and_then(|bytes| {
                                            PodTone::parse(bytes).map_err(|error| error.detail())
                                        })
                                        .and_then(|tone| self.revise(slot, &tone, snapshot)),
                                };
                                operation.podxt_drop(
                                    direction,
                                    input,
                                    if result.is_ok() {
                                        Disposition::Applied
                                    } else {
                                        Disposition::Failed
                                    },
                                );
                                self.remember(
                                    result,
                                    &format!("Changes staged for {}.", slot.slot_name()),
                                );
                            }
                        }
                    });
                    heading.context_menu(|ui| {
                        if let Some(log) = ui
                            .button("Select bank")
                            .podxt_command(PodxtAction::SelectDeviceLockerBank)
                        {
                            self.selected_bank = Some(bank);
                            self.selected = None;
                            self.selected_slots.clear();
                            log.result(true);
                            ui.close();
                        }
                    });
                }
            });
    }

    pub(super) fn record_rename_discard(&mut self, input: PodxtCommandInput) {
        if let Some(operation) = self.rename_draft.take() {
            operation.podxt_command(PodxtAction::DiscardTextDraft, input, Disposition::Applied);
        }
    }

    fn selection(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Snapshot,
        editor_tone: Option<&PodTone>,
        files: &mut FileBrowser,
        action: &mut Actions,
    ) {
        let Some(slot) = self.selected.filter(|_| self.selected_slots.len() == 1) else {
            return;
        };
        let Ok(payload) = self.payload(slot, snapshot) else {
            return;
        };
        ui.label(format!(
            "PODxt Live slot: {} · {} · {}",
            slot.slot_name(),
            payload.name(),
            pod_variax_link(payload.as_bytes()).label
        ));
        ui.horizontal_wrapped(|ui| {
            if let Some(log) = ui
                .button("Open PODxt copy in editor")
                .podxt_command(PodxtAction::OpenDeviceCopy)
            {
                match decode(&payload, slot) {
                    Ok(tone) => action.open = Some(Document::Device(slot, tone, log)),
                    Err(error) => {
                        log.result(false);
                        self.status = error;
                    }
                }
            }
            if let Some(log) = ui
                .button("Copy device tone")
                .podxt_command(PodxtAction::CopyDeviceTone)
            {
                let result = decode(&payload, slot);
                log.result(result.is_ok());
                match result {
                    Ok(tone) => files.clipboard = Some(tone),
                    Err(error) => self.status = error,
                }
            }
            if let Some(log) = ui
                .add_enabled(
                    files.clipboard.is_some() && !self.syncing(),
                    egui::Button::new(format!("Stage clipboard → {}", slot.slot_name())),
                )
                .podxt_command(PodxtAction::StageClipboardTone)
            {
                let tone = files.clipboard.clone().expect("clipboard available");
                let result = self.revise(slot, &tone, snapshot);
                log.result(result.is_ok());
                self.remember(result, &format!("Changes staged for {}.", slot.slot_name()));
            }
            if let Some(tone) = editor_tone
                && let Some(log) = ui
                    .add_enabled(
                        !self.syncing(),
                        egui::Button::new(format!("Stage file editor tone → {}", slot.slot_name())),
                    )
                    .podxt_command(PodxtAction::StageEditorTone)
            {
                let result = self.revise(slot, tone, snapshot);
                log.result(result.is_ok());
                self.remember(result, "Editor tone staged for Sync.");
            }
            if slot.kind() == BankKind::Tones
                && ui
                    .button("Review channel change")
                    .podxt_clicked(PodxtAction::ReviewLockerChannel)
            {
                self.switch_preview = Some(slot);
            }
        });
        ui.add_enabled_ui(
            !self.syncing() && slot.kind() != BankKind::AmpSetups,
            |ui| {
                ui.horizontal(|ui| {
                    if ui.text_edit_singleline(&mut self.new_name).changed() {
                        self.rename_draft = (self.new_name != payload.name())
                            .then(|| diagnostics::operation(ui.ctx()));
                    }
                    if let Some(log) = ui
                        .button("Stage rename")
                        .podxt_command(PodxtAction::StageSlotRename)
                    {
                        let result = self.staging.rename(slot, &self.new_name, &snapshot.library);
                        if result.is_ok() {
                            self.rename_draft = None;
                        }
                        log.result(result.is_ok());
                        self.remember(result, "Rename staged for Sync.");
                    }
                });
            },
        );
        if let Some(target) = self.switch_preview {
            egui::Window::new("Review PODxt channel change")
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.label(format!("Select {} on the PODxt", target.label()));
                    if let Some(warning) = link_warning(snapshot, target) {
                        ui.label(warning);
                    }
                    ui.add_enabled(false, egui::Button::new("Switch channel · not approved"));
                    if ui
                        .button("Close")
                        .podxt_clicked(PodxtAction::DismissLockerChannelReview)
                    {
                        self.switch_preview = None;
                    }
                });
        }
    }

    fn confirm_bundle(&mut self, ctx: &egui::Context, snapshot: &Snapshot) {
        let Some((bundle, log)) = self.bundle_pending.take() else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::new("podxt-replace-bundle")).show(ctx, |ui| {
            ui.heading("Replace bundle?");
            ui.label("Load all tones from the selected bundle?");
            ui.horizontal(|ui| {
                let no = diagnostics::click_input(&ui.button("No")).is_some();
                let yes = diagnostics::click_input(&ui.button("Yes")).is_some();
                (no, yes)
            })
            .inner
        });
        let (no, yes) = modal.inner;
        if no || modal.should_close() {
            log.record(Disposition::Cancelled);
        } else if yes {
            let result = if self.syncing() {
                Err("Finish or cancel the queued Sync first.".into())
            } else {
                stage_bundle(&bundle, &snapshot.library)
            };
            log.result(result.is_ok());
            match result {
                Ok(staged) => {
                    self.staging.slots = staged;
                    self.offer_bundle_sync = !self.staging.slots.is_empty();
                    self.status = if self.staging.slots.is_empty() {
                        "Bundle matches the current library.".into()
                    } else {
                        "Bundle staged. Use Sync modified slots to write the changes.".into()
                    };
                }
                Err(error) => self.status = error,
            }
        } else {
            self.bundle_pending = Some((bundle, log));
        }
    }

    fn confirm_bundle_sync(&mut self, ctx: &egui::Context, store: &mut store::StorePanel) {
        let modal = egui::Modal::new(egui::Id::new("podxt-confirm-bundle-sync")).show(ctx, |ui| {
            ui.heading("Sync?");
            ui.label("Write the new bundle to the PODxt Live?");
            ui.horizontal(|ui| {
                let no = diagnostics::click_input(&ui.button("No")).is_some();
                let yes = ui.button("Yes").podxt_command(PodxtAction::QueueSync);
                (no, yes)
            })
            .inner
        });
        let dismissed = modal.should_close();
        let (no, yes) = modal.inner;
        if let Some(log) = yes {
            self.offer_bundle_sync = false;
            store.clear_preparation();
            match self.staging.enqueue(None) {
                Ok(()) => {
                    log.record(Disposition::Queued);
                    self.sync_log = Some(log);
                }
                Err(error) => {
                    log.result(false);
                    self.status = error;
                }
            }
        } else if no || dismissed {
            self.offer_bundle_sync = false;
            diagnostics::record(ctx, PodxtAction::QueueSync, Disposition::Cancelled);
        }
    }

    fn transfers(&mut self, ui: &mut egui::Ui, snapshot: &Snapshot, files: &mut FileBrowser) {
        let slot = self.selected.filter(|_| self.selected_slots.len() == 1);
        let bank = self.selected_bank;
        ui.horizontal_wrapped(|ui| {
            if let Some(browser) = &mut files.browser {
                let target = browser.single();
                if (slot.is_some() && target.is_some() || bank.is_some())
                    && let Some(log) = ui
                        .button("Get selected → Browser")
                        .podxt_command(PodxtAction::GetDeviceSelectionToBrowser)
                {
                    let result = if let (Some(slot), Some((folder, position))) = (slot, target) {
                        self.staging.tone(slot, &snapshot.library).and_then(|tone| {
                            if let Some(position) = position {
                                browser.library.copy_tone_to(folder, position, &tone)
                            } else {
                                browser.library.insert_tone(
                                    folder,
                                    browser.library.preset_count(folder).unwrap_or_default(),
                                    &tone,
                                )
                            }
                            .map_err(|error| error.detail())
                        })
                    } else if let Some(bank) = bank {
                        self.staging.bundle(&snapshot.library).and_then(|source| {
                            let bank = BankKind::ALL
                                .iter()
                                .position(|kind| *kind == bank)
                                .expect("known bank");
                            browser
                                .library
                                .copy_bank_from(
                                    target.and_then(|(bank, slot)| slot.is_none().then_some(bank)),
                                    &source,
                                    bank,
                                )
                                .map_err(|error| error.detail())
                        })
                    } else {
                        Err("Select a destination in the browser.".into())
                    };
                    log.result(result.is_ok());
                    self.remember(result, "Copied to the browser.");
                }
                if let Some((folder, position)) = target
                    && !self.syncing()
                    && (slot.is_some() && position.is_some()
                        || bank.is_some() && position.is_none())
                    && let Some(log) = ui
                        .button("Send selected ← Browser")
                        .podxt_command(PodxtAction::SendDeviceSelectionFromBrowser)
                {
                    let result = match (slot, bank, position) {
                        (Some(slot), _, Some(position)) => browser
                            .library
                            .tone(folder, position)
                            .map_err(|error| error.detail())
                            .and_then(|tone| self.revise(slot, &tone, snapshot)),
                        (_, Some(bank), None) => self.staging.stage_bank(
                            &browser.library,
                            folder,
                            bank,
                            &snapshot.library,
                        ),
                        _ => unreachable!("admitted browser selection"),
                    };
                    log.result(result.is_ok());
                    self.remember(result, "Staged for Sync.");
                }
            } else {
                if let (Some(slot), Some(path)) = (slot, &files.file)
                    && !self.syncing()
                    && let Some(log) = ui
                        .button("Send selected file")
                        .podxt_command(PodxtAction::SendDeviceSelectionFromFile)
                {
                    let result = read_file(path)
                        .and_then(|bytes| PodTone::parse(bytes).map_err(|error| error.detail()))
                        .and_then(|tone| self.revise(slot, &tone, snapshot));
                    log.result(result.is_ok());
                    self.remember(result, "Staged for Sync.");
                }
                if !self.selected_slots.is_empty()
                    && let Some(log) = ui
                        .button("Save selected tones…")
                        .podxt_command(PodxtAction::SaveDeviceSelected)
                {
                    let result: Result<Vec<_>, _> = Location::all(&BankKind::ALL)
                        .filter(|slot| self.selected_slots.contains(&slot.address()))
                        .map(|slot| self.staging.tone(slot, &snapshot.library))
                        .collect();
                    match result {
                        Ok(tones) => files.begin_selected_save(tones, log),
                        Err(error) => {
                            log.result(false);
                            self.status = error;
                        }
                    }
                }
            }
        });
    }

    fn sync(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        snapshot: &Snapshot,
        store: &mut store::StorePanel,
        idle: bool,
    ) {
        if !self.dirty() {
            return;
        }
        ui.separator();
        ui.label(format!(
            "{} device slots staged · Sync is not approved",
            self.staging.slots.len()
        ));
        ui.horizontal_wrapped(|ui| {
            if let Some(log) = ui
                .add_enabled(
                    idle && !self.syncing(),
                    egui::Button::new("Sync modified slots"),
                )
                .podxt_command(PodxtAction::QueueSync)
            {
                store.clear_preparation();
                let result = self.staging.enqueue(None);
                if result.is_ok() {
                    log.record(Disposition::Queued);
                    self.sync_log = Some(log);
                } else {
                    log.result(false);
                }
            }
            let bank = self.selected_bank;
            let addresses = &self.selected_slots;
            let selected =
                |slot: Location| addresses.contains(&slot.address()) || bank == Some(slot.kind());
            if !self.syncing()
                && Location::all(&BankKind::ALL)
                    .any(|slot| selected(slot) && self.staging.slots.contains_key(&slot.address()))
            {
                let label = if addresses.len() == 1 {
                    "Write selected slot"
                } else {
                    "Write selected slots"
                };
                if let Some(log) = ui
                    .add_enabled(idle, egui::Button::new(label))
                    .podxt_command(PodxtAction::QueueSelectedSlot)
                {
                    store.clear_preparation();
                    match self.staging.enqueue_matching(selected) {
                        Ok(()) => {
                            log.record(Disposition::Queued);
                            self.sync_log = Some(log);
                        }
                        Err(error) => {
                            self.status = error;
                            log.result(false);
                        }
                    }
                }
            }
            if let Some(slot) = self.selected.filter(|_| self.selected_slots.len() == 1)
                && self.staging.slots.contains_key(&slot.address())
                && !self.syncing()
                && let Some(log) = ui
                    .add_enabled(idle, egui::Button::new("Discard staged slot"))
                    .podxt_command(PodxtAction::RevertSelectedSlot)
            {
                self.staging.revert(Some(slot));
                log.result(true);
            }
            if let Some(log) = ui
                .add_enabled(
                    idle && !self.syncing(),
                    egui::Button::new("Discard all staged slots"),
                )
                .podxt_command(PodxtAction::RevertStagedSlots)
            {
                self.discard(store);
                log.result(true);
            }
        });
        if let (Some(&slot), Some(queue)) = (self.staging.queue.front(), self.sync_log.clone()) {
            ui.label(format!(
                "{} queued. Confirm {} separately.",
                self.staging.queue.len(),
                slot.slot_name()
            ));
            let button = ui.add_enabled(
                idle && self.awaiting.is_none(),
                egui::Button::new("Choose library backup…"),
            );
            if let Some(input) = diagnostics::click_input(&button) {
                let log = queue
                    .child(PodxtAction::ChooseSyncBackup)
                    .with_input(input.into());
                let batch = queue.operation.id();
                diagnostics::pick_with_log(
                    services,
                    ui.ctx(),
                    log,
                    PickRequest::Folder,
                    move |editor, path, _, log| {
                        let locker = &mut editor.live.locker;
                        if locker
                            .sync_log()
                            .is_some_and(|log| log.operation.id() == batch)
                            && locker.staging.queue.front() == Some(&slot)
                            && locker.awaiting.is_none()
                        {
                            locker.backup = Some(path);
                            log.result(true);
                        } else {
                            log.record(Disposition::Blocked);
                        }
                    },
                );
            }
            let button = ui.add_enabled(
                idle && self.awaiting.is_none() && self.backup.is_some(),
                egui::Button::new("Prepare next slot"),
            );
            if let Some(input) = diagnostics::click_input(&button) {
                let log = queue
                    .child(PodxtAction::PrepareSyncSlot)
                    .with_input(input.into());
                log.record(Disposition::Accepted);
                let folder = self.backup.as_ref().expect("backup selected");
                let prepared = self.staging.prepare(folder, slot, &snapshot.library);
                log.result(prepared.is_ok());
                match prepared {
                    Ok(prepared) => {
                        store.prepare_sync(prepared);
                        self.awaiting = Some(slot);
                        self.status.clear();
                    }
                    Err(error) => self.status = error,
                }
            }
            let cancel = ui.add_enabled(idle, egui::Button::new("Cancel Sync"));
            if let Some(input) = diagnostics::click_input(&cancel) {
                queue
                    .child(PodxtAction::CancelSync)
                    .with_input(input.into())
                    .finish(Disposition::Cancelled);
                self.end_sync(store, Disposition::Cancelled);
            }
        }
    }
}

#[cfg(test)]
mod tests;
