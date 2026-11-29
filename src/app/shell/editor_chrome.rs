use super::{Disposition, PickRequest, PickerAction, ShellAction, ShellInput, Workbench, tabs};
use eframe::egui;
use std::path::PathBuf;
use variax_workbench::editor_help::{support_url, topics};
use variax_workbench::ui::interaction::button_input;
use variax_workbench::variax_preferences::{self as settings, EditorFamily, GeneralChanges};

#[derive(Default)]
pub(in crate::editor) struct EditorChrome {
    pub(super) startup_pending: bool,
    pub(super) topic: usize,
    pub(super) preferences: Option<Draft>,
    about: bool,
    pub(super) help_startup: Option<(EditorFamily, bool, bool)>,
}

pub(super) struct Draft {
    family: EditorFamily,
    original: settings::Preferences,
    author: String,
    startup_help: bool,
    double_click: bool,
    pub(super) home: Option<PathBuf>,
    pub(super) home_changed: bool,
    error: Option<String>,
}

impl Draft {
    fn new(family: EditorFamily, original: settings::Preferences) -> Self {
        Self {
            family,
            author: original.default_author.clone(),
            startup_help: original.show_help_on_startup,
            double_click: original.double_click_opens_editor,
            home: family.library_home(&original),
            home_changed: false,
            error: None,
            original,
        }
    }

    fn changes(&self) -> GeneralChanges {
        GeneralChanges {
            default_author: (self.author != self.original.default_author)
                .then(|| self.author.clone()),
            show_help_on_startup: (self.startup_help != self.original.show_help_on_startup)
                .then_some(self.startup_help),
            double_click_opens_editor: (self.double_click
                != self.original.double_click_opens_editor)
                .then_some(self.double_click),
            library_home: self.home.clone().filter(|_| self.home_changed),
        }
    }
}

fn supported(id: Option<&str>) -> Option<EditorFamily> {
    match id {
        Some("podxt") => Some(EditorFamily::Podxt),
        Some("variax") => Some(EditorFamily::Variax),
        _ => None,
    }
}

impl Workbench {
    pub(super) fn open_editor_help(&mut self) {
        if !self.help {
            self.editor_chrome.topic = 0;
            self.editor_chrome.help_startup = None;
            self.help = true;
        }
    }

    pub(super) fn editor_help_closed(&mut self) {
        if let Some((family, was, show)) = self.editor_chrome.help_startup.take()
            && was != show
            && let Some(path) = &self.defaults.preferences
        {
            let result = settings::save_general(
                path,
                family,
                GeneralChanges {
                    show_help_on_startup: Some(show),
                    ..GeneralChanges::default()
                },
            );
            self.shell_button(
                ShellAction::SaveEditorPreferences,
                family.id(),
                if result.is_ok() {
                    Disposition::Applied
                } else {
                    Disposition::Failed
                },
            );
            if let Err(error) = result {
                self.shell_error = Some(error);
            }
        }
    }

    pub(super) fn editor_startup_help(&mut self, id: Option<&str>) {
        if !self.editor_chrome.startup_pending {
            return;
        }
        let Some(family) = supported(id) else { return };
        self.editor_chrome.startup_pending = false;
        if let Some(path) = self.defaults.preferences.as_deref() {
            match settings::startup_help(path, family, variax_workbench::APP_VERSION) {
                Ok(true) => self.open_editor_help(),
                Ok(false) => {}
                Err(error) => self.shell_error = Some(error),
            }
        }
    }

    pub(super) fn editor_preferences_button(&mut self, ui: &mut egui::Ui, id: Option<&str>) {
        let (Some(family), Some(path)) = (supported(id), self.defaults.preferences.as_deref())
        else {
            return;
        };
        if button_input(&ui.button("Preferences…")).is_some() {
            let outcome = match settings::load(&family.settings_path(path)) {
                Ok(preferences) => {
                    self.editor_chrome.preferences = Some(Draft::new(family, preferences));
                    Disposition::Applied
                }
                Err(error) => {
                    self.shell_error = Some(error);
                    Disposition::Failed
                }
            };
            self.shell_button(ShellAction::EditorPreferences, family.id(), outcome);
        }
    }

    pub(super) fn editor_help_menu(&mut self, ui: &mut egui::Ui, id: Option<&str>) {
        let family = supported(id).unwrap_or(EditorFamily::Variax);
        let menu = ui.menu_button("Help", |ui| {
            if button_input(&ui.button("Help Contents")).is_some() {
                self.open_editor_help();
                self.shell_button(ShellAction::Help, "", Disposition::Accepted);
                ui.close();
            }
            if button_input(&ui.button("Help Online")).is_some() {
                self.shell_button(
                    ShellAction::EditorHelpOnline,
                    family.id(),
                    Disposition::Accepted,
                );
                ui.ctx()
                    .open_url(egui::OpenUrl::new_tab(support_url(family)));
                ui.close();
            }
            if button_input(&ui.button("About")).is_some() {
                self.editor_chrome.about = true;
                self.shell_button(ShellAction::EditorAbout, family.id(), Disposition::Accepted);
                ui.close();
            }
        });
        if button_input(&menu.response).is_some() {
            self.shell_button(
                ShellAction::EditorHelpMenu,
                family.id(),
                Disposition::Accepted,
            );
        }
    }

