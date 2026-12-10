use super::*;
use diagnostics::{PodxtCommandInput, PodxtSelection};
use line6_devices::{
    backup::LoadedPodxt,
    family::podxt::{BankKind, Location},
};
use pod_preset::{ContainerKind, PodTone};
use variax_workbench::session_log::Disposition;
#[cfg(feature = "usb")]
use variax_workbench::session_log::PodxtDropDirection;
use variax_workbench::ui::theme;

pub(super) mod browser;
mod selected_export;

const TITLE: &str = "Tone Locker";
const INITIAL_SIZE: [f32; 2] = [840.0, 560.0];
const MIN_SIZE: [f32; 2] = [620.0, 340.0];

pub(super) enum Document {
    File(PathBuf, Vec<u8>, diagnostics::CommandLog),
    LibraryTone(PodTone, diagnostics::CommandLog),
    BassMember(Vec<u8>, diagnostics::CommandLog),
    Backup(Location, PodTone, diagnostics::CommandLog),
    #[cfg(feature = "usb")]
    Device(Location, PodTone, diagnostics::CommandLog),
    #[cfg(feature = "usb")]
    BundleAudition(
        line6_devices::family::podxt::TonePayload,
        diagnostics::CommandLog,
    ),
    #[cfg(feature = "usb")]
    ApplySetup {
        tone: PodTone,
        raise_editor: bool,
        log: diagnostics::CommandLog,
    },
}

impl Document {
    pub(super) fn raises_editor(&self) -> bool {
        let log = match self {
            Self::File(_, _, log)
            | Self::LibraryTone(_, log)
            | Self::BassMember(_, log)
            | Self::Backup(_, _, log) => log,
            #[cfg(feature = "usb")]
            Self::Device(_, _, log) => log,
            #[cfg(feature = "usb")]
            Self::BundleAudition(..) => return false,
            #[cfg(feature = "usb")]
            Self::ApplySetup { raise_editor, .. } => return *raise_editor,
        };
        !matches!(
            log.action,
            PodxtAction::AuditionLockerFile
                | PodxtAction::AuditionBackupCopy
                | PodxtAction::AuditionDeviceCopy
                | PodxtAction::PreviewLibraryTone
        )
    }
}

#[derive(Default)]
pub(super) struct LockerWindow {
    open: bool,
    focus: bool,
    toolbar_id: Option<egui::Id>,
    pub(super) files: FileBrowser,
    backup_slot: Option<Location>,
    #[cfg(feature = "usb")]
    drag: Option<PodxtDropDirection>,
}

