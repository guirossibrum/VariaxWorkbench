use std::time::Instant;

use eframe::egui::{self, Align2, Color32, Rect, RichText, Stroke, StrokeKind, vec2};

use super::{Attachment, Connections, Detection, LibraryStatus, Row, Status};
use crate::session_log::ConnectionCardState as Card;
use crate::ui::theme;

pub(super) const WINDOW_ID: &str = "device-connections";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    EnterWorkbench,
    EditOffline,
    OpenEditor(Attachment),
    OpenOfflineEditor(&'static str),
    RetryDetection,
    Retry(Attachment),
    RetryPodxtIdentity(Attachment),
    AllowDownload(Attachment),
    SkipDownload(Attachment),
}

/// Fill the viewport before the shell mounts the workspace.
pub fn show_startup(
    ctx: &egui::Context,
    connections: &mut Connections,
    now: Instant,
    supported: &[(&str, &str)],
    mut paint_artwork: impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
) -> Option<Action> {
    let was_visible = connections.visible;
    if let Some(delay) = connections.advance(now) {
        ctx.request_repaint_after(delay);
    }
    let complete = was_visible && !connections.visible;
    egui::CentralPanel::default()
        .show(ctx, |ui| {
            let width = ui.available_width().clamp(0.0, 490.0);
            ui.add_space((ui.available_height() * 0.12).min(80.0));
            ui.vertical_centered(|ui| {
                ui.heading(RichText::new("Variax Workbench").size(theme::TITLE));
                ui.label(RichText::new("Device connections").size(theme::SECTION));
                ui.add_space(theme::SPACE_16);
                let height = (ui.available_height() - theme::TARGET - theme::SPACE_16).max(32.0);
                ui.allocate_ui_with_layout(
                    vec2(width, height + theme::TARGET + theme::SPACE_16),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let action = egui::ScrollArea::vertical()
                            .id_salt("connection-rows")
                            .max_height(height)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let action =
                                    show_connecting(ui, connections, &mut paint_artwork, true);
                                show_supported(ui, connections, supported, false);
                                action
                            })
                            .inner;
                        ui.add_space(theme::SPACE_8);
                        let offline = ui.add(action_button("Edit offline")).clicked();
                        if offline {
                            Some(Action::EditOffline)
                        } else {
                            action
                        }
                    },
                )
                .inner
            })
            .inner
        })
        .inner
        .or(complete.then_some(Action::EnterWorkbench))
}

/// Render after draining discovery and read events. A Retry action is a
/// request to the caller and does not start or authorize a library read.
pub fn show(
    ctx: &egui::Context,
    connections: &mut Connections,
    now: Instant,
    paint_artwork: impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
) -> Option<Action> {
    show_observing_close(ctx, connections, now, paint_artwork, || {})
}

/// Render progress and notify the caller when the enabled Close button is activated.
pub fn show_observing_close(
    ctx: &egui::Context,
    connections: &mut Connections,
    now: Instant,
    mut paint_artwork: impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
    on_close: impl FnOnce(),
) -> Option<Action> {
    let was_hidden = connections.progress_hidden();
    if let Some(delay) = connections.advance(now) {
        ctx.request_repaint_after(delay);
    }
    if was_hidden && !connections.visible {
        ctx.request_repaint();
    }
    if !connections.visible || connections.hidden {
        return None;
    }

    let id = egui::Id::new(WINDOW_ID);
    let screen = ctx.content_rect();
    let width = (screen.width() - 64.0).clamp(128.0, 440.0);
    let max_rows_height = (screen.height() - 148.0).clamp(48.0, 356.0);
    let first_layout = !ctx.data(|data| data.get_temp::<bool>(id.with("placed")).unwrap_or(false));
    let mut window = egui::Window::new("Device connections")
        .id(id)
        .default_size(vec2(width, max_rows_height + 48.0))
        .resizable(false)
        .collapsible(false)
        .fade_in(false);
    if first_layout {
        // Center using the measured size. After the sizing pass, pin the
        // top-left corner so a changed row height cannot shift the title bar.
        window = window
            .pivot(Align2::CENTER_CENTER)
            .default_pos(screen.center());
    } else if let Some(top_left) =
        ctx.data_mut(|data| data.remove_temp::<egui::Pos2>(id.with("initial-corner")))
    {
        window = window.current_pos(top_left);
    }

    let rendered = window.show(ctx, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = theme::SPACE_8;
        let action = show_progress_rows(ui, connections, max_rows_height, &mut paint_artwork);
        ui.separator();
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), theme::TARGET),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let busy = connections.detection == Detection::Checking
                    || connections.shown_rows().any(|row| {
                        matches!(
                            row.status,
                            Status::Checking | Status::Waiting | Status::Reading { .. }
                        )
                    });
                let mut close = false;
                if busy && connections.background {
                    if ui.add(action_button("Hide progress")).clicked() {
                        connections.hidden = true;
                        ctx.request_repaint();
                    }
                } else {
                    close = ui.add_enabled(!busy, action_button("Close")).clicked();
                }
                (action, close)
            },
        )
        .inner
    })?;

    if first_layout {
        // The first area pass is invisible and only measures the window.
        let top_left = rendered.response.rect.min;
        ctx.data_mut(|data| {
            data.insert_temp(id.with("placed"), true);
            data.insert_temp(id.with("initial-corner"), top_left);
        });
        ctx.request_repaint();
    }
    let (action, close) = rendered.inner?;
    if close || action == Some(Action::EditOffline) {
        connections.dismiss();
    }
    if close {
        on_close();
    }
    action
}

