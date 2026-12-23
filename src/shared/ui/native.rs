//! Root-window presentation and session diagnostics shared by the two desktop apps.

use crate::session_log::{Endpoint, Operation, Severity, WindowEvent, WindowSource, current};
use eframe::egui::{self, ViewportBuilder, ViewportId};
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
mod hyprland;

/// Launch a desktop app with the common presentation and window logging policy.
pub fn run(
    title: &str,
    viewport: ViewportBuilder,
    backend: &str,
    endpoint: Endpoint,
    create: eframe::AppCreator<'_>,
) -> eframe::Result {
    #[cfg(target_os = "linux")]
    let wayland = uses_wayland(
        backend,
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("WAYLAND_SOCKET").ok().as_deref(),
    );
    #[cfg(not(target_os = "linux"))]
    let wayland = false;
    let options = native_options(viewport, backend, wayland);
    let log = current()
        .filter(|log| log.accepting() && log.status().level <= Severity::Info)
        .map(|log| Operation::with_log(log, endpoint));

    #[cfg(target_os = "linux")]
    let _visibility = log
        .as_ref()
        .filter(|_| wayland)
        .and_then(|log| hyprland::observe(log.clone()));

    eframe::run_native(
        title,
        options,
        Box::new(move |creation| {
            if let Some(log) = log {
                observe_viewport(&creation.egui_ctx, wayland, log);
            }
            create(creation)
        }),
    )
}

#[cfg(target_os = "linux")]
fn uses_wayland(backend: &str, display: Option<&str>, socket: Option<&str>) -> bool {
    match backend {
        "wayland" => true,
        "x11" => false,
        // Match the pinned Winit backend selection for auto, including XWayland sessions.
        _ => display
            .filter(|value| !value.is_empty())
            .or(socket)
            .is_some_and(|value| !value.is_empty()),
    }
}

fn native_options(
    viewport: ViewportBuilder,
    _backend: &str,
    wayland: bool,
) -> eframe::NativeOptions {
    eframe::NativeOptions {
        #[cfg(not(windows))]
        renderer: eframe::Renderer::Glow,
        #[cfg(windows)]
        renderer: eframe::Renderer::Wgpu,
        #[cfg(windows)]
        wgpu_options: windows_wgpu_options(),
        // Glow swaps on the event-loop thread. A Wayland workspace can stop sending
        // frame callbacks while that thread still needs to dispatch compositor pings.
        // Keep egui's input, worker and timer-driven repaints with swap interval zero.
        vsync: !wayland,
        viewport,
        #[cfg(target_os = "linux")]
        event_loop_builder: match _backend {
            "x11" => Some(Box::new(|builder| {
                use winit::platform::x11::EventLoopBuilderExtX11;
                builder.with_x11();
            })),
            "wayland" => Some(Box::new(|builder| {
                use winit::platform::wayland::EventLoopBuilderExtWayland;
                builder.with_wayland();
            })),
            _ => None,
        },
        ..Default::default()
    }
}

#[cfg(windows)]
fn windows_wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetupCreateNew {
            // DXGI also enumerates WARP when a hardware adapter is unavailable.
            instance_descriptor: wgpu::InstanceDescriptor {
                backends: wgpu::Backends::DX12,
                ..Default::default()
            },
            ..Default::default()
        }
        .into(),
        ..Default::default()
    }
}

fn observe_viewport(ctx: &egui::Context, wayland: bool, log: Operation) {
    let state = Mutex::new(ViewportState::default());
    ctx.on_begin_pass(
        "window session log",
        Arc::new(move |ctx| {
            if ctx.viewport_id() == ViewportId::ROOT {
                ctx.input(|input| {
                    state.lock().unwrap().observe(input, wayland, |event| {
                        log.window(event, WindowSource::Viewport);
                    });
                });
            }
        }),
    );
}

#[derive(Default)]
struct ViewportState {
    focused: Option<bool>,
    minimized: Option<bool>,
}

