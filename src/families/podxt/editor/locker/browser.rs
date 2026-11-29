use super::{selected_export::SelectedExport, *};
use diagnostics::CommandLog;
use pod_preset::{PodBundleLibrary, ToneError};
use std::{collections::BTreeSet, path::Path};

type Item = (usize, Option<usize>);

#[derive(Clone)]
struct TreeDrag(Vec<Item>);

#[derive(Clone, Copy)]
enum Confirm {
    Delete,
    Unlock,
    Close,
}

pub(in super::super) struct Browser {
    pub(in super::super) library: PodBundleLibrary,
    source: Option<PathBuf>,
    selection: BTreeSet<Item>,
    anchor: Option<Item>,
    name: String,
    confirm: Option<(Confirm, CommandLog)>,
    saved_and_closed: bool,
    status: String,
}

impl Browser {
    pub(super) fn new(library: PodBundleLibrary, source: Option<PathBuf>) -> Self {
        Self {
            library,
            source,
            selection: BTreeSet::new(),
            anchor: None,
            name: String::new(),
            confirm: None,
            saved_and_closed: false,
            status: String::new(),
        }
    }

    pub(in super::super) fn dirty(&self) -> bool {
        self.source.is_none() || self.library.is_dirty()
    }

    pub(in super::super) fn single(&self) -> Option<Item> {
        (self.selection.len() == 1).then(|| *self.selection.first().expect("one selected item"))
    }

    fn report<T>(&mut self, result: Result<T, ToneError>, log: CommandLog) -> Option<T> {
        log.result(result.is_ok());
        match result {
            Ok(value) => {
                self.status.clear();
                Some(value)
            }
            Err(error) => {
                self.status = error.detail();
                None
            }
        }
    }

    fn rows(&self) -> Vec<(Item, String)> {
        let mut rows = Vec::new();
        for bank in 0..self.library.bank_count() {
            rows.push((
                (bank, None),
                self.library.bank_name(bank).unwrap_or_default().into(),
            ));
            for slot in 0..self.library.preset_count(bank).unwrap_or_default() {
                if let Some(name) = self.library.tone_name(bank, slot) {
                    rows.push(((bank, Some(slot)), name.into()));
                }
            }
        }
        rows
    }

