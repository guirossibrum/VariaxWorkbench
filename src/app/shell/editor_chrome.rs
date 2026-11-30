use super::{Disposition, PickRequest, PickerAction, ShellAction, ShellInput, Workbench, tabs};
use eframe::egui;
use std::{collections::HashMap, path::PathBuf};
use variax_workbench::HistoryAction;
use variax_workbench::editor_help::{Picture, topics};
use variax_workbench::ui::interaction::button_input;
use variax_workbench::variax_preferences::{self as settings, EditorFamily, GeneralChanges};

#[derive(Default)]
pub(in crate::editor) struct EditorChrome {
    help_family: Option<EditorFamily>,
    pub(super) focus_help: bool,
    focus_about: bool,
    help_pictures: HashMap<&'static str, Option<egui::TextureHandle>>,
    pub(super) topic: usize,
    pub(super) preferences: Option<Draft>,
    about: bool,
}

pub(super) struct Draft {
    family: EditorFamily,
    original: settings::Preferences,
    author: String,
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

/// egui counts rapid pointer clicks across widgets. Require both clicks on the same row.
pub(in crate::editor) struct LibrarianClicks {
    key: egui::Id,
    previous: Option<egui::Id>,
    current: Option<egui::Id>,
}

impl LibrarianClicks {
    pub(in crate::editor) fn new(ctx: &egui::Context, key: egui::Id) -> Self {
        Self {
            key,
            previous: ctx.data(|data| data.get_temp(key)),
            current: None,
        }
    }

    pub(in crate::editor) fn double_click(
        &mut self,
        response: &egui::Response,
        row: impl std::hash::Hash,
    ) -> bool {
        if !response.clicked_by(egui::PointerButton::Primary) {
            return false;
        }
        let row = egui::Id::new(row);
        let activate =
            self.previous == Some(row) && (response.double_clicked() || response.triple_clicked());
        self.current = (!activate).then_some(row);
        activate
    }