/// Show the Connecting section on Home using the current connection cards.
pub fn show_home_connections(
    ui: &mut egui::Ui,
    connections: &Connections,
    mut paint_artwork: impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
) -> Option<Action> {
    show_connecting(ui, connections, &mut paint_artwork, false)
}

fn show_connecting(
    ui: &mut egui::Ui,
    connections: &Connections,
    paint_artwork: &mut impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
    startup: bool,
) -> Option<Action> {
    let title = if startup {
        "Connecting"
    } else {
        "Connected devices"
    };
    ui.label(RichText::new(title).size(theme::SECTION).strong());
    show_rows(ui, connections, paint_artwork, true, startup)
}

/// Show each supported live family that has no current attachment.
pub fn show_supported(
    ui: &mut egui::Ui,
    connections: &Connections,
    supported: &[(&str, &str)],
    compact: bool,
) {
    ui.add_space(theme::SPACE_8);
    let title = if compact {
        "Supported devices"
    } else {
        "Supported"
    };
    ui.label(RichText::new(title).size(theme::SECTION).strong());
    let models = |ui: &mut egui::Ui| {
        for &(family, name) in supported {
            let mut rows = connections
                .shown_rows()
                .filter(|row| row.device.offline_editor == Some(family));
            if rows.clone().any(row_is_connecting) {
                continue;
            }
            ui.label(name);
            if let Some(row) = rows.find(|row| row.status == Status::Disconnected) {
                status_label(ui, row, Card::Disconnected, "Disconnected");
            }
        }
    };
    if compact {
        ui.horizontal_wrapped(models);
    } else {
        models(ui);
    }
}

fn row_is_connecting(row: &Row) -> bool {
    !matches!(row.status, Status::Unsupported | Status::Disconnected)
}

fn show_progress_rows(
    ui: &mut egui::Ui,
    connections: &Connections,
    height: f32,
    paint_artwork: &mut impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
) -> Option<Action> {
    egui::ScrollArea::vertical()
        .id_salt("connection-rows")
        .max_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            show_rows(ui, connections, paint_artwork, false, false)
        })
        .inner
}

fn show_rows(
    ui: &mut egui::Ui,
    connections: &Connections,
    paint_artwork: &mut impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
    grouped: bool,
    startup: bool,
) -> Option<Action> {
    let mut action = detection_summary(ui, connections, grouped);
    for diagnostic in &connections.diagnostics {
        ui.label(RichText::new(diagnostic).color(theme::DANGER));
    }
    for row in connections
        .shown_rows()
        .filter(|row| !grouped || row_is_connecting(row))
    {
        let row_action = ui
            .push_id(row.attachment.device, |ui| {
                device_row(ui, row, paint_artwork, startup)
            })
            .inner;
        action = action.or(row_action);
    }
    action
}

fn detection_summary(
    ui: &mut egui::Ui,
    connections: &Connections,
    grouped: bool,
) -> Option<Action> {
    let (title, details) = match &connections.detection {
        Detection::Idle | Detection::Checking => ("Checking for devices…", None),
        Detection::Unavailable(reason) => ("Device detection unavailable", Some(reason.as_str())),
        Detection::Failed(reason) => ("Device check failed", Some(reason.as_str())),
        Detection::Complete if !connections.shown_rows().any(row_is_connecting) => (
            "No device connected",
            (!grouped).then_some("No supported device is connected"),
        ),
        _ => return None,
    };
    ui.label(RichText::new(title).size(theme::SECTION).strong());
    if let Some(details) = details {
        ui.label(details);
        if grouped
            && matches!(connections.detection, Detection::Failed(_))
            && ui.add(action_button("Retry")).clicked()
        {
            return Some(Action::RetryDetection);
        }
        if !grouped && ui.add(action_button("Edit offline")).clicked() {
            return Some(Action::EditOffline);
        }
    }
    None
}