impl LockerWindow {
    pub(super) fn set_visible(&mut self, visible: bool) {
        self.open = visible;
        self.focus = visible;
    }

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let button = ui.button(TITLE).on_hover_text(
            "Browse local files and PODxt Live banks. CustomTone was a separate online service.",
        );
        self.toolbar_id = Some(button.id);
        if button.podxt_clicked(PodxtAction::OpenToneLocker) {
            self.set_visible(true);
        }
        button
    }

    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
        #[cfg(feature = "usb")] live: &mut live_panel::LivePanel,
        backup: Option<&LoadedPodxt>,
        #[cfg(feature = "usb")] editor_tone: Option<&PodTone>,
        document_pending: bool,
    ) -> Option<Document> {
        if !self.open {
            return ui
                .add_enabled_ui(!document_pending, |ui| {
                    let document = self.files.show_detached(ui, services);
                    self.files.show_selected_export(ui.ctx(), services);
                    document
                })
                .inner;
        }
        let id = egui::Id::new(("podxt-tone-locker", services.tab));
        let focus = std::mem::take(&mut self.focus);
        let enabled = ui.is_enabled() && !document_pending;
        let mut open = true;
        let mut document = None;
        let mut close_input = PodxtCommandInput::Other;
        ui.ctx().show_viewport_immediate(
            egui::ViewportId(id),
            egui::ViewportBuilder::default()
                .with_title("Variax Workbench · Tone Locker")
                .with_inner_size(INITIAL_SIZE)
                .with_min_inner_size(MIN_SIZE)
                .with_resizable(true),
            |ctx, class| {
                let embedded = class == egui::ViewportClass::Embedded;
                #[cfg(feature = "usb")]
                let drag_before = Drag::pending(ctx);
                let mut close = false;
                let content = |ui: &mut egui::Ui| {
                    ui.set_style(theme::style());
                    crate::editor::shell::librarian_window_controls(ui, "podxt");
                    let close_button = ui
                        .horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.button("Close")
                            })
                            .inner
                        })
                        .inner;
                    if focus {
                        close_button.request_focus();
                    }
                    let escape_focused = if embedded {
                        close_button.has_focus()
                            || ctx
                                .input(|i| i.pointer.hover_pos())
                                .is_some_and(|pos| ctx.layer_id_at(pos) == Some(ui.layer_id()))
                    } else {
                        ctx.input(|i| i.focused)
                    };
                    if let Some(input) = diagnostics::click_input(&close_button) {
                        close = true;
                        close_input = input.into();
                    } else if escape_focused
                        && {
                            #[cfg(feature = "usb")]
                            {
                                !live.locker_rename_open()
                            }
                            #[cfg(not(feature = "usb"))]
                            {
                                true
                            }
                        }
                        && ctx
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                    {
                        close = true;
                        close_input = PodxtCommandInput::Keyboard;
                    }
                    if close {
                        return;
                    }
                    ui.add_enabled_ui(enabled, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("locker-content")
                            .show(ui, |ui| {
                                #[cfg(feature = "usb")]
                                if live.connected() || live.locker_dirty() {
                                    document = live.show_locker(
                                        ui,
                                        services,
                                        &mut self.files,
                                        editor_tone,
                                    );
                                    return;
                                }
                                ui.columns(2, |columns| {
                                    document = self.files.show(
                                        &mut columns[0],
                                        services,
                                        #[cfg(feature = "usb")]
                                        None,
                                    );
                                    if let Some(bytes) = self.saved_library(&mut columns[1], backup)
                                    {
                                        document = Some(bytes);
                                    }
                                });
                            });
                        let detached = self.files.show_detached(ui, services);
                        document = detached.or(document.take());
                    });
                };
                if embedded {
                    let response = egui::Window::new(TITLE)
                        .id(id)
                        .open(&mut open)
                        .default_size(INITIAL_SIZE)
                        .min_width(MIN_SIZE[0])
                        .min_height(MIN_SIZE[1])
                        .collapsible(false)
                        .show(ctx, content);
                    if !open
                        && ctx.input(|i| {
                            i.pointer.primary_clicked()
                                && !i.key_pressed(egui::Key::Enter)
                                && !i.key_pressed(egui::Key::Space)
                        })
                    {
                        close_input = PodxtCommandInput::Pointer;
                    }
                    if focus && let Some(response) = response {
                        ctx.move_to_top(response.response.layer_id);
                    }
                } else if ctx.input(|i| i.viewport().close_requested()) {
                    open = false;
                    close_input = PodxtCommandInput::Native;
                } else {
                    if focus {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    egui::CentralPanel::default().show(ctx, content);
                }
                open &= !close;
                #[cfg(feature = "usb")]
                self.finish_drag(ctx, drag_before, open);
            },
        );
        self.open = open;
        if !open {
            diagnostics::operation(ui.ctx()).podxt_command(
                PodxtAction::CloseToneLocker,
                close_input,
                Disposition::Accepted,
            );
            if let Some(id) = self.toolbar_id {
                ui.ctx().memory_mut(|memory| memory.request_focus(id));
            }
            ui.ctx().request_repaint();
        }
        document
    }

    #[cfg(feature = "usb")]
    fn finish_drag(&mut self, ctx: &egui::Context, before: Option<PodxtDropDirection>, open: bool) {
        let after = Drag::pending(ctx);
        let previous = self.drag.take();
        let released = ctx.input(|input| input.pointer.any_released());
        if let Some(direction) = after
            && (released || !open)
        {
            egui::DragAndDrop::clear_payload(ctx);
            diagnostics::operation(ctx).podxt_drop(
                direction,
                if released {
                    PodxtCommandInput::Pointer
                } else {
                    PodxtCommandInput::Other
                },
                Disposition::Cancelled,
            );
        } else if after.is_some() {
            self.drag = after;
        } else if let (None, Some(direction)) = (before, previous) {
            // Egui clears the payload before drawing when Escape cancels it.
            let escaped = ctx.input(|input| {
                input.raw.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key: egui::Key::Escape,
                            pressed: true,
                            ..
                        }
                    )
                })
            });
            diagnostics::operation(ctx).podxt_drop(
                direction,
                if escaped {
                    PodxtCommandInput::Keyboard
                } else {
                    PodxtCommandInput::Other
                },
                Disposition::Cancelled,
            );
        }
    }

    fn saved_library(
        &mut self,
        ui: &mut egui::Ui,
        backup: Option<&LoadedPodxt>,
    ) -> Option<Document> {
        ui.strong("PODxt Live");
        #[cfg(not(feature = "usb"))]
        ui.weak("Device actions are unavailable in this build.");
        #[cfg(feature = "usb")]
        ui.weak("Connect a verified PODxt Live to read its library.");
        read_library_button(ui, false);
        ui.label(if backup.is_some() {
            "Source: imported library backup"
        } else {
            "Use File actions → Use library backup… to browse a saved library."
        });
        let mut document = None;
        let mut activate = false;
        let mut clicks =
            crate::editor::shell::LibrarianClicks::new(ui.ctx(), ui.id().with("backup-click"));
        egui::ScrollArea::vertical()
            .id_salt("locker-backup")
            .max_height(list_height(ui))
            .show(ui, |ui| {
                for bank in BankKind::ALL {
                    let entries = backup
                        .into_iter()
                        .flat_map(|backup| &backup.entries)
                        .filter(|entry| entry.location.kind() == bank);
                    bank_group(ui, bank, entries.clone().count(), |ui| {
                        for entry in entries {
                            let slot = entry.location;
                            let response = ui.selectable_label(
                                self.backup_slot == Some(slot),
                                format!("{} · {}", slot.slot_name(), entry.tone.name()),
                            );
                            if let Some(input) = diagnostics::click_input(&response) {
                                let old = self.backup_slot.replace(slot);
                                activate = clicks.double_click(&response, slot.address());
                                diagnostics::selection(
                                    ui.ctx(),
                                    PodxtSelection::BackupSlot {
                                        old,
                                        new: Some(slot),
                                    },
                                    input,
                                    old != Some(slot),
                                );
                            }
                        }
                    });
                }
            });
        clicks.finish(ui.ctx());
        if let Some(entry) = self
            .backup_slot
            .and_then(|slot| backup?.entries.iter().find(|entry| entry.location == slot))
        {
            ui.label(format!("Backup slot: {}", entry.location.slot_name()));
            if let Some(log) = ui
                .button("Open backup copy in editor")
                .podxt_command(PodxtAction::OpenBackupCopy)
                .or_else(|| {
                    activate.then(|| {
                        let action = if self.files.keep_editor_in_background {
                            PodxtAction::AuditionBackupCopy
                        } else {
                            PodxtAction::OpenBackupCopy
                        };
                        diagnostics::CommandLog::begin(ui.ctx(), action)
                            .with_input(PodxtCommandInput::Pointer)
                    })
                })
            {
                if let Some(tone) = stage::decode_tone(&entry.tone, entry.location.kind()) {
                    document = Some(Document::Backup(entry.location, tone, log));
                } else {
                    log.result(false);
                }
            }
        }
        document
    }
}