    pub(super) fn editor_help_contents(&mut self, ui: &mut egui::Ui, id: Option<&str>) {
        let Some(family) = supported(id) else { return };
        let pages = topics(family);
        let mut selected = self.editor_chrome.topic.min(pages.len() - 1);
        ui.horizontal_wrapped(|ui| {
            for (index, page) in pages.iter().enumerate() {
                if button_input(&ui.selectable_label(index == selected, page.title)).is_some() {
                    selected = index;
                    self.shell_button(
                        ShellAction::EditorHelpTopic,
                        family.id(),
                        Disposition::Applied,
                    );
                }
            }
        });
        self.editor_chrome.topic = selected;
        ui.label(pages[selected].body);
        if self.editor_chrome.help_startup.is_none()
            && let Some(path) = &self.defaults.preferences
        {
            let show = settings::load(&family.settings_path(path))
                .map_or(true, |value| value.show_help_on_startup);
            self.editor_chrome.help_startup = Some((family, show, show));
        }
        if let Some((_, _, show)) = &mut self.editor_chrome.help_startup {
            ui.checkbox(show, "Show help on startup");
        }
        ui.separator();
    }

    pub(super) fn editor_window_menu(&mut self, ui: &mut egui::Ui, id: Option<&str>) {
        let Some(family) = supported(id) else { return };
        let menu = ui.menu_button("Window", |ui| {
            for (label, action, window) in [
                (
                    "Show Editor",
                    ShellAction::ShowEditorWindow,
                    tabs::EditorWindow::Editor,
                ),
                (
                    "Show Tone Locker",
                    ShellAction::ShowLibrarian,
                    tabs::EditorWindow::ShowLibrarian,
                ),
                (
                    "Hide Tone Locker",
                    ShellAction::HideLibrarian,
                    tabs::EditorWindow::HideLibrarian,
                ),
            ] {
                if button_input(&ui.button(label)).is_some() {
                    let mut applied = false;
                    self.with_active(|entry, _| {
                        applied = entry.editor.editor_window(ui.ctx(), window)
                    });
                    self.shell_button(
                        action,
                        family.id(),
                        if applied {
                            Disposition::Applied
                        } else {
                            Disposition::Blocked
                        },
                    );
                    ui.close();
                }
            }
        });
        if button_input(&menu.response).is_some() {
            self.shell_button(
                ShellAction::EditorWindowMenu,
                family.id(),
                Disposition::Accepted,
            );
        }
    }

    pub(super) fn editor_chrome_dialogs(&mut self, ctx: &egui::Context) {
        if self.editor_chrome.about {
            egui::Window::new("About Variax Workbench")
                .open(&mut self.editor_chrome.about)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(variax_workbench::app_title());
                });
            if !self.editor_chrome.about {
                self.shell_invocation(ShellAction::EditorAbout, ShellInput::Window, "")
                    .record(Disposition::Applied);
            }
        }

        let Some(mut draft) = self.editor_chrome.preferences.take() else {
            return;
        };
        let Some(path) = self.defaults.preferences.clone() else {
            return;
        };
        let id = draft.family.id();
        let response =
            egui::Modal::new(egui::Id::new("original-general-preferences")).show(ctx, |ui| {
                ui.heading("General preferences");
                ui.label("Default author name");
                ui.text_edit_singleline(&mut draft.author);
                ui.checkbox(&mut draft.startup_help, "Show help on startup");
                ui.checkbox(
                    &mut draft.double_click,
                    if draft.family == EditorFamily::Podxt {
                        "Double-click opens Tone"
                    } else {
                        "Double-click opens Model"
                    },
                );
                if button_input(&ui.button("Clear optional dialog preferences")).is_some() {
                    let outcome = match settings::clear_optional_dialogs(&path, draft.family) {
                        Ok(()) => Disposition::Applied,
                        Err(error) => {
                            draft.error = Some(error);
                            Disposition::Failed
                        }
                    };
                    self.shell_button(ShellAction::ClearOptionalDialogs, id, outcome);
                }
                ui.horizontal(|ui| {
                    ui.label("Home directory");
                    ui.label(
                        draft
                            .home
                            .as_ref()
                            .map(|home| home.display().to_string())
                            .unwrap_or_default(),
                    );
                    if button_input(&ui.button("Browse…")).is_some() {
                        let invocation = self.shell_invocation(
                            ShellAction::ChooseLibraryHome,
                            ShellInput::Button,
                            id,
                        );
                        if self.request_picker(ctx, PickRequest::Folder, PickerAction::LibraryHome)
                        {
                            self.observe_shell_picker(invocation);
                        } else {
                            invocation.record(Disposition::Blocked);
                        }
                    }
                });
                if let Some(error) = &draft.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
                ui.horizontal(|ui| {
                    let ok = button_input(&ui.button("OK")).is_some();
                    let cancel = button_input(&ui.button("Cancel")).is_some();
                    (ok, cancel)
                })
                .inner
            });
        if response.inner.0 {
            match settings::save_general(&path, draft.family, draft.changes()) {
                Ok(()) => {
                    for tab in &mut self.tabs.entries {
                        if tab.family.info().id == id {
                            tab.editor.general_preferences_changed();
                        }
                    }
                    self.shell_button(ShellAction::SaveEditorPreferences, id, Disposition::Applied);
                    return;
                }
                Err(error) => {
                    draft.error = Some(error);
                    self.shell_button(ShellAction::SaveEditorPreferences, id, Disposition::Failed);
                }
            }
        } else if response.inner.1 || (!self.picker.is_open() && response.should_close()) {
            self.shell_button(
                ShellAction::CancelEditorPreferences,
                id,
                Disposition::Cancelled,
            );
            return;
        }
        self.editor_chrome.preferences = Some(draft);
    }
}
