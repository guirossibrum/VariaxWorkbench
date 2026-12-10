use super::super::locker::{
    Document, Drag, FileBrowser, bank_group,
    browser::{DropPosition, TreeDrag},
    list_height, read_file, release_payload,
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
use variax_workbench::podxt_live_drafts::{LockerDrafts, stage_bundle};
use variax_workbench::{session_log::PodxtDropDirection, session_patch::SessionCopies};

mod device;
pub(super) use device::Transaction;

#[derive(Clone, Copy)]
enum SyncDirection {
    Write,
    Revert,
}

struct PendingSync {
    direction: SyncDirection,
    slots: Vec<Location>,
    log: CommandLog,
}

#[derive(Default)]
pub(super) struct Locker {
    selected: Option<Location>,
    selected_slots: BTreeSet<u16>,
    selected_order: Vec<u16>,
    selected_bank: Option<BankKind>,
    bundle_pending: Option<(PodBundleLibrary, CommandLog)>,
    offer_bundle_sync: bool,
    staging: LockerDrafts,
    checklist: Option<(BTreeSet<u16>, CommandLog)>,
    pending_sync: Option<PendingSync>,
    worker: Option<device::Worker>,
    queued: Option<(Transaction, CommandLog)>,
    new_name: String,
    rename_draft: Option<TraceOperation>,
    rename_slot: Option<Location>,
    rename_log: Option<CommandLog>,
    status: String,
    switch_preview: Option<Location>,
}

#[derive(Default)]
pub(super) struct Actions {
    pub(super) transaction: Option<(Transaction, CommandLog)>,
    pub(super) open: Option<Document>,
    pub(super) audition: Option<(Location, bool)>,
}

#[derive(Clone, Copy)]
pub(super) struct View<'a> {
    pub(super) snapshot: &'a Snapshot,
    pub(super) idle: bool,
    pub(super) attachment: Option<&'a detection::DeviceKey>,
    pub(super) editor_tone: Option<&'a PodTone>,
    pub(super) editor: &'a edit::LiveEditor,
}

#[cfg(test)]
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

struct SyncCopies<'a> {
    locker: &'a Locker,
    editor: &'a edit::LiveEditor,
}

impl SessionCopies<Location> for SyncCopies<'_> {
    type Patch = TonePayload;

    fn modified_copy(&self, slot: Location) -> Option<&TonePayload> {
        self.locker.staged(slot).or_else(|| self.editor.draft(slot))
    }
}

impl Locker {
    pub(super) fn rename_open(&self) -> bool {
        self.rename_slot.is_some()
    }

    #[cfg(test)]
    pub(super) fn rename_text(&self) -> &str {
        &self.new_name
    }

    pub(super) fn dirty(&self) -> bool {
        self.modified_count() != 0
    }

    fn modified_count(&self) -> usize {
        self.staging.slots.len()
    }