fn device_row(
    ui: &mut egui::Ui,
    row: &Row,
    paint_artwork: &mut impl FnMut(&egui::Ui, &'static str, Rect) -> bool,
    startup: bool,
) -> Option<Action> {
    let mut draw = |ui: &mut egui::Ui| {
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
                    if !row
                        .device
                        .artwork
                        .is_some_and(|path| paint_artwork(ui, path, icon))
                    {
                        neutral_icon(ui, icon);
                    }
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        let connected = !row.presence_uncertain
                            && matches!(
                                row.status,
                                Status::Connected
                                    | Status::Unsupported
                                    | Status::Consent(_)
                                    | Status::Skipped(_)
                                    | Status::Waiting
                                    | Status::Reading { .. }
                                    | Status::Complete(_)
                                    | Status::Failed(_)
                            );
                        let title = if connected {
                            format!("{} Connected", row.device.name)
                        } else {
                            row.device.name.clone()
                        };
                        ui.label(RichText::new(title).size(theme::BODY).strong());
                        if row.reconnected
                            && !row.reconnecting_guitar
                            && row.status != Status::Disconnected
                        {
                            ui.label("Reconnected after disconnect");
                        }
                        let action = row_status(ui, row, startup);
                        if !startup
                            && row.offer_guitar_editor
                            && ui.add(action_button("Open guitar editor")).clicked()
                        {
                            return Some(Action::OpenEditor(row.attachment));
                        }
                        action
                    })
                    .inner
                })
                .inner
            })
            .inner
    };
    if !startup || row.presence_uncertain || !matches!(row.status, Status::Complete(_)) {
        return draw(ui);
    }

    // The card senses pointer clicks behind its controls. Open editor
    // remains the keyboard focus target.
    let card = ui.scope_builder(egui::UiBuilder::new().sense(egui::Sense::CLICK), |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        draw(ui)
    });
    card.inner.or_else(|| {
        card.response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            .then_some(Action::OpenEditor(row.attachment))
    })
}