    fn tree(&mut self, ui: &mut egui::Ui) {
        let rows = self.rows();
        let mut drop = None;
        egui::ScrollArea::vertical()
            .max_height(240.0)
            .show(ui, |ui| {
                for (index, &(item, ref name)) in rows.iter().enumerate() {
                    let label = if item.1.is_some() {
                        format!("    {name}")
                    } else {
                        name.clone()
                    };
                    let response = ui
                        .selectable_label(self.selection.contains(&item), label)
                        .interact(egui::Sense::click_and_drag());
                    if let Some(log) = response
                        .clone()
                        .podxt_command(PodxtAction::SelectLibraryItem)
                    {
                        let modifiers = ui.input(|input| input.modifiers);
                        let start = self
                            .anchor
                            .and_then(|anchor| rows.iter().position(|row| row.0 == anchor));
                        if modifiers.shift
                            && let Some(start) = start
                        {
                            self.selection = rows[start.min(index)..=start.max(index)]
                                .iter()
                                .map(|row| row.0)
                                .collect();
                        } else {
                            if !modifiers.command {
                                self.selection.clear();
                            }
                            if !self.selection.insert(item) {
                                self.selection.remove(&item);
                            }
                            self.anchor = Some(item);
                        }
                        self.name.clone_from(name);
                        log.result(true);
                    }
                    diagnostics::drag_start(&response, PodxtAction::MoveLibraryItem);
                    if response.drag_started() {
                        let selection = if self.selection.contains(&item) {
                            self.selection.iter().copied().collect()
                        } else {
                            vec![item]
                        };
                        response.dnd_set_drag_payload(TreeDrag(selection));
                    }
                    if let Some(source) = response.dnd_release_payload::<TreeDrag>() {
                        drop = Some((source, item));
                    }
                }
            });
        if let Some((from, to)) = drop {
            let log = CommandLog::begin(ui.ctx(), PodxtAction::MoveLibraryItem)
                .with_input(PodxtCommandInput::Pointer);
            let tones: Vec<_> = from
                .0
                .iter()
                .filter_map(|&(bank, slot)| Some((bank, slot?)))
                .collect();
            let result = match to {
                (bank, Some(slot)) if !tones.is_empty() => {
                    self.library.swap_selected_tones(&tones, (bank, slot))
                }
                (bank, None) if !tones.is_empty() => self.library.move_selected_tones(&tones, bank),
                (target, None) => match from.0.as_slice() {
                    [(bank, None)] => self.library.move_folder(*bank, target),
                    _ => Err(ToneError::format("Select one folder to reorder.")),
                },
                _ => Err(ToneError::format("Choose a matching tone or folder.")),
            };
            if self.report(result, log).is_some() {
                self.selection.clear();
                self.anchor = None;
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        clipboard: &mut Option<PodTone>,
        export: &mut Option<SelectedExport>,
    ) -> (bool, Option<Document>) {
        if self.saved_and_closed {
            return (true, None);
        }
        let mut document = None;
        let mut open = true;
        let mut close = false;
        let title = if self.library.is_collection() {
            "Collection browser"
        } else {
            "Bundle browser"
        };
        egui::Window::new(title)
            .id(ui.id().with("podxt-library-browser"))
            .open(&mut open)
            .show(ui.ctx(), |ui| {
                if let Some(path) = &self.source {
                    ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                }
                self.tree(ui);
                self.actions(ui, services, clipboard, export, &mut document);
                if !self.status.is_empty() {
                    ui.label(&self.status);
                }
            });
        if !open && self.confirm.is_none() {
            let log = CommandLog::begin(ui.ctx(), PodxtAction::CloseLibraryBrowser)
                .with_input(PodxtCommandInput::Pointer);
            if self.dirty() {
                self.confirm = Some((Confirm::Close, log));
            } else {
                log.result(true);
                close = true;
            }
        }
        if let Some((confirm, log)) = self.confirm.take() {
            close |= self.confirmation(ui.ctx(), services, confirm, log);
        }
        (close, document)
    }

    fn actions(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        clipboard: &mut Option<PodTone>,
        export: &mut Option<SelectedExport>,
        document: &mut Option<Document>,
    ) {
        let single = self.single();
        let only_tone = single.and_then(|(bank, slot)| Some((bank, slot?)));
        let selected = only_tone.and_then(|(bank, slot)| self.library.tone(bank, slot).ok());
        ui.horizontal_wrapped(|ui| {
            if let Some(tone) = &selected {
                for (label, action) in [
                    ("Preview", PodxtAction::PreviewLibraryTone),
                    ("Edit copy", PodxtAction::OpenLockerFile),
                ] {
                    if let Some(log) = ui.button(label).podxt_command(action) {
                        *document = Some(Document::LibraryTone(tone.clone(), log));
                    }
                }
                if let Some(log) = ui
                    .button("Copy tone")
                    .podxt_command(PodxtAction::CopyLibraryTone)
                {
                    *clipboard = Some(tone.clone());
                    log.result(true);
                }
            }
            if let (Some(tone), Some((bank, slot))) = (clipboard.as_ref(), single)
                && (slot.is_some() || self.library.membership_editable(bank))
                && let Some(log) = ui
                    .button("Paste tone")
                    .podxt_command(PodxtAction::PasteLibraryTone)
            {
                let result = if let Some(slot) = slot {
                    self.library.copy_tone_to(bank, slot, tone)
                } else {
                    self.library.insert_tone(
                        bank,
                        self.library.preset_count(bank).unwrap_or_default(),
                        tone,
                    )
                };
                self.report(result, log);
            }
            if let Some(log) = ui
                .button("Save copy…")
                .podxt_command(PodxtAction::SaveLibraryCopy)
            {
                self.save(ui.ctx(), services, log, false);
            }
            if let Some(log) = ui
                .button("Export HTML…")
                .podxt_command(PodxtAction::ExportFileToneList)
            {
                let library = self.library.clone();
                diagnostics::pick_with_log(
                    services,
                    ui.ctx(),
                    log,
                    PickRequest::SaveWorkbenchFile {
                        name: "PODxt library.html".into(),
                        extension: "html".into(),
                    },
                    move |editor, path, _, log| {
                        let result = library.save_html(&path);
                        if let Some(browser) = &mut editor.locker.files.browser {
                            browser.report(result, log.clone());
                        }
                    },
                );
            }
            let mut tones = self
                .selection
                .iter()
                .filter_map(|&(bank, slot)| self.library.tone(bank, slot?).ok())
                .peekable();
            if export.is_none()
                && tones.peek().is_some()
                && let Some(log) = ui
                    .button("Save selected tones…")
                    .podxt_command(PodxtAction::SaveSelectedLockerTones)
            {
                *export = Some(SelectedExport::new(tones.collect(), log));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if (self.library.is_collection()
                || single.is_some_and(|(_, slot)| {
                    slot.is_some()
                        && selected
                            .as_ref()
                            .is_some_and(|tone| tone.container() != ContainerKind::L6as)
                }))
                && ui.text_edit_singleline(&mut self.name).changed()
            {
                diagnostics::record(
                    ui.ctx(),
                    PodxtAction::RenameLibraryItem,
                    Disposition::Accepted,
                );
            }
            if self.library.is_collection()
                && let Some(log) = ui
                    .button("New folder")
                    .podxt_command(PodxtAction::AddLibraryFolder)
            {
                let name = if self.name.is_empty() {
                    "New Folder"
                } else {
                    &self.name
                };
                let result = self.library.add_folder(name);
                self.report(result, log);
            }
            if let Some((bank, slot)) = single
                && slot.map_or(self.library.membership_editable(bank), |_| {
                    selected
                        .as_ref()
                        .is_some_and(|tone| tone.container() != ContainerKind::L6as)
                })
                && let Some(log) = ui
                    .button("Rename")
                    .podxt_command(PodxtAction::RenameLibraryItem)
            {
                let result = if let Some(slot) = slot {
                    self.library.rename_library_tone(bank, slot, &self.name)
                } else {
                    self.library.rename_folder(bank, &self.name)
                };
                self.report(result, log);
            }
            if !self.selection.is_empty()
                && self.library.is_collection()
                && let Some(log) = ui
                    .button("Delete selected…")
                    .podxt_command(PodxtAction::DeleteLibraryItems)
            {
                self.confirm = Some((Confirm::Delete, log));
            }
            if !self.library.is_collection()
                && let Some(log) = ui
                    .button("Unlock…")
                    .podxt_command(PodxtAction::UnlockLibrary)
            {
                self.confirm = Some((Confirm::Unlock, log));
            }
        });
    }

    fn confirmation(
        &mut self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
        confirm: Confirm,
        log: CommandLog,
    ) -> bool {
        let (text, yes) = match confirm {
            Confirm::Delete => ("Delete the selected items?", "Delete"),
            Confirm::Unlock => (
                "Convert this bundle to a collection? A collection cannot be sent as a device bundle.",
                "Convert",
            ),
            Confirm::Close => ("Save changes to this library before closing?", "Save"),
        };
        let modal = egui::Modal::new(egui::Id::new("podxt-library-confirm")).show(ctx, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                let yes = diagnostics::click_input(&ui.button(yes)).is_some();
                let discard = matches!(confirm, Confirm::Close)
                    && diagnostics::click_input(&ui.button("Discard")).is_some();
                let cancel = diagnostics::click_input(&ui.button("Cancel")).is_some();
                (yes, discard, cancel)
            })
            .inner
        });
        let (yes, discard, cancel) = modal.inner;
        if discard {
            log.result(true);
            return true;
        }
        if cancel || modal.should_close() {
            log.record(Disposition::Cancelled);
            if matches!(confirm, Confirm::Close) {
                diagnostics::record(ctx, PodxtAction::CancelLibraryClose, Disposition::Applied);
            }
        } else if yes {
            match confirm {
                Confirm::Delete => {
                    let result = self
                        .library
                        .delete_library_items(self.selection.iter().copied());
                    if let Some(locked) = self.report(result, log) {
                        self.selection.clear();
                        self.anchor = None;
                        if locked > 0 {
                            self.status = format!("{locked} locked items were kept.");
                        }
                    }
                }
                Confirm::Unlock => {
                    let result = self.library.unlock();
                    self.report(result, log);
                }
                Confirm::Close => self.save(ctx, services, log, true),
            }
        } else {
            self.confirm = Some((confirm, log));
        }
        false
    }

    pub(in super::super) fn save(
        &self,
        ctx: &egui::Context,
        services: &mut EditorServices<'_>,
        log: CommandLog,
        close: bool,
    ) {
        let library = self.library.clone();
        let ext = if library.is_collection() {
            "l6c"
        } else {
            "l6b"
        };
        let name = self
            .source
            .as_deref()
            .and_then(Path::file_stem)
            .map_or_else(|| "PODxt Library".into(), |name| name.to_string_lossy());
        let name = format!("{name}.{ext}");
        diagnostics::pick_with_log(
            services,
            ctx,
            log,
            PickRequest::SaveWorkbenchFile {
                name,
                extension: ext.into(),
            },
            move |editor, path, _, log| {
                if let Some(browser) = &mut editor.locker.files.browser {
                    let result = library.save_copy(&path);
                    if browser.report(result, log.clone()).is_some()
                        && browser.library.as_bytes() == library.as_bytes()
                    {
                        browser.source = Some(path);
                        browser.library.note_saved();
                        browser.saved_and_closed = close;
                    }
                }
            },
        );
    }
}