    pub(super) fn modified_items(&self) -> impl Iterator<Item = (Location, String)> + '_ {
        self.staging
            .modified_items()
            .map(|(slot, tone)| (slot, tone.candidate.name()))
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some() || self.queued.is_some()
    }

    pub(super) fn syncing(&self) -> bool {
        self.busy() || self.pending_sync.is_some() || self.checklist.is_some()
    }

    pub(super) fn discard(&mut self, store: &mut store::StorePanel) {
        self.staging.revert(None);
        self.cancel();
        store.clear_preparation();
    }

    pub(super) fn cancel(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel();
        }
        if let Some((_, log)) = self.queued.take() {
            log.finish(Disposition::Cancelled);
        }
        if let Some(pending) = self.pending_sync.take() {
            pending.log.finish(Disposition::Cancelled);
        }
        if let Some((_, log)) = self.checklist.take() {
            log.finish(Disposition::Cancelled);
        }
        self.staging.cancel();
    }

    pub(super) fn queue(&mut self, transaction: Transaction, log: CommandLog) {
        log.record(Disposition::Queued);
        self.queued = Some((transaction, log));
    }

    pub(super) fn queued(&self) -> bool {
        self.queued.is_some()
    }

    pub(super) fn take_queued(&mut self) -> Option<(Transaction, CommandLog)> {
        self.queued.take()
    }

    pub(super) fn start(
        &mut self,
        device: detection::DeviceKey,
        transaction: Transaction,
        reply_pending: Arc<AtomicBool>,
        log: CommandLog,
        ctx: &egui::Context,
    ) {
        self.status.clear();
        log.record(Disposition::Accepted);
        match device::Worker::start(device, transaction, reply_pending, log.clone(), ctx) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => {
                log.result(false);
                self.status = error;
            }
        }
    }

    pub(super) fn blocked(&mut self, log: CommandLog) {
        log.finish(Disposition::Blocked);
        self.status = "The PODxt Live is unavailable for that action.".into();
    }

    pub(super) fn poll(
        &mut self,
        device: Option<&detection::DeviceKey>,
        snapshot: &mut Snapshot,
        editor: &mut edit::LiveEditor,
        ctx: &egui::Context,
    ) -> Option<podxt::EditorBuffer> {
        let result = self.worker.as_mut()?.poll(ctx)?;
        let worker = self.worker.take().expect("finished Locker worker");
        if device != Some(&worker.device) {
            worker.log.finish(Disposition::Cancelled);
            return None;
        }
        let mut playing = None;
        let result = result.and_then(|completion| {
            let count = completion.entries.len();
            for stored in completion.entries {
                if worker.log.action == PodxtAction::StoreSyncSlot {
                    editor.accept_stored(&stored);
                    self.accept_stored(stored.location);
                } else {
                    editor.accept_stored(&stored);
                    self.accept_read(stored.location);
                }
                snapshot
                    .library
                    .insert(stored.location.address(), stored.tone);
            }
            if let Some(selection) = completion.selection {
                playing = Some(editor.accept_library_selection(
                    podxt::EditorBuffer {
                        channel: selection.saved.location,
                        tone: selection.saved.tone,
                        packs: snapshot.packs.unwrap_or(Packs(0)),
                    },
                    selection.edited,
                ));
            } else if count > 0
                && completion.result.is_err()
                && worker.log.action == PodxtAction::StoreSyncSlot
            {
                editor.invalidate_follow_selection();
                snapshot.tone = None;
            }
            completion.result?;
            Ok(count)
        });
        let cancelled = worker.cancelled()
            && (result.is_ok()
                || result
                    .as_ref()
                    .is_err_and(|error| error == "PODxt Live operation cancelled."));
        if cancelled {
            worker.log.finish(Disposition::Cancelled);
        } else {
            worker.log.result(result.is_ok());
        }
        self.status = match result {
            Ok(count) if cancelled => format!("Cancelled. {count} slots completed."),
            Ok(count) if worker.log.action == PodxtAction::StoreSyncSlot => {
                format!("{count} slots acknowledged by the PODxt Live.")
            }
            Ok(_) if worker.log.action == PodxtAction::SaveDeviceBackup => {
                "Saved PODxt Live backup bundle.".into()
            }
            Ok(count) => format!("Read {count} unmodified slots from the PODxt Live."),
            Err(error) => error,
        };
        playing
    }

    pub(super) fn detach(&mut self, store: &mut store::StorePanel) {
        self.staging.clear_retained();
        self.selected = None;
        self.selected_slots.clear();
        self.selected_order.clear();
        self.selected_bank = None;
        self.offer_bundle_sync = false;
        if let Some((_, log)) = self.bundle_pending.take() {
            log.record(Disposition::Cancelled);
        }
        self.record_rename_discard(PodxtCommandInput::Other);
        self.switch_preview = None;
        self.cancel();
        store.clear_preparation();
    }

    pub(super) fn staged(&self, slot: Location) -> Option<&TonePayload> {
        self.staging
            .slots
            .get(&slot.address())
            .map(|entry| &entry.candidate)
    }

    pub(super) fn tone(&self, slot: Location, snapshot: &Snapshot) -> Result<PodTone, String> {
        self.staging.tone(slot, &snapshot.library)
    }

    pub(super) fn accept_stored(&mut self, slot: Location) {
        self.staging.accept_stored(slot);
    }

    pub(super) fn accept_read(&mut self, slot: Location) {
        self.staging.accept_read(slot);
    }

    pub(super) fn forget_retained(&mut self, slot: Location) {
        self.staging.forget_retained(slot);
    }

    fn payload(&self, slot: Location, snapshot: &Snapshot) -> Result<TonePayload, String> {
        self.staging.payload(slot, &snapshot.library)
    }

    pub(super) fn revise(
        &mut self,
        slot: Location,
        source: &PodTone,
        snapshot: &Snapshot,
    ) -> Result<(), String> {
        self.staging.revise(slot, source, &snapshot.library)
    }

    pub(super) fn revise_marked(
        &mut self,
        slot: Location,
        source: &PodTone,
        snapshot: &Snapshot,
    ) -> Result<(), String> {
        self.staging
            .stage_locker_patch_marked(slot, source, &snapshot.library)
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
        files: &mut FileBrowser,
    ) -> Actions {
        let View {
            snapshot,
            idle,
            attachment,
            editor_tone,
            editor,
        } = view;
        let mut action = Actions::default();
        ui.group(|ui| {
            self.toolbar(
                ui,
                services,
                snapshot,
                attachment.filter(|_| !self.syncing()),
                files.browser.as_ref().map(|browser| &browser.library),
            );
            ui.columns(2, |columns| {
                action.open = files.show(
                    &mut columns[0],
                    services,
                    Some(&|slot| self.tone(slot, snapshot)),
                );
                columns[1].strong("PODxt Live");
                if !BankKind::ALL.into_iter().all(|bank| {
                    Location::all(&[bank])
                        .all(|slot| snapshot.library.contains_key(&slot.address()))
                }) {
                    columns[1].weak("Some device slots are still unavailable.");
                }
                if let Some(slot) = self
                    .device_tree(&mut columns[1], snapshot, editor)
                    .filter(|_| idle && !self.syncing())
                {
                    let raise = !files.keep_editor_in_background;
                    if slot.kind() == BankKind::Tones {
                        action.audition = Some((slot, raise));
                    } else {
                        let log =
                            CommandLog::begin(columns[1].ctx(), PodxtAction::ApplyLockerSetup)
                                .with_input(PodxtCommandInput::Pointer);
                        log.record(Disposition::Accepted);
                        action.open = self.setup_action(slot, snapshot, raise, log);
                    }
                }
            });
            self.selection(ui, snapshot, editor_tone, files, &mut action);
            self.transfers(ui, snapshot, files);
            if self.offer_bundle_sync {
                self.confirm_bundle_sync(ui.ctx());
            } else {
                if let Some(document) = self.confirm_bundle(ui.ctx(), snapshot) {
                    action.open = Some(document);
                }
            }
            self.sync(ui, view, &mut action);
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
        attachment: Option<&detection::DeviceKey>,
        browser_bundle: Option<&PodBundleLibrary>,
    ) {
        ui.horizontal_wrapped(|ui| {
            for (label, action) in [
                ("Undo", HistoryAction::Undo),
                ("Redo", HistoryAction::Redo),
                ("Revert to original", HistoryAction::RevertToOriginal),
            ] {
                if let Some(log) = ui
                    .add_enabled(
                        !self.busy() && self.staging.can_restore(action),
                        egui::Button::new(label),
                    )
                    .podxt_command(PodxtAction::locker_history(action))
                {
                    log.record(if self.staging.restore(action) {
                        self.status.clear();
                        Disposition::Applied
                    } else {
                        Disposition::NoOp
                    });
                }
            }
            let complete = snapshot.library.len() == 299;
            if let Some(log) = ui
                .add_enabled(attachment.is_some(), egui::Button::new("Backup Device…"))
                .podxt_command(PodxtAction::SaveDeviceBackup)
                && let Some(attachment) = attachment.cloned()
            {
                let ctx = ui.ctx().clone();
                diagnostics::pick_with_log(
                    services,
                    ui.ctx(),
                    log,
                    PickRequest::SaveTone {
                        name: "PODxt Live Backup.l6b".into(),
                    },
                    move |editor, path, _, log| {
                        let live = &mut editor.live;
                        if live.device.as_ref() == Some(&attachment) {
                            live.begin_locker_transaction(
                                Transaction::Backup(path),
                                log.clone(),
                                &ctx,
                            );
                        } else {
                            live.locker.blocked(log.clone());
                        }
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
                ("Get Bundle…", PodxtAction::SaveCurrentLockerBundle, "l6b"),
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

    fn device_tree(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Snapshot,
        editor: &edit::LiveEditor,
    ) -> Option<Location> {
        let mut activate = None;
        let mut clicks =
            crate::editor::shell::LibrarianClicks::new(ui.ctx(), ui.id().with("device-click"));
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
                            let draft = editor.draft(slot);
                            let name = self.staging.cached_name(slot).map_or_else(
                                || draft.map_or_else(|| raw.name(), TonePayload::name),
                                str::to_owned,
                            );
                            let suffix = if staged.is_some() {
                                " ! · staged"
                            } else if draft.is_some() {
                                " !"
                            } else {
                                ""
                            };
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
                                    "Drop here to stage changes for {}. Use Save selected tones to export a file.",
                                    slot.slot_name()
                                ));
                            diagnostics::drag_start(&response, PodxtAction::StartLockerDeviceDrag);
                            if response.drag_started() {
                                let slots: Vec<_> = if self.selected_slots.contains(&slot.address())
                                {
                                    self.ordered_drag_slots()
                                } else {
                                    vec![slot]
                                };
                                match slots
                                    .iter()
                                    .map(|&source| self.tone(source, snapshot))
                                    .collect::<Result<Vec<_>, _>>()
                                {
                                    Ok(tones) => {
                                        response.dnd_set_drag_payload(Drag::Device(slots, tones))
                                    }
                                    Err(error) => self.remember(Err(error), ""),
                                }
                            }
                            if let Some(input) = diagnostics::click_input(&response) {
                                let old = self.selected;
                                self.selected_bank = None;
                                let modifiers = ui.input(|input| input.modifiers);
                                if clicks.double_click(&response, slot.address())
                                    && !modifiers.command
                                    && !modifiers.shift
                                {
                                    activate = Some(slot);
                                }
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
                                    self.selected_order = Location::all(&[slot.kind()])
                                        .filter(|item| {
                                            self.selected_slots.contains(&item.address())
                                        })
                                        .map(Location::address)
                                        .collect();
                                } else {
                                    if !modifiers.command {
                                        self.selected_slots.clear();
                                        self.selected_order.clear();
                                    }
                                    if self.selected_slots.insert(slot.address()) {
                                        self.selected_order.push(slot.address());
                                    } else {
                                        self.selected_slots.remove(&slot.address());
                                        self.selected_order
                                            .retain(|address| *address != slot.address());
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
                            if response.dnd_hover_payload::<Drag>().is_some()
                                || response.dnd_hover_payload::<TreeDrag>().is_some()
                            {
                                DropPosition::of(&response).paint(ui, response.rect);
                            }
                            if let Some(payload) = release_payload::<Drag>(&response) {
                                let operation = diagnostics::operation(ui.ctx());
                                let input = PodxtCommandInput::Pointer;
                                let direction = match payload.as_ref() {
                                    Drag::Device(..) | Drag::DeviceBank(..) => {
                                        PodxtDropDirection::DeviceToDevice
                                    }
                                    Drag::File(_) => PodxtDropDirection::FileToDevice,
                                };
                                if self.syncing() || !ui.is_enabled() {
                                    operation.podxt_drop(direction, input, Disposition::Blocked);
                                    continue;
                                }
                                operation.podxt_drop(direction, input, Disposition::Accepted);
                                let result = match payload.as_ref() {
                                    Drag::Device(from, tones) => {
                                        let copy = ui.input(|input| input.modifiers.command);
                                        match (DropPosition::of(&response), copy) {
                                            (DropPosition::On, false) => self.staging.swap_group(
                                                from,
                                                slot,
                                                &snapshot.library,
                                            ),
                                            (DropPosition::On, true) => self.staging.drop_tones(
                                                tones,
                                                slot,
                                                &snapshot.library,
                                            ),
                                            (edge, false) => self.staging.reorder_group(
                                                from,
                                                slot,
                                                matches!(edge, DropPosition::After),
                                                &snapshot.library,
                                            ),
                                            (_, true) => {
                                                Err("Drop copies onto a device row.".into())
                                            }
                                        }
                                    }
                                    Drag::DeviceBank(..) => {
                                        Err("Drop a bank onto a bank heading.".into())
                                    }
                                    Drag::File(path) => {
                                        let bytes = read_file(path);
                                        bytes.and_then(|bytes| {
                                            match PodTone::parse(bytes.clone()) {
                                                Ok(tone) => self.revise_marked(slot, &tone, snapshot),
                                                Err(_) => {
                                                    let bundle = PodBundleLibrary::parse(bytes)
                                                        .map_err(|error| error.detail())?;
                                                    let log = CommandLog::begin(ui.ctx(), PodxtAction::StageDeviceBundle)
                                                        .with_input(PodxtCommandInput::Pointer);
                                                    self.bundle_pending = Some((bundle, log));
                                                    Ok(())
                                                }
                                            }
                                        })
                                    }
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
                            if let Some(payload) = release_payload::<TreeDrag>(&response) {
                                let log = CommandLog::begin(
                                    ui.ctx(),
                                    PodxtAction::SendDeviceSelectionFromBrowser,
                                )
                                .with_input(PodxtCommandInput::Pointer);
                                if self.syncing() || !ui.is_enabled() {
                                    log.finish(Disposition::Blocked);
                                } else {
                                    let result = payload.tones().and_then(|tones| {
                                        self.staging.drop_tones(&tones, slot, &snapshot.library)
                                    });
                                    log.result(result.is_ok());
                                    self.remember(result, "Staged for Sync.");
                                }
                            }
                        }
                    });
                    let heading = heading.interact(egui::Sense::click_and_drag())
                        .on_hover_text("Export a bank by dragging it to the file browser.");
                    diagnostics::drag_start(&heading, PodxtAction::StartLockerDeviceDrag);
                    if heading.drag_started() {
                        let result = Location::all(&[bank])
                            .map(|slot| self.tone(slot, snapshot))
                            .collect::<Result<Vec<_>, _>>()
                            .and_then(|tones| {
                                variax_workbench::pod_preset::pod_bundle_from_tones(
                                    false,
                                    &[(bank.name(), tones)],
                                )
                                .map_err(|error| error.detail())
                            });
                        match result {
                            Ok(bundle) => heading.dnd_set_drag_payload(Drag::DeviceBank(bank, bundle)),
                            Err(error) => self.remember(Err(error), ""),
                        }
                    }
                    if let Some(payload) = release_payload::<Drag>(&heading) {
                        let operation = diagnostics::operation(ui.ctx());
                        let direction = if matches!(payload.as_ref(), Drag::File(_)) { PodxtDropDirection::FileToDevice } else { PodxtDropDirection::DeviceToDevice };
                        let input = PodxtCommandInput::Pointer;
                        if self.syncing() || !ui.is_enabled() {
                            operation.podxt_drop(direction, input, Disposition::Blocked);
                        } else {
                            let result = match payload.as_ref() {
                                Drag::DeviceBank(source, _) => self.staging.drop_device_bank(*source, bank),
                                Drag::File(path) => read_file(path).and_then(|bytes| {
                                    let bundle = PodBundleLibrary::parse(bytes).map_err(|error| error.detail())?;
                                    let log = CommandLog::begin(ui.ctx(), PodxtAction::StageDeviceBundle).with_input(input);
                                    self.bundle_pending = Some((bundle, log));
                                    Ok(())
                                }),
                                Drag::Device(..) => Err("Drop a tone onto a device row.".into()),
                            };
                            operation.podxt_drop(direction, input, if result.is_ok() { Disposition::Applied } else { Disposition::Failed });
                            self.remember(result, "Drop received.");
                        }
                    }
                    if let Some(payload) = release_payload::<TreeDrag>(&heading) {
                        let log = CommandLog::begin(
                            ui.ctx(),
                            PodxtAction::SendDeviceSelectionFromBrowser,
                        )
                        .with_input(PodxtCommandInput::Pointer);
                        if self.syncing() || !ui.is_enabled() {
                            log.finish(Disposition::Blocked);
                        } else {
                            let result = payload.banks().and_then(|banks| {
                                self.staging.drop_banks(
                                    &payload.library,
                                    &banks,
                                    bank,
                                    &snapshot.library,
                                )
                            });
                            log.result(result.is_ok());
                            self.remember(result, "Staged for Sync.");
                        }
                    }
                    heading.context_menu(|ui| {
                        if let Some(log) = ui
                            .button("Select bank")
                            .podxt_command(PodxtAction::SelectDeviceLockerBank)
                        {
                            self.selected_bank = Some(bank);
                            self.selected = None;
                            self.selected_slots.clear();
                            self.selected_order.clear();
                            log.result(true);
                            ui.close();
                        }
                    });
                }
            });
        clicks.finish(ui.ctx());
        activate
    }

    pub(super) fn record_rename_discard(&mut self, input: PodxtCommandInput) {
        self.rename_slot = None;
        if let Some(log) = self.rename_log.take() {
            log.finish(Disposition::Cancelled);
        }
        if let Some(operation) = self.rename_draft.take() {
            operation.podxt_command(PodxtAction::DiscardTextDraft, input, Disposition::Applied);
        }
    }

    fn setup_action(
        &mut self,
        slot: Location,
        snapshot: &Snapshot,
        raise_editor: bool,
        log: CommandLog,
    ) -> Option<Document> {
        match self.tone(slot, snapshot) {
            Ok(tone) => Some(Document::ApplySetup {
                tone,
                raise_editor,
                log,
            }),
            Err(error) => {
                self.status = error;
                log.result(false);
                None
            }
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
        if self.selected_slots.len() > 1 {
            if let Some(slot) = self.first_clipboard_slot() {
                ui.horizontal_wrapped(|ui| self.clipboard_actions(ui, snapshot, files, slot));
            }
            return;
        }
        let Some(slot) = self.selected.filter(|_| self.selected_slots.len() == 1) else {
            return;
        };
        let Ok(payload) = self.payload(slot, snapshot) else {
            return;
        };
        let Ok(tone) = self.tone(slot, snapshot) else {
            return;
        };
        ui.label(format!(
            "PODxt Live slot: {} · {} · {}",
            slot.slot_name(),
            self.staging
                .cached_name(slot)
                .map_or_else(|| payload.name(), str::to_owned),
            pod_variax_link(payload.as_bytes()).label
        ));
        ui.horizontal_wrapped(|ui| {
            if slot.kind() != BankKind::Tones
                && let Some(log) = ui
                    .button("Apply setup to current tone")
                    .podxt_command(PodxtAction::ApplyLockerSetup)
            {
                action.open = self.setup_action(slot, snapshot, true, log);
            }
            if let Some(log) = ui
                .button("Open PODxt copy in editor")
                .podxt_command(PodxtAction::OpenDeviceCopy)
            {
                match self.tone(slot, snapshot) {
                    Ok(tone) => action.open = Some(Document::Device(slot, tone, log)),
                    Err(error) => {
                        log.result(false);
                        self.status = error;
                    }
                }
            }
            self.clipboard_actions(ui, snapshot, files, slot);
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
        let mut opened_rename = false;
        if let Some(log) = ui
            .add_enabled(
                !self.syncing() && slot.kind() != BankKind::AmpSetups,
                egui::Button::new("Rename"),
            )
            .podxt_command(PodxtAction::StageSlotRename)
        {
            self.new_name = tone.name().to_owned();
            self.rename_slot = Some(slot);
            self.rename_draft = None;
            self.status.clear();
            log.record(Disposition::Queued);
            self.rename_log = Some(log);
            opened_rename = true;
        }
        if self.rename_slot == Some(slot) {
            let modal =
                egui::Modal::new(egui::Id::new("podxt-locker-rename")).show(ui.ctx(), |ui| {
                    ui.heading("Rename");
                    ui.label("Enter a new name for the tone:");
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.new_name)
                            .id(egui::Id::new("podxt-locker-rename-input")),
                    );
                    if opened_rename {
                        response.request_focus();
                    }
                    if response.changed() {
                        self.rename_draft = (self.new_name != tone.name())
                            .then(|| diagnostics::operation(ui.ctx()));
                    }
                    if !self.status.is_empty() {
                        ui.label(&self.status);
                    }
                    ui.horizontal(|ui| {
                        let cancel = ui.button("Cancel").clicked();
                        let accept = ui.button("OK").podxt_command(PodxtAction::StageSlotRename);
                        (cancel, accept)
                    })
                    .inner
                });
            let dismissed = modal.should_close();
            let (cancel, accept) = modal.inner;
            if let Some(log) = accept {
                let result = self.staging.rename(slot, &self.new_name, &snapshot.library);
                log.result(result.is_ok());
                if result.is_ok() {
                    self.rename_slot = None;
                    self.rename_draft = None;
                    if let Some(open_log) = self.rename_log.take() {
                        open_log.finish(Disposition::Applied);
                    }
                }
                self.remember(result, "Rename staged for Sync.");
            } else if cancel || dismissed {
                self.record_rename_discard(PodxtCommandInput::Other);
            }
        }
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

    fn first_clipboard_slot(&self) -> Option<Location> {
        let address = self
            .selected_order
            .iter()
            .copied()
            .find(|address| self.selected_slots.contains(address))
            .or_else(|| self.selected_slots.first().copied())?;
        Location::all(&BankKind::ALL).find(|slot| slot.address() == address)
    }

    fn ordered_drag_slots(&self) -> Vec<Location> {
        let mut addresses = self.selected_order.clone();
        for address in &self.selected_slots {
            if !addresses.contains(address) {
                addresses.push(*address);
            }
        }
        addresses
            .into_iter()
            .filter(|address| self.selected_slots.contains(address))
            .filter_map(|address| {
                Location::all(&BankKind::ALL).find(|slot| slot.address() == address)
            })
            .collect()
    }

    fn clipboard_actions(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &Snapshot,
        files: &mut FileBrowser,
        slot: Location,
    ) {
        if let Some(log) = ui
            .button("Copy device tone")
            .podxt_command(PodxtAction::CopyDeviceTone)
        {
            let result = self.tone(slot, snapshot);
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
            let result = self.revise_marked(slot, &tone, snapshot);
            log.result(result.is_ok());
            self.remember(result, &format!("Changes staged for {}.", slot.slot_name()));
        }
    }

    fn confirm_bundle(&mut self, ctx: &egui::Context, snapshot: &Snapshot) -> Option<Document> {
        let (bundle, log) = self.bundle_pending.take()?;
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
                    self.staging.replace_staged(staged);
                    if let Some(slot) = snapshot.channel
                        && let Some(tone) = self.staging.slots.get(&slot.address())
                    {
                        let log = log.child(PodxtAction::AuditionConnectedLockerTone);
                        match variax_workbench::podxt_edit_buffer::send_admission() {
                            Ok(()) => {
                                return Some(Document::BundleAudition(tone.candidate.clone(), log));
                            }
                            Err(reason) => {
                                log.finish(Disposition::Blocked);
                                self.finish_bundle_audition(Err(reason.into()));
                                return None;
                            }
                        }
                    }
                    self.finish_bundle_audition(Ok(()));
                }
                Err(error) => self.status = error,
            }
        } else {
            self.bundle_pending = Some((bundle, log));
        }
        None
    }

    pub(super) fn finish_bundle_audition(&mut self, result: Result<(), String>) {
        self.offer_bundle_sync = true;
        self.status = match result {
            Ok(()) => "Bundle staged. Use Sync modified slots to write the changes.".into(),
            Err(error) => format!("Bundle staged. Working-buffer audition: {error}"),
        };
    }

    fn confirm_bundle_sync(&mut self, ctx: &egui::Context) {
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
            let slots = self.staging.modified_slots(|_| true);
            self.pending_sync = Some(PendingSync {
                direction: SyncDirection::Write,
                slots,
                log,
            });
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

    fn sync(&mut self, ui: &mut egui::Ui, view: View<'_>, action: &mut Actions) {
        let View {
            snapshot,
            editor,
            idle,
            attachment,
            ..
        } = view;
        let ready = idle && attachment.is_some();
        if let Some(worker) = &self.worker {
            let count = worker.progress.load(Ordering::Acquire);
            ui.label(format!(
                "PODxt transaction in progress · {count} slots read"
            ));
            if ui
                .add_enabled(!worker.cancelled(), egui::Button::new("Cancel"))
                .podxt_cancelled(PodxtAction::CancelSync)
            {
                worker.cancel();
            }
            return;
        }
        let modified: Vec<_> = SyncCopies {
            locker: self,
            editor,
        }
        .modified_items(Location::all(&BankKind::ALL))
        .map(|(slot, _)| slot)
        .collect();
        if modified.is_empty() {
            return;
        }
        let write_approved = hardware_gates::podxt_replacement_store_approved();
        ui.separator();
        ui.label(format!("{} modified device slots", modified.len()));
        if !write_approved {
            ui.label(hardware_gates::PODXT_STORE_APPROVAL_REQUIRED);
        }
        let selected: Vec<_> = modified
            .iter()
            .copied()
            .filter(|slot| {
                self.selected_slots.contains(&slot.address())
                    || self.selected_bank == Some(slot.kind())
            })
            .collect();
        ui.horizontal_wrapped(|ui| {
            if let Some(log) = ui
                .add_enabled(ready && !self.syncing(), egui::Button::new("Sync…"))
                .podxt_command(PodxtAction::QueueSync)
            {
                self.checklist = Some((modified.iter().map(|slot| slot.address()).collect(), log));
            }
            for (direction, label, command, enabled) in [
                (
                    SyncDirection::Write,
                    "Write to device…",
                    PodxtAction::QueueSelectedSlot,
                    write_approved,
                ),
                (
                    SyncDirection::Revert,
                    "Read unmodified from device…",
                    PodxtAction::RevertSelectedSlot,
                    true,
                ),
            ] {
                if let Some(log) = ui
                    .add_enabled(
                        ready && enabled && !selected.is_empty() && !self.syncing(),
                        egui::Button::new(label),
                    )
                    .podxt_command(command)
                {
                    self.pending_sync = Some(PendingSync {
                        direction,
                        slots: selected.clone(),
                        log,
                    });
                }
            }
        });

        if let Some((mut checked, log)) = self.checklist.take() {
            let modal =
                egui::Modal::new(egui::Id::new("podxt-sync-checklist")).show(ui.ctx(), |ui| {
                    ui.heading("Sync");
                    egui::ScrollArea::vertical()
                        .max_height(250.0)
                        .show(ui, |ui| {
                            for slot in &modified {
                                let mut include = checked.contains(&slot.address());
                                let payload = self.staged(*slot).or_else(|| editor.draft(*slot));
                                let name = payload.expect("modified slot has a candidate").name();
                                if ui
                                    .checkbox(
                                        &mut include,
                                        format!("{} · {name}", slot.slot_name()),
                                    )
                                    .changed()
                                {
                                    diagnostics::record(
                                        ui.ctx(),
                                        PodxtAction::ToggleSyncSlot,
                                        Disposition::Applied,
                                    );
                                    if include {
                                        checked.insert(slot.address());
                                    } else {
                                        checked.remove(&slot.address());
                                    }
                                }
                            }
                        });
                    let write = ui
                        .add_enabled(
                            write_approved && !checked.is_empty(),
                            egui::Button::new("Write selected to PODxt Live"),
                        )
                        .podxt_command(PodxtAction::QueueSelectedSlot);
                    let revert = ui
                        .add_enabled(
                            !checked.is_empty(),
                            egui::Button::new("Read unmodified selected from PODxt Live"),
                        )
                        .podxt_command(PodxtAction::RevertStagedSlots);
                    let cancel = ui.button("Cancel").podxt_cancelled(PodxtAction::CancelSync);
                    (write, revert, cancel)
                });
            let dismissed = modal.should_close();
            let (write, revert, cancel) = modal.inner;
            if let (Some(direction), Some(command)) = match (write, revert) {
                (Some(command), _) => (Some(SyncDirection::Write), Some(command)),
                (_, Some(command)) => (Some(SyncDirection::Revert), Some(command)),
                _ => (None, None),
            } {
                log.result(true);
                self.pending_sync = Some(PendingSync {
                    direction,
                    slots: modified
                        .into_iter()
                        .filter(|slot| checked.contains(&slot.address()))
                        .collect(),
                    log: command,
                });
            } else if cancel || dismissed {
                log.finish(Disposition::Cancelled);
            } else {
                self.checklist = Some((checked, log));
            }
            return;
        }

        let Some(pending) = self.pending_sync.take() else {
            return;
        };
        let writing = matches!(pending.direction, SyncDirection::Write);
        let modal = egui::Modal::new(egui::Id::new("podxt-sync-overwrite")).show(ui.ctx(), |ui| {
            ui.heading("Overwrite");
            ui.label(if writing {
                format!(
                    "Write {} modified slots to the PODxt Live, replacing the stored slots?",
                    pending.slots.len()
                )
            } else {
                format!(
                    "Overwrite {} modified slots with the contents of the PODxt Live?",
                    pending.slots.len()
                )
            });
            ui.horizontal(|ui| {
                let no = ui.button("No").podxt_cancelled(PodxtAction::CancelSync);
                let confirm = ui
                    .add_enabled(
                        ready && (!writing || write_approved),
                        egui::Button::new("Yes"),
                    )
                    .podxt_command(if writing {
                        PodxtAction::StoreSyncSlot
                    } else {
                        pending.log.action
                    });
                (no, confirm)
            })
            .inner
        });
        let dismissed = modal.should_close();
        let (cancel, confirmation) = modal.inner;
        if let Some(log) = confirmation {
            if writing {
                let prepared =
                    self.staging
                        .prepare_selected(&snapshot.library, &pending.slots, |slot| {
                            editor.draft(slot)
                        });
                let prepare = log.child(PodxtAction::PrepareSyncSlot);
                prepare.result(prepared.is_ok());
                match prepared {
                    Ok(prepared) => {
                        pending.log.result(true);
                        action.transaction = Some((
                            Transaction::Store {
                                prepared,
                                current: None,
                            },
                            log,
                        ));
                    }
                    Err(error) => {
                        pending.log.result(false);
                        log.result(false);
                        self.status = error;
                    }
                }
            } else {
                pending.log.result(true);
                action.transaction = Some((Transaction::Revert(pending.slots), log));
            }
        } else if cancel || dismissed {
            pending.log.finish(Disposition::Cancelled);
        } else {
            self.pending_sync = Some(pending);
        }
    }
}

#[cfg(test)]
mod tests;