    pub(in crate::editor) fn finish(self, ctx: &egui::Context) {
        if ctx.input(|input| input.pointer.primary_clicked()) {
            ctx.data_mut(|data| match self.current {
                Some(id) => data.insert_temp(self.key, id),
                None => data.remove::<egui::Id>(self.key),
            });
        }
    }
}

const CHILD_HELP_REQUEST: &str = "editor-child-help-request";

pub(in crate::editor) fn librarian_window_controls(ui: &mut egui::Ui, id: &'static str) {
    let show_editor = button_input(&ui.button("Show Editor")).is_some();
    let ctx = ui.ctx();
    if ctx.viewport_id() != egui::ViewportId::ROOT
        && ctx.input(|input| input.key_pressed(egui::Key::F1))
    {
        ctx.data_mut(|data| data.insert_temp(egui::Id::new(CHILD_HELP_REQUEST), id));
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
    if show_editor {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        super::ShellInvocation::new(
            None,
            super::events::endpoint(id),
            ShellAction::ShowEditorWindow,
            ShellInput::Button,
        )
        .record(Disposition::Applied);
    }
}

impl Workbench {
    pub(super) fn poll_librarian_help(&mut self, ctx: &egui::Context) {
        if let Some(id) =
            ctx.data_mut(|data| data.remove_temp::<&'static str>(egui::Id::new(CHILD_HELP_REQUEST)))
        {
            self.open_editor_help();
            self.shell_invocation(ShellAction::Help, ShellInput::Shortcut, id)
                .record(Disposition::Applied);
        }
    }

    pub(super) fn open_editor_help(&mut self) {
        if !self.help {
            self.editor_chrome.topic = 0;
            self.editor_chrome.help_family = supported(self.active_family());
            self.help = true;
        }
        self.editor_chrome.focus_help = true;
    }

    pub(super) fn editor_preferences_button(&mut self, ui: &mut egui::Ui, id: Option<&str>) {
        let target = supported(id).zip(self.defaults.preferences.as_deref());
        let response = super::toolbar_command(ui, "Preferences…", target.is_some());
        if button_input(&response).is_some()
            && let Some((family, path)) = target
        {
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
            if button_input(&ui.button("Help")).is_some() {
                self.open_editor_help();
                self.shell_button(ShellAction::Help, "", Disposition::Accepted);
                ui.close();
            }
            if button_input(&ui.button("About")).is_some() {
                self.editor_chrome.about = true;
                self.editor_chrome.focus_about = true;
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
        let Some(family) = self.editor_chrome.help_family.or_else(|| supported(id)) else {
            return;
        };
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
        let topic = &pages[selected];
        ui.label(topic.body);
        if let Some(picture) = &topic.picture {
            self.editor_help_picture(ui, picture);
        }
        ui.separator();
    }

    fn editor_help_picture(&mut self, ui: &mut egui::Ui, picture: &Picture) {
        let texture = self
            .editor_chrome
            .help_pictures
            .entry(picture.id)
            .or_insert_with(|| {
                let decoded =
                    image::load_from_memory_with_format(picture.png, image::ImageFormat::Png)
                        .ok()?
                        .into_rgba8();
                let pixels = [decoded.width() as usize, decoded.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(pixels, decoded.as_raw());
                Some(
                    ui.ctx()
                        .load_texture(picture.id, color, egui::TextureOptions::LINEAR),
                )
            });
        if let Some(texture) = texture {
            let size = texture.size_vec2();
            let scale = (ui.available_width() / size.x).min(1.0);
            ui.add(egui::Image::new(&*texture).fit_to_exact_size(size * scale));
            if let Some(caption) = picture.caption() {
                ui.weak(caption);
            }
        }
    }

    pub(super) fn editor_edit_menu(
        &mut self,
        ui: &mut egui::Ui,
        id: Option<&str>,
        editor_allowed: bool,
    ) {
        let family = supported(id);
        super::toolbar_enabled_ui(ui, family.is_some(), |ui| {
            let menu = ui.menu_button("Edit", |ui| {
                if family.is_none() {
                    return;
                }
                for (label, action, shortcut) in [
                    ("Undo", HistoryAction::Undo, Some(egui::Modifiers::COMMAND)),
                    (
                        "Redo",
                        HistoryAction::Redo,
                        Some(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT),
                    ),
                    ("Revert to original", HistoryAction::RevertToOriginal, None),
                ] {
                    let mut button = egui::Button::new(label);
                    if let Some(modifiers) = shortcut {
                        button = button.shortcut_text(ui.ctx().format_shortcut(
                            &egui::KeyboardShortcut::new(modifiers, egui::Key::Z),
                        ));
                    }
                    let available = self.editor_history_available(action);
                    if button_input(&ui.add_enabled(available, button)).is_some() {
                        self.request_editor_history(action, ShellInput::Button, editor_allowed);
                        ui.close();
                    }
                }
            });
            if button_input(&menu.response).is_some()
                && let Some(family) = family
            {
                self.shell_button(
                    ShellAction::EditorEditMenu,
                    family.id(),
                    Disposition::Accepted,
                );
            }
        });
    }

    pub(super) fn editor_window_menu(&mut self, ui: &mut egui::Ui, id: Option<&str>) {
        let family = supported(id);
        super::toolbar_enabled_ui(ui, family.is_some(), |ui| {
            let menu = ui.menu_button("Window", |ui| {
                let Some(family) = family else { return };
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
            if button_input(&menu.response).is_some()
                && let Some(family) = family
            {
                self.shell_button(
                    ShellAction::EditorWindowMenu,
                    family.id(),
                    Disposition::Accepted,
                );
            }
        });
    }

    pub(super) fn editor_chrome_dialogs(&mut self, ctx: &egui::Context) {
        if self.editor_chrome.about {
            let about = egui::Window::new("About Variax Workbench")
                .open(&mut self.editor_chrome.about)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(variax_workbench::app_title());
                });
            if std::mem::take(&mut self.editor_chrome.focus_about)
                && let Some(about) = about
            {
                ctx.move_to_top(about.response.layer_id);
            }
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