fn row_status(ui: &mut egui::Ui, row: &Row, startup: bool) -> Option<Action> {
    if row.reconnecting_guitar
        && !matches!(
            row.status,
            Status::Disconnected
                | Status::Failed(_)
                | Status::Unverified(_)
                | Status::IdentityBusy
                | Status::UnverifiedFirmware(_)
                | Status::Unsupported
        )
    {
        status_label(ui, row, Card::Checking, "Guitar reconnecting…");
        return None;
    }
    if row.presence_uncertain && row.status != Status::Disconnected {
        status_label(
            ui,
            row,
            Card::PresenceUnverified,
            "Connection temporarily unverified",
        );
        return None;
    }
    match &row.status {
        Status::Checking => status_label(ui, row, Card::Checking, "Checking connection…"),
        Status::Connected => status_label(ui, row, Card::Connected, "Library sync has not started"),
        Status::Starting | Status::Unverified(_) | Status::IdentityBusy => {
            if row.status == Status::Starting {
                status_label(ui, row, Card::Checking, "PODxt Live is still starting.");
            } else if let Status::Unverified(reason) = &row.status {
                status_label(ui, row, Card::IdentityUnverified, "USB identity unverified");
                ui.label(reason);
            } else {
                status_label(
                    ui,
                    row,
                    Card::IdentityBusy,
                    "Another Workbench is using the PODxt Live — close it first.",
                );
            }
            if row.offer_identity_retry && ui.add(action_button("Retry")).clicked() {
                return Some(Action::RetryPodxtIdentity(row.attachment));
            }
            if row.status == Status::Starting {
                return None;
            }
            return offline_editor(ui, row);
        }
        Status::UnverifiedFirmware(reason) => {
            status_label(
                ui,
                row,
                Card::FirmwareUnverified,
                RichText::new("Unverified firmware").color(theme::AMBER),
            );
            ui.label(reason);
            return offline_editor(ui, row);
        }
        Status::Unsupported => {
            status_label(ui, row, Card::Unsupported, "Live connection not supported");
            return offline_editor(ui, row);
        }
        Status::Consent(prompt) => {
            status_label(ui, row, Card::AwaitingConsent, *prompt);
            return ui
                .horizontal_wrapped(|ui| {
                    let download = ui.add(action_button("Download")).clicked();
                    let skip = ui
                        .add(action_button("Skip"))
                        .on_hover_text("Skip the library download and keep the guitar connected.")
                        .clicked();
                    if download {
                        Some(Action::AllowDownload(row.attachment))
                    } else if skip {
                        Some(Action::SkipDownload(row.attachment))
                    } else {
                        None
                    }
                })
                .inner;
        }
        Status::Skipped(reason) => status_label(ui, row, Card::Skipped, *reason),
        Status::Waiting => return waiting(ui, row),
        Status::Reading { done, total, .. } => {
            if row.wait_reason.is_some() {
                return waiting(ui, row);
            }
            status_label(
                ui,
                row,
                Card::SyncProgress {
                    done: *done,
                    total: total.get(),
                },
                format!("Model Sync {done} of {total}"),
            );
            ui.add(
                egui::ProgressBar::new(*done as f32 / total.get() as f32)
                    .desired_width(ui.available_width())
                    .desired_height(theme::SPACE_8),
            );
            return None;
        }
        Status::Complete(library) => {
            let (status, label) = match library {
                LibraryStatus::Checked => (Card::SyncComplete, "Model Sync Complete"),
                LibraryStatus::Reused => (Card::SessionLibraryReused, "Session library reused"),
                LibraryStatus::Reconnected => (Card::Connected, "Connected"),
                LibraryStatus::EarlierAttachment => (
                    Card::SessionLibraryReused,
                    "Earlier session library · source guitar unverified",
                ),
            };
            status_label(ui, row, status, label);
            if *library == LibraryStatus::EarlierAttachment {
                ui.label(
                    "To read the current guitar, choose Download from guitar… in Guitar actions.",
                );
            }
            return (startup && ui.add(action_button("Open editor")).clicked())
                .then_some(Action::OpenEditor(row.attachment));
        }
        Status::Failed(reason) => {
            status_label(
                ui,
                row,
                Card::SyncFailed,
                RichText::new("Sync failed").color(theme::DANGER),
            );
            ui.label(reason);
            return ui
                .add(action_button("Retry"))
                .clicked()
                .then_some(Action::Retry(row.attachment));
        }
        Status::Disconnected => status_label(ui, row, Card::Disconnected, "Disconnected"),
    };
    None
}

fn waiting(ui: &mut egui::Ui, row: &Row) -> Option<Action> {
    let state = Card::Waiting {
        resource_named: row.wait_reason.is_some(),
    };
    if let Some(resource) = row.wait_reason {
        status_label(ui, row, state, format!("Waiting to sync · {resource}"));
    } else {
        status_label(ui, row, state, "Waiting to sync");
    }
    None
}

fn status_label(ui: &mut egui::Ui, row: &Row, status: Card, label: impl Into<egui::WidgetText>) {
    let label = ui.label(label);
    if ui.is_visible()
        && !ui.is_sizing_pass()
        && !ui.ctx().will_discard()
        && ui.is_rect_visible(label.rect)
        && row.last_drawn_status.replace(Some(status)) != Some(status)
    {
        row.status_trace.connection_card(
            row.attachment.device,
            row.attachment.generation,
            row.device.upstream.map(|parent| parent.device),
            status,
        );
    }
}

fn offline_editor(ui: &mut egui::Ui, row: &Row) -> Option<Action> {
    let editor = row.device.offline_editor?;
    ui.add(action_button("Open offline editor"))
        .clicked()
        .then_some(Action::OpenOfflineEditor(editor))
}

fn action_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).min_size(vec2(theme::TARGET, theme::TARGET))
}

fn neutral_icon(ui: &egui::Ui, rect: Rect) {
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_CONTROL, ui.visuals().faint_bg_color);
    let panel = Rect::from_center_size(rect.center(), vec2(26.0, 16.0));
    painter.rect_stroke(
        panel,
        3.0,
        Stroke::new(1.5_f32, ui.visuals().weak_text_color()),
        StrokeKind::Inside,
    );
    for x in [-6.0, 0.0, 6.0] {
        painter.circle_filled(panel.center() + vec2(x, 0.0), 1.5, Color32::GRAY);
    }
}