pub(super) fn list_height(ui: &egui::Ui) -> f32 {
    (ui.ctx().content_rect().height() * 0.4).max(125.0)
}

pub(super) fn read_library_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new("Read full library"))
        .on_hover_text("Get bundle reads all 299 stored tones and setups from PODxt Live.")
}

pub(super) fn bank_group(
    ui: &mut egui::Ui,
    bank: BankKind,
    loaded: usize,
    entries: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let state = if loaded == 0 {
        "Not loaded".into()
    } else {
        format!("{loaded}/{} loaded", bank.size())
    };
    let scope = match bank {
        BankKind::Tones => "Complete presets on channels 1A–32D.",
        BankKind::AmpSetups => "Defaults for each amp model, including amp, cab and mic settings.",
        BankKind::FxSetups => "Reusable effect settings and signal routing.",
    };
    let response = egui::CollapsingHeader::new(format!("{} · {state}", bank.name()))
        .id_salt(bank.name())
        .show(ui, |ui| {
            ui.small(scope);
            if loaded > 0 {
                entries(ui);
            }
        })
        .header_response;
    response
        .clone()
        .podxt_clicked(PodxtAction::ToggleLockerBank);
    response
}

#[derive(Default)]
pub(super) struct FileBrowser {
    configured_home: Option<std::ffi::OsString>,
    pub(super) keep_editor_in_background: bool,
    pub(super) directory: Option<PathBuf>,
    home: Option<PathBuf>,
    pub(super) browser: Option<browser::Browser>,
    detached: std::collections::BTreeMap<usize, browser::Browser>,
    next_browser: usize,
    selected_export: Option<selected_export::SelectedExport>,
    mixed_view: Option<pod_preset::MixedPodCollection>,
    bass_view: Option<pod_preset::BassPodCollection>,
    files: Vec<PathBuf>,
    sort_by_type: bool,
    file_dialog: Option<FileDialog>,
    file_dialog_focus: bool,
    folders: Vec<PathBuf>,
    pub(super) file: Option<PathBuf>,
    selected_files: std::collections::BTreeSet<PathBuf>,
    file_anchor: Option<PathBuf>,
    pub(super) clipboard: Option<PodTone>,
    status: String,
}

enum FileDialog {
    New {
        name: String,
        log: diagnostics::CommandLog,
    },
    Rename {
        path: PathBuf,
        name: String,
        log: diagnostics::CommandLog,
    },
    Delete {
        queue: pod_preset::FileDeleteQueue,
        step: Option<pod_preset::DeleteStep>,
        log: diagnostics::CommandLog,
    },
}

#[cfg(feature = "usb")]
#[derive(Clone)]
pub(super) enum Drag {
    Device(Vec<Location>, Vec<PodTone>),
    DeviceBank(BankKind, pod_preset::PodBundleLibrary),
    File(PathBuf),
}

#[cfg(feature = "usb")]
impl Drag {
    fn pending(ctx: &egui::Context) -> Option<PodxtDropDirection> {
        egui::DragAndDrop::payload::<Self>(ctx).map(|payload| match payload.as_ref() {
            Self::Device(..) | Self::DeviceBank(..) => PodxtDropDirection::DeviceOutside,
            Self::File(_) => PodxtDropDirection::FileOutside,
        })
    }
}

pub(super) fn release_payload<T: std::any::Any + Send + Sync>(
    response: &egui::Response,
) -> Option<std::sync::Arc<T>> {
    if egui::DragAndDrop::has_payload_of_type::<T>(&response.ctx) {
        response.dnd_release_payload::<T>()
    } else {
        None
    }
}

#[cfg(feature = "usb")]
fn write_file_name(slot: Location) -> String {
    format!("{}.l6t", slot.slot_name().replace(' ', "-"))
}

pub(super) fn read_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    pod_preset::read_podxt_file(path).map_err(|error| error.detail())
}

impl FileBrowser {
    pub(super) fn show_bass(&mut self, view: pod_preset::BassPodCollection) {
        self.bass_view = Some(view);
    }

    pub(super) fn show_mixed(&mut self, view: pod_preset::MixedPodCollection) {
        self.mixed_view = Some(view);
    }

    pub(super) fn browsers(&self) -> impl Iterator<Item = &browser::Browser> {
        self.browser.iter().chain(self.detached.values())
    }

    pub(super) fn remove_browser(&mut self, id: usize) {
        if self
            .browser
            .as_ref()
            .is_some_and(|browser| browser.id == id)
        {
            self.browser = None;
        } else {
            self.detached.remove(&id);
        }
    }

    pub(super) fn browser_mut(&mut self, id: usize) -> Option<&mut browser::Browser> {
        if let Some(browser) = self.browser.as_mut().filter(|browser| browser.id == id) {
            Some(browser)
        } else {
            self.detached.get_mut(&id)
        }
    }

