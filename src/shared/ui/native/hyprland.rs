//! Wayland's Winit backend exposes focus but no workspace visibility.
//! Hyprland's documented IPC supplies that separate observation.

use super::{Operation, WindowEvent, WindowSource};
use serde::Deserialize;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_millis(250);
const MAX_REPLY: u64 = 1024 * 1024;

pub(super) fn observe(log: Operation) -> Option<Arc<()>> {
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    if instance.is_empty() {
        return None;
    }
    let directory = runtime.join("hypr").join(instance);
    let lifetime = Arc::new(());
    let running = Arc::downgrade(&lifetime);
    std::thread::Builder::new()
        .name("hyprland-window-log".into())
        .spawn(move || {
            let _ = listen(&directory, running, |event| {
                log.window(event, WindowSource::Hyprland);
            });
        })
        .ok()?;
    Some(lifetime)
}

fn listen(
    directory: &Path,
    running: Weak<()>,
    mut record: impl FnMut(WindowEvent),
) -> io::Result<()> {
    // Subscribe first so changes during the initial snapshot are queued.
    let stream = UnixStream::connect(directory.join(".socket2.sock"))?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    let mut events = BufReader::new(stream);
    let mut line = Vec::new();
    let mut state = WindowState::default();
    let command = directory.join(".socket.sock");
    let pid = std::process::id();
    let snapshot = || {
        let clients = query::<Vec<Client>>(&command, b"j/clients")?;
        let monitors = query::<Vec<Monitor>>(&command, b"j/monitors")?;
        Some((clients, monitors))
    };
    if let Some((clients, monitors)) = snapshot() {
        state.sample(&clients, &monitors, pid, &mut record);
    }
    while running.strong_count() > 0 {
        match events.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {
                if let Ok(line) = std::str::from_utf8(&line)
                    && let Some((kind, data)) = line.trim_end().split_once(">>")
                {
                    if matches!(
                        kind,
                        "openwindow"
                            | "closewindow"
                            | "workspacev2"
                            | "activespecial"
                            | "activespecialv2"
                            | "movewindowv2"
                            | "moveworkspacev2"
                            | "pin"
                            | "monitoraddedv2"
                            | "monitorremovedv2"
                            | "configreloaded"
                            | "minimized"
                    ) && let Some((clients, monitors)) = snapshot()
                    {
                        state.sample(&clients, &monitors, pid, &mut record);
                    }
                    if kind == "minimized" {
                        state.minimize_request(data, &mut record);
                    }
                }
                line.clear();
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                // read_until retains a partial record across timeouts.
            }
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

fn query<T: serde::de::DeserializeOwned>(socket: &Path, command: &[u8]) -> Option<T> {
    let mut stream = UnixStream::connect(socket).ok()?;
    stream.set_write_timeout(Some(TIMEOUT)).ok()?;
    stream.set_read_timeout(Some(TIMEOUT)).ok()?;
    stream.write_all(command).ok()?;
    let mut reply = Vec::new();
    stream.take(MAX_REPLY).read_to_end(&mut reply).ok()?;
    serde_json::from_slice(&reply).ok()
}

#[derive(Deserialize)]
struct Workspace {
    id: i64,
}

#[derive(Deserialize)]
struct Client {
    address: String,
    pid: i64,
    workspace: Workspace,
    monitor: i64,
    mapped: bool,
    hidden: bool,
    pinned: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Monitor {
    id: i64,
    active_workspace: Workspace,
    special_workspace: Workspace,
}

#[derive(Default)]
struct WindowState {
    address: Option<String>,
    shown: Option<bool>,
}

impl WindowState {
    fn sample(
        &mut self,
        clients: &[Client],
        monitors: &[Monitor],
        pid: u32,
        record: &mut impl FnMut(WindowEvent),
    ) {
        let mut owned = clients.iter().filter(|client| client.pid == i64::from(pid));
        // Both apps use a single native root. An ambiguous match yields no sample.
        let Some(client) = owned.next().filter(|_| owned.next().is_none()) else {
            self.address = None;
            return;
        };
        let shown = client.mapped
            && !client.hidden
            && monitors.iter().any(|monitor| {
                monitor.id == client.monitor
                    && (client.pinned
                        || monitor.active_workspace.id == client.workspace.id
                        || (monitor.special_workspace.id != 0
                            && monitor.special_workspace.id == client.workspace.id))
            });
        if self.address.as_deref() != Some(&client.address) {
            self.address = Some(client.address.clone());
            self.shown = None;
        }
        if self.shown.replace(shown) != Some(shown) {
            record(if shown {
                WindowEvent::Shown
            } else {
                WindowEvent::Hidden
            });
        }
    }

    fn minimize_request(&self, data: &str, record: &mut impl FnMut(WindowEvent)) {
        if let Some((address, state)) = data.split_once(',')
            && self.address.as_deref().and_then(|id| id.strip_prefix("0x")) == Some(address)
        {
            match state {
                "1" => record(WindowEvent::MinimizeRequested),
                "0" => record(WindowEvent::RestoreRequested),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_visibility_and_minimize_requests_only_track_the_own_window() {
        let clients = serde_json::from_str::<Vec<Client>>(
            r#"[
            {"pid":10,"address":"0xff","workspace":{"id":1},"monitor":0,
             "mapped":true,"hidden":false,"pinned":false,"title":"other window"},
            {"pid":20,"address":"0xee","workspace":{"id":2},"monitor":0,
             "mapped":true,"hidden":false,"pinned":false,"title":"private preset"}
        ]"#,
        )
        .unwrap();
        let mut monitors = serde_json::from_str::<Vec<Monitor>>(
            r#"[
            {"id":0,"activeWorkspace":{"id":2},"specialWorkspace":{"id":0}},
            {"id":1,"activeWorkspace":{"id":4},"specialWorkspace":{"id":0}}
        ]"#,
        )
        .unwrap();
        let mut state = WindowState::default();
        let mut events = Vec::new();
        let mut record = |event| events.push(event);
        state.sample(&clients, &monitors, 20, &mut record);
        monitors[0].active_workspace.id = 4;
        monitors[1].active_workspace.id = 2;
        state.sample(&clients, &monitors, 20, &mut record);
        state.sample(&clients, &monitors, 20, &mut record);
        state.minimize_request("ff,1", &mut record);
        state.minimize_request("ee,1", &mut record);
        state.minimize_request("ee,0", &mut record);
        monitors[0].active_workspace.id = 2;
        state.sample(&clients, &monitors, 20, &mut record);
        assert_eq!(
            events,
            [
                WindowEvent::Shown,
                WindowEvent::Hidden,
                WindowEvent::MinimizeRequested,
                WindowEvent::RestoreRequested,
                WindowEvent::Shown,
            ]
        );
    }
}