impl ViewportState {
    fn observe(
        &mut self,
        input: &egui::InputState,
        wayland: bool,
        mut record: impl FnMut(WindowEvent),
    ) {
        for event in &input.raw.events {
            if let egui::Event::WindowFocused(focused) = event {
                self.focus(*focused, &mut record);
            }
        }
        if let Some(focused) = input.viewport().focused {
            self.focus(focused, &mut record);
        }
        // egui-winit substitutes false for Wayland's unknown minimize state.
        if !wayland
            && let Some(minimized) = input.viewport().minimized
            && self.minimized != Some(minimized)
        {
            let previous = self.minimized.replace(minimized);
            if minimized {
                record(WindowEvent::Minimized);
                record(WindowEvent::Hidden);
            } else {
                if previous.is_some() {
                    record(WindowEvent::Restored);
                }
                record(WindowEvent::Shown);
            }
        }
    }

    fn focus(&mut self, focused: bool, record: &mut impl FnMut(WindowEvent)) {
        if self.focused.replace(focused) != Some(focused) {
            record(if focused {
                WindowEvent::Focused
            } else {
                WindowEvent::Unfocused
            });
        }
    }
}

/// Models a hidden compositor that sends no frame-ready callback.
#[cfg(all(test, target_os = "linux"))]
pub struct HiddenWaylandViewport(eframe::NativeOptions);

#[cfg(all(test, target_os = "linux"))]
impl Default for HiddenWaylandViewport {
    fn default() -> Self {
        Self(native_options(ViewportBuilder::default(), "wayland", true))
    }
}

#[cfg(all(test, target_os = "linux"))]
impl HiddenWaylandViewport {
    pub fn redraw(&self, ctx: &egui::Context, update: impl FnMut(&egui::Context)) {
        assert!(
            !self.0.vsync,
            "a synchronized swap would wait for the hidden compositor"
        );
        let mut input = egui::RawInput {
            focused: false,
            ..Default::default()
        };
        input.viewports.get_mut(&ViewportId::ROOT).unwrap().focused = Some(false);
        let _ = ctx.run(input, update);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::SessionLog;

    #[cfg(target_os = "linux")]
    #[test]
    fn only_wayland_disables_the_glow_swap_interval() {
        for (backend, display, socket, wayland) in [
            ("wayland", None, None, true),
            ("x11", Some("wayland-1"), Some("7"), false),
            ("auto", Some("wayland-1"), None, true),
            ("auto", Some(""), Some("7"), true),
            ("auto", None, Some(""), false),
            ("auto", None, None, false),
        ] {
            let selected = uses_wayland(backend, display, socket);
            assert_eq!(selected, wayland);
            let options = native_options(ViewportBuilder::default(), backend, selected);
            assert_eq!(options.vsync, !wayland);
        }
    }

    #[test]
    fn window_records_are_timestamped_redacted_and_deduplicated() {
        let dir = tempfile::tempdir().unwrap();
        let (log, guard) = SessionLog::open(Some(dir.path().to_owned()), Severity::Info);
        let ctx = egui::Context::default();
        observe_viewport(&ctx, false, Operation::with_log(&log, Endpoint::Workbench));
        for (focused, minimized) in [(true, false), (false, true), (false, true), (true, false)] {
            let mut input = egui::RawInput {
                focused,
                events: vec![egui::Event::WindowFocused(focused)],
                ..Default::default()
            };
            let info = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
            info.focused = Some(focused);
            info.minimized = Some(minimized);
            info.title = Some("private window title".into());
            let _ = ctx.run(input, |_| {});
        }
        drop(guard);

        let contents = std::fs::read_to_string(log.status().path.unwrap()).unwrap();
        assert!(!contents.contains("private window title"));
        let events: Vec<String> = contents
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .filter(|row| row["category"] == "window")
            .map(|row| {
                assert!(row["unix_ms"].as_u64().unwrap() > 0);
                assert_eq!(row["endpoint"], "workbench");
                assert_eq!(row["source"], "viewport");
                row["event"].as_str().unwrap().to_owned()
            })
            .collect();
        assert_eq!(
            events,
            [
                "focused",
                "shown",
                "unfocused",
                "minimized",
                "hidden",
                "focused",
                "restored",
                "shown"
            ]
        );
    }
}