    pub(super) fn open_library(&mut self, source: Option<PathBuf>, log: diagnostics::CommandLog) {
        let source = source.map(|path| path.canonicalize().unwrap_or(path));
        if let Some(path) = &source {
            let existing = self
                .browsers()
                .find(|browser| browser.source.as_ref() == Some(path))
                .map(|browser| browser.id);
            if let Some(id) = existing {
                if let Some(browser) = self.browser_mut(id) {
                    browser.focus = true;
                }
                log.finish(Disposition::NoOp);
                return;
            }
        }
        if let Some(view) = source
            .as_ref()
            .and_then(|path| read_file(path).ok())
            .and_then(|bytes| pod_preset::BassPodCollection::parse(&bytes).ok())
        {
            self.bass_view = Some(view);
            log.result(true);
            return;
        }
        if let Some(view) = source
            .as_ref()
            .and_then(|path| read_file(path).ok())
            .and_then(|bytes| pod_preset::MixedPodCollection::parse(&bytes).ok())
        {
            self.mixed_view = Some(view);
            log.result(true);
            return;
        }
        let result = match &source {
            Some(path) => read_file(path).and_then(|bytes| {
                pod_preset::PodBundleLibrary::parse(bytes).map_err(|error| error.detail())
            }),
            None => pod_preset::new_empty_podxt_collection().map_err(|error| error.detail()),
        };
        log.result(result.is_ok());
        match result {
            Ok(library) => {
                let id = self.next_browser;
                self.next_browser += 1;
                let mut browser = browser::Browser::new(id, library, source);
                if self.browser.is_some() {
                    browser.detached = true;
                    browser.focus = true;
                    self.detached.insert(id, browser);
                } else {
                    self.browser = Some(browser);
                }
            }
            Err(error) => self.status = error,
        }
    }

    fn show_bass_collection(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
    ) -> Option<Document> {
        let mut document = None;
        if let Some(view) = &self.bass_view {
            let mut open = true;
            egui::Window::new("Bass PODxt collection · read only")
                .id(egui::Id::new(("bass-podxt-collection", services.tab)))
                .vscroll(true)
                .open(&mut open)
                .show(ui.ctx(), |ui| {
                    ui.label("Select a Bass PODxt Live tone to open a translated copy.");
                    for (bank, group) in view.banks().iter().enumerate() {
                        ui.strong(format!("{} · {}", bank + 1, group.name));
                        for (slot, tone) in group.entries.iter().enumerate() {
                            if let Some(bytes) = view.member(bank, slot) {
                                if let Some(log) = ui
                                    .button(format!("{}:{} · {}", bank + 1, slot + 1, tone.name))
                                    .podxt_command(PodxtAction::OpenLockerFile)
                                {
                                    document = Some(Document::BassMember(bytes.to_vec(), log));
                                }
                            } else {
                                ui.label(format!("{}:{} · {}", bank + 1, slot + 1, tone.name));
                            }
                        }
                    }
                });
            if !open {
                diagnostics::record(
                    ui.ctx(),
                    PodxtAction::CloseLibraryBrowser,
                    Disposition::Applied,
                );
                self.bass_view = None;
            }
        }
        document
    }

    fn show_detached(
        &mut self,
        ui: &mut egui::Ui,
        services: &mut EditorServices<'_>,
    ) -> Option<Document> {
        let mut document = self.show_bass_collection(ui, services);
        if let Some(view) = &self.mixed_view {
            let mut open = true;
            egui::Window::new("Mixed PODxt collection · read only").id(egui::Id::new(("mixed-podxt-collection", services.tab))).vscroll(true).open(&mut open).show(ui.ctx(), |ui| {
                ui.label("Read-only collection. Editing, saving, preview and device operations are unavailable.");
                for (bank, group) in view.banks().iter().enumerate() {
                    ui.strong(format!("{} · {}", bank + 1, group.name));
                    for (slot, tone) in group.entries.iter().enumerate() {
                        ui.label(format!("{}:{} · {} · {} · FORM/{}", bank + 1, slot + 1, tone.name, tone.target_name, tone.form));
                    }
                }
            });
            if !open {
                diagnostics::record(
                    ui.ctx(),
                    PodxtAction::CloseLibraryBrowser,
                    Disposition::Applied,
                );
                self.mixed_view = None;
            }
        }
        self.detached.retain(|_, browser| {
            let (closed, selected) =
                browser.show(ui, services, &mut self.clipboard, &mut self.selected_export);
            document = selected.or(document.take());
            !closed
        });
        document
    }

    pub(super) fn apply_preferences(
        &mut self,
        settings: &variax_workbench::variax_preferences::Preferences,
    ) {
        use variax_workbench::variax_preferences::EditorFamily;
        self.keep_editor_in_background = !settings.double_click_opens_editor;
        if self.home.is_some() && self.configured_home == settings.library_home {
            return;
        }
        self.configured_home.clone_from(&settings.library_home);
        let Some(home) = EditorFamily::Podxt
            .library_home(settings)
            .filter(|home| home.is_dir())
        else {
            return;
        };
        self.home = Some(home.clone());
        self.directory = Some(home);
        self.file = None;
        let result = self.refresh_files();
        self.remember(result, "");
    }

    pub(super) fn use_document_directory(&mut self, path: Option<&std::path::Path>) {
        if self.directory.is_none()
            && let Some(directory) = path.and_then(std::path::Path::parent)
        {
            self.home = Some(directory.to_path_buf());
            self.directory = self.home.clone();
            if let Err(error) = self.refresh_files() {
                self.status = error;
            }
        }
    }

    pub(super) fn refresh_files(&mut self) -> Result<(), String> {
        let Some(directory) = &self.directory else {
            return Ok(());
        };
        let mut files =
            pod_preset::list_podxt_files(directory).map_err(|error| error.to_string())?;
        let mut folders: Vec<_> = std::fs::read_dir(directory)
            .map_err(|error| error.to_string())?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect();
        pod_preset::sort_podxt_paths(&mut files, self.sort_by_type);
        pod_preset::sort_podxt_paths(&mut folders, self.sort_by_type);
        self.selected_files
            .retain(|path| files.contains(path) || folders.contains(path));
        if self
            .file
            .as_ref()
            .is_some_and(|path| !files.contains(path) && !folders.contains(path))
        {
            self.file = None;
        }
        self.files = files;
        self.folders = folders;
        Ok(())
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
        #[cfg(feature = "usb")] device_tone: Option<&dyn Fn(Location) -> Result<PodTone, String>>,
    ) -> Option<Document> {
        let dropped = ui.input_mut(|input| std::mem::take(&mut input.raw.dropped_files));
        if dropped.len() > 1 {
            self.status = "Drop one PODxt file at a time.".into();
        } else if let Some(path) = dropped.into_iter().find_map(|file| file.path) {
            let extension = path.extension().and_then(|value| value.to_str());
            if extension.is_some_and(|ext| {
                ["l6c", "l6b", "vwb"]
                    .iter()
                    .any(|kind| ext.eq_ignore_ascii_case(kind))
            }) {
                let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::OpenLibraryBrowser)
                    .with_input(PodxtCommandInput::Pointer);
                self.open_library(Some(path), log);
            } else if extension.is_some_and(|ext| ext.eq_ignore_ascii_case("l6t")) {
                let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::OpenLockerFile)
                    .with_input(PodxtCommandInput::Pointer);
                return match read_file(&path) {
                    Ok(bytes) => Some(Document::File(path, bytes, log)),
                    Err(error) => {
                        log.result(false);
                        self.status = error;
                        None
                    }
                };
            } else {
                self.status = "Drop a PODxt tone or library file.".into();
            }
        }
        if self.browser.is_some() {
            if let Some(log) = ui
                .button("Open another library…")
                .podxt_command(PodxtAction::OpenLibraryBrowser)
            {
                diagnostics::pick_with_log(
                    services,
                    ui.ctx(),
                    log,
                    PickRequest::OpenTone,
                    |editor, path, _, log| {
                        editor.locker.files.open_library(Some(path), log.clone())
                    },
                );
            }
            if let Some(log) = ui
                .button("New empty collection")
                .podxt_command(PodxtAction::NewLibraryCollection)
            {
                self.open_library(None, log);
            }
            let browser = self.browser.as_mut().expect("attached browser");
            let (closed, document) =
                browser.show(ui, services, &mut self.clipboard, &mut self.selected_export);
            if closed {
                self.browser = None;
            } else if browser.detached {
                let browser = self.browser.take().expect("detached browser");
                self.detached.insert(browser.id, browser);
            }
            self.show_selected_export(ui.ctx(), services);
            return document;
        }
        let mut open_document = None;
        if let Some(log) = ui
            .add(
                egui::Label::new(egui::RichText::new("Files").strong()).sense(egui::Sense::click()),
            )
            .on_hover_text("Double-click to switch between sorting by name and type.")
            .podxt_double_command(PodxtAction::SortLockerFiles)
        {
            self.sort_by_type = !self.sort_by_type;
            let result = self.refresh_files();
            log.result(result.is_ok());
            self.remember(result, "");
        }
        if let Some(input) = diagnostics::click_input(&ui.button("Choose folder…")) {
            let log = diagnostics::CommandLog::begin(ui.ctx(), PodxtAction::ChooseFileFolder)
                .with_input(input.into());
            diagnostics::pick_with_log(
                services,
                ui.ctx(),
                log,
                PickRequest::Folder,
                |editor, path, _, log| {
                    let locker = &mut editor.locker.files;
                    if locker.home.is_none() {
                        locker.home = Some(path.clone());
                    }
                    locker.directory = Some(path);
                    locker.file = None;
                    let result = locker.refresh_files();
                    log.result(result.is_ok());
                    locker.remember(result, "");
                },
            );
        }
        ui.horizontal(|ui| {
            for (label, action, destination) in [
                ("Home", PodxtAction::GoToLockerHome, self.home.clone()),
                (
                    "Up",
                    PodxtAction::GoToLockerParent,
                    self.directory
                        .as_deref()
                        .and_then(std::path::Path::parent)
                        .map(std::path::Path::to_path_buf),
                ),
            ] {
                if let Some(path) = destination
                    && let Some(log) = ui.button(label).podxt_command(action)
                {
                    self.navigate(path, log);
                }
            }
        });
        if let Some(dir) = &self.directory {
            ui.label(dir.display().to_string());
        } else {
            ui.weak("Choose a folder to browse local tones and bundles.");
        }
        let mut enter_folder = None;
        let mut activate_file = false;
        let mut clicks =
            crate::editor::shell::LibrarianClicks::new(ui.ctx(), ui.id().with("file-click"));
        let order: Vec<PathBuf> = self.folders.iter().chain(&self.files).cloned().collect();
        let _area = egui::ScrollArea::vertical()
            .id_salt("locker-files")
            .max_height(list_height(ui))
            .show(ui, |ui| {
                for dir in &self.folders {
                    let label =
                        format!("{}/", dir.file_name().unwrap_or_default().to_string_lossy());
                    let response = ui.selectable_label(self.selected_files.contains(dir), label);
                    if let Some(input) = diagnostics::click_input(&response) {
                        select_file(
                            &mut self.selected_files,
                            &mut self.file_anchor,
                            dir,
                            &order,
                            ui.input(|i| i.modifiers),
                        );
                        self.file = (self.selected_files.len() == 1)
                            .then(|| self.selected_files.first().unwrap().clone());
                        if clicks.double_click(&response, dir) {
                            let log = diagnostics::CommandLog::begin(
                                ui.ctx(),
                                PodxtAction::EnterLockerFolder,
                            )
                            .with_input(input.into());
                            log.record(Disposition::Accepted);
                            enter_folder = Some((dir.clone(), log));
                        } else {
                            diagnostics::record(
                                ui.ctx(),
                                PodxtAction::SelectLockerFile,
                                Disposition::Applied,
                            );
                        }
                    }
                }
                for (index, path) in self.files.iter().enumerate() {
                    let response = ui.selectable_label(
                        self.selected_files.contains(path),
                        path.file_name().unwrap_or_default().to_string_lossy(),
                    );
                    let response = response.interact(egui::Sense::click_and_drag());
                    #[cfg(feature = "usb")]
                    if device_tone.is_some() {
                        diagnostics::drag_start(&response, PodxtAction::StartLockerFileDrag);
                        response.dnd_set_drag_payload(Drag::File(path.clone()));
                    }
                    if let Some(input) = diagnostics::click_input(&response) {
                        let old = self.file.as_ref().and_then(|selected| {
                            self.files.iter().position(|path| path == selected)
                        });
                        select_file(
                            &mut self.selected_files,
                            &mut self.file_anchor,
                            path,
                            &order,
                            ui.input(|i| i.modifiers),
                        );
                        self.file = (self.selected_files.len() == 1)
                            .then(|| self.selected_files.first().unwrap().clone());
                        activate_file = self.file.is_some() && clicks.double_click(&response, path);
                        diagnostics::selection(
                            ui.ctx(),
                            PodxtSelection::LockerFile {
                                old: old.and_then(|index| u32::try_from(index).ok()),
                                new: u32::try_from(index).ok(),
                            },
                            input,
                            old != Some(index),
                        );
                    }
                }
                #[cfg(feature = "usb")]
                if self.directory.is_some() && device_tone.is_some() {
                    ui.weak("Drop a PODxt Live entry here to save a new file.");
                }
            });
        clicks.finish(ui.ctx());
        if let Some((path, log)) = enter_folder {
            self.navigate(path, log);
        }
        #[cfg(feature = "usb")]
        if let Some(device_tone) = device_tone
            && let Some(drag) = ui
                .interact(
                    _area.inner_rect,
                    ui.id().with("locker-file-drop"),
                    egui::Sense::hover(),
                )
                .dnd_release_payload::<Drag>()
        {
            let operation = diagnostics::operation(ui.ctx());
            let input = PodxtCommandInput::Pointer;
            if let Drag::Device(slots, tones) = drag.as_ref() {
                let direction = PodxtDropDirection::DeviceToFiles;
                if !ui.is_enabled() {
                    operation.podxt_drop(direction, input, Disposition::Blocked);
                } else if let Some(dir) = &self.directory {
                    operation.podxt_drop(direction, input, Disposition::Accepted);
                    let result = if let [slot] = slots.as_slice() {
                        device_tone(*slot).and_then(|tone| {
                            tone.save_copy(&dir.join(write_file_name(*slot)))
                                .map_err(|error| error.detail())
                        })
                    } else {
                        pod_preset::save_selected_podxt_tones(dir, tones)
                            .map(|_| ())
                            .map_err(|error| error.detail())
                    }
                    .and_then(|()| self.refresh_files());
                    operation.podxt_drop(
                        direction,
                        input,
                        if result.is_ok() {
                            Disposition::Applied
                        } else {
                            Disposition::Failed
                        },
                    );
                    self.status = result.map_or_else(
                        |error| error,
                        |()| format!("Saved {} selected entries.", slots.len()),
                    );
                } else {
                    operation.podxt_drop(direction, input, Disposition::Blocked);
                    self.status = "Choose a folder first.".into();
                }
            } else if let Drag::DeviceBank(_, bundle) = drag.as_ref() {
                let direction = PodxtDropDirection::DeviceToFiles;
                if let Some(dir) = &self.directory
                    && ui.is_enabled()
                {
                    let name = format!("{}.l6c", bundle.bank_name(0).unwrap_or("PODxt bank"));
                    let result = bundle
                        .save_copy(&dir.join(name))
                        .map_err(|error| error.detail())
                        .and_then(|()| self.refresh_files());
                    operation.podxt_drop(
                        direction,
                        input,
                        if result.is_ok() {
                            Disposition::Applied
                        } else {
                            Disposition::Failed
                        },
                    );
                    self.remember(result, "Saved bank copy.");
                } else {
                    operation.podxt_drop(direction, input, Disposition::Blocked);
                }
            } else {
                operation.podxt_drop(PodxtDropDirection::FileToFiles, input, Disposition::Blocked);
            }
            ui.ctx().request_repaint();
        }
        ui.horizontal_wrapped(|ui| {
            if self.directory.is_some()
                && let Some(log) = ui
                    .button("New folder…")
                    .podxt_command(PodxtAction::NewLockerFolder)
            {
                self.status.clear();
                self.file_dialog_focus = true;
                self.file_dialog = Some(FileDialog::New {
                    name: "New Folder".into(),
                    log,
                });
            }
            if let Some(path) = self.file.clone()
                && let Some(log) = ui
                    .button("Rename…")
                    .podxt_command(PodxtAction::RenameLockerPath)
            {
                self.status.clear();
                self.file_dialog_focus = true;
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.file_dialog = Some(FileDialog::Rename {
                    path: path.clone(),
                    name,
                    log,
                });
            }
            if !self.selected_files.is_empty()
                && let Some(log) = ui
                    .button("Delete…")
                    .podxt_command(PodxtAction::DeleteLockerPath)
            {
                self.status.clear();
                let paths = order
                    .iter()
                    .filter(|path| self.selected_files.contains(*path))
                    .cloned()
                    .collect();
                self.file_dialog = Some(FileDialog::Delete {
                    queue: pod_preset::FileDeleteQueue::new(paths),
                    step: None,
                    log,
                });
            }
            if let Some(log) = ui
                .button("New empty collection")
                .podxt_command(PodxtAction::NewLibraryCollection)
            {
                self.open_library(None, log);
            }
            if let Some(path) = self.file.clone().filter(|path| path.is_file()) {
                let library_file =
                    path.extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| {
                            ["l6b", "l6c"]
                                .iter()
                                .any(|kind| ext.eq_ignore_ascii_case(kind))
                        });
                if library_file
                    && let Some(log) = ui
                        .button("Browse library")
                        .podxt_command(PodxtAction::OpenLibraryBrowser)
                        .or_else(|| {
                            activate_file.then(|| {
                                diagnostics::CommandLog::begin(
                                    ui.ctx(),
                                    PodxtAction::OpenLibraryBrowser,
                                )
                                .with_input(PodxtCommandInput::Pointer)
                            })
                        })
                {
                    self.open_library(Some(path.clone()), log);
                }
                let open = ui
                    .add_enabled(!library_file, egui::Button::new("Open in editor"))
                    .podxt_command(PodxtAction::OpenLockerFile)
                    .or_else(|| {
                        (activate_file && !library_file).then(|| {
                            let action = if self.keep_editor_in_background {
                                PodxtAction::AuditionLockerFile
                            } else {
                                PodxtAction::OpenLockerFile
                            };
                            diagnostics::CommandLog::begin(ui.ctx(), action)
                                .with_input(PodxtCommandInput::Pointer)
                        })
                    });
                let open = open.or_else(|| {
                    (!library_file)
                        .then(|| {
                            ui.button("Preview")
                                .podxt_command(PodxtAction::AuditionLockerFile)
                        })
                        .flatten()
                });
                let copy = ui
                    .button("Copy file tone")
                    .podxt_command(PodxtAction::CopyLockerFileTone);
                if let Some(log) = open {
                    match read_file(&path) {
                        Ok(bytes) => open_document = Some(Document::File(path.clone(), bytes, log)),
                        Err(error) => {
                            log.result(false);
                            self.status = error;
                        }
                    }
                }
                if let Some(log) = copy {
                    let result = read_file(&path).and_then(|bytes| {
                        PodTone::import_editor_tone(bytes)
                            .map(|(tone, _)| tone)
                            .map_err(|error| error.detail())
                    });
                    log.result(result.is_ok());
                    match result {
                        Ok(tone) => self.clipboard = Some(tone),
                        Err(error) => self.status = error,
                    }
                }
            }
            if let Some(tone) = &self.clipboard
                && ui.button("Save clipboard as new file…").clicked()
            {
                let name = match tone.container() {
                    ContainerKind::L6pa => "Tone copy.l6t",
                    ContainerKind::L6as => "Amp Setup copy.l6t",
                    ContainerKind::L6fs => "FX Setup copy.l6t",
                };
                let tone = tone.clone();
                diagnostics::pick_logged(
                    services,
                    ui.ctx(),
                    PodxtAction::SaveLockerClipboard,
                    PickRequest::SaveTone { name: name.into() },
                    move |editor, path, _, log| {
                        let locker = &mut editor.locker.files;
                        let result = tone
                            .save_copy(&path)
                            .map_err(|error| error.detail())
                            .and_then(|()| locker.refresh_files());
                        log.result(result.is_ok());
                        locker.remember(result, "Saved tone copy.");
                    },
                );
            }
        });
        if let Some(tone) = &self.clipboard {
            ui.small(format!("Clipboard: {}", tone.name()));
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        self.show_file_dialog(ui.ctx());
        self.show_selected_export(ui.ctx(), services);
        open_document
    }

    fn show_file_dialog(&mut self, ctx: &egui::Context) {
        use pod_preset::{DeleteStep, FolderDecision};
        let Some(mut dialog) = self.file_dialog.take() else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::new("podxt-file-management")).show(ctx, |ui| {
            let mut answer = None;
            match &mut dialog {
                FileDialog::New { name, .. } => {
                    ui.heading("New Folder");
                    ui.label("Enter a name for the new folder:");
                    file_name_entry(
                        ui,
                        name,
                        &mut self.file_dialog_focus,
                        PodxtAction::NewLockerFolder,
                    );
                }
                FileDialog::Rename { name, .. } => {
                    ui.heading("Rename");
                    ui.label("Enter a new name for the file:");
                    file_name_entry(
                        ui,
                        name,
                        &mut self.file_dialog_focus,
                        PodxtAction::RenameLockerPath,
                    );
                }
                FileDialog::Delete {
                    queue,
                    step: Some(DeleteStep::Folder(path)),
                    ..
                } => {
                    ui.heading("Delete Folder");
                    ui.label(format!(
                        "'{}' is a folder. If it is deleted, all contents will be erased. Proceed?",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    ui.horizontal(|ui| {
                        if queue.multiple()
                            && diagnostics::click_input(&ui.button("Yes to all")).is_some()
                        {
                            answer = Some(FolderDecision::YesToAll);
                        }
                        if diagnostics::click_input(&ui.button("Yes")).is_some() {
                            answer = Some(FolderDecision::Yes);
                        }
                        if diagnostics::click_input(&ui.button("No")).is_some() {
                            answer = Some(FolderDecision::No);
                        }
                        if queue.multiple()
                            && diagnostics::click_input(&ui.button("No to all")).is_some()
                        {
                            answer = Some(FolderDecision::NoToAll);
                        }
                        if queue.multiple()
                            && diagnostics::click_input(&ui.button("Cancel")).is_some()
                        {
                            answer = Some(FolderDecision::Cancel);
                        }
                    });
                    return (false, false, answer);
                }
                FileDialog::Delete { .. } => {
                    ui.heading("Delete Files");
                    ui.label("Are you sure you want to delete the selected files?");
                }
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
            ui.horizontal(|ui| {
                let cancel = diagnostics::click_input(&ui.button("Cancel")).is_some();
                let ok = diagnostics::click_input(&ui.button(
                    if matches!(dialog, FileDialog::Delete { .. }) {
                        "Yes"
                    } else {
                        "OK"
                    },
                ))
                .is_some()
                    || (!matches!(dialog, FileDialog::Delete { .. })
                        && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                (cancel, ok, answer)
            })
            .inner
        });
        let (cancel, ok, answer) = modal.inner;
        if let Some(decision) = answer {
            diagnostics::record(
                ctx,
                match decision {
                    FolderDecision::Yes => PodxtAction::ConfirmLockerFolder,
                    FolderDecision::YesToAll => PodxtAction::ConfirmAllLockerFolders,
                    FolderDecision::No => PodxtAction::SkipLockerFolder,
                    FolderDecision::NoToAll => PodxtAction::SkipAllLockerFolders,
                    FolderDecision::Cancel => PodxtAction::CancelLockerDelete,
                },
                if decision == FolderDecision::Cancel {
                    Disposition::Cancelled
                } else {
                    Disposition::Applied
                },
            );
        }
        let log = match &dialog {
            FileDialog::New { log, .. }
            | FileDialog::Rename { log, .. }
            | FileDialog::Delete { log, .. } => log.clone(),
        };
        if cancel || modal.should_close() {
            if matches!(dialog, FileDialog::Delete { step: Some(_), .. }) {
                self.selected_files.clear();
                self.file_anchor = None;
                self.file = None;
                let _ = self.refresh_files();
            }
            log.record(Disposition::Cancelled);
            return;
        }
        let Some(directory) = self.directory.clone() else {
            log.result(false);
            return;
        };
        let view = variax_workbench::document::LibraryDirectory::podxt(directory);
        if let FileDialog::Delete { queue, step, .. } = &mut dialog {
            let trash = |path: &std::path::Path| view.delete(&[path.to_path_buf()]);
            if let Some(decision) = answer {
                if queue.decide(decision, trash) == DeleteStep::Cancelled {
                    log.record(Disposition::Cancelled);
                    self.selected_files.clear();
                    self.file_anchor = None;
                    self.file = None;
                    self.status = queue.errors().join("\n");
                    let _ = self.refresh_files();
                    return;
                }
            } else if !ok {
                self.file_dialog = Some(dialog);
                return;
            }
            match queue.advance(|path| path.is_dir(), trash) {
                DeleteStep::Folder(path) => {
                    *step = Some(DeleteStep::Folder(path));
                    self.file_dialog = Some(dialog);
                }
                DeleteStep::Finished => {
                    let errors = queue.errors().join("\n");
                    let result = self.refresh_files();
                    self.selected_files.clear();
                    self.file_anchor = None;
                    self.file = None;
                    log.result(errors.is_empty() && result.is_ok());
                    self.status = if errors.is_empty() {
                        result.err().unwrap_or_default()
                    } else {
                        errors
                    };
                }
                DeleteStep::Cancelled => unreachable!(),
            }
            return;
        }
        if !ok {
            self.file_dialog = Some(dialog);
            return;
        }
        if matches!(&dialog, FileDialog::New { name, .. } | FileDialog::Rename { name, .. } if name.is_empty())
        {
            self.status = "You must enter a name!".into();
            self.file_dialog = Some(dialog);
            return;
        }
        let result = match &mut dialog {
            FileDialog::New { name, .. } => view.create_folder(name),
            FileDialog::Rename { path, name, .. } => view.rename(path, name).map(|path| {
                self.selected_files = [path.clone()].into();
                self.file_anchor = Some(path.clone());
                self.file = Some(path);
            }),
            FileDialog::Delete { .. } => unreachable!(),
        };
        if let Err(error) = result {
            self.status = if error.contains("File exists") || error.contains("already exists") {
                "A file or folder with the name you have entered already exists.".into()
            } else {
                error
            };
            self.file_dialog = Some(dialog);
            return;
        }
        let result = self.refresh_files();
        log.result(result.is_ok());
        self.remember(result, "");
    }

    fn navigate(&mut self, path: PathBuf, log: diagnostics::CommandLog) {
        let previous = self.directory.replace(path);
        let result = self.refresh_files();
        if result.is_ok() {
            self.file = None;
            self.selected_files.clear();
            self.file_anchor = None;
        } else {
            self.directory = previous;
        }
        log.result(result.is_ok());
        self.remember(result, "");
    }
}

fn select_file(
    selected: &mut std::collections::BTreeSet<PathBuf>,
    anchor: &mut Option<PathBuf>,
    path: &PathBuf,
    order: &[PathBuf],
    modifiers: egui::Modifiers,
) {
    if modifiers.shift
        && let Some(previous) = anchor.as_ref()
        && let (Some(a), Some(b)) = (
            order.iter().position(|p| p == previous),
            order.iter().position(|p| p == path),
        )
    {
        *selected = order[a.min(b)..=a.max(b)].iter().cloned().collect();
        return;
    }
    if !modifiers.command {
        selected.clear();
    }
    if !selected.insert(path.clone()) {
        selected.remove(path);
    }
    *anchor = Some(path.clone());
}

fn file_name_entry(ui: &mut egui::Ui, name: &mut String, focus: &mut bool, action: PodxtAction) {
    let mut edit = egui::TextEdit::singleline(name).show(ui);
    if *focus {
        edit.response.request_focus();
        let end = egui::text::CCursor::new(name.chars().count());
        edit.state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                end,
            )));
        edit.state.store(ui.ctx(), edit.response.id);
        *focus = false;
    }
    if edit.response.changed() {
        diagnostics::record(ui.ctx(), action, Disposition::Accepted);
    }
}

#[cfg(test)]
pub(super) mod tests;
