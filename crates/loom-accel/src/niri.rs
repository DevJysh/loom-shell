//! Niri Wayland compositor IPC client and persistent event-stream subscriber.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tracing::{debug, warn};

use crate::discover_niri_socket;

/// Connected Niri output metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NiriOutput {
    /// Output connector name (`eDP-1`, `DP-1`, etc.).
    pub name: String,
    /// Display manufacturer string.
    #[serde(default)]
    pub make: String,
    /// Display model string.
    #[serde(default)]
    pub model: String,
    /// Preferred or active logical dimensions (`width, height`).
    #[serde(default)]
    pub logical_size: Option<(u32, u32)>,
}

/// Niri workspace descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NiriWorkspace {
    /// Internal compositor workspace ID.
    pub id: u64,
    /// 1-based workspace index on its output.
    pub idx: u8,
    /// Optional workspace name.
    #[serde(default)]
    pub name: Option<String>,
    /// Output connector name hosting this workspace.
    #[serde(default)]
    pub output: Option<String>,
    /// True if workspace demands attention.
    #[serde(default)]
    pub is_urgent: bool,
    /// True if active on its output.
    #[serde(default)]
    pub is_active: bool,
    /// True if currently focused globally.
    #[serde(default)]
    pub is_focused: bool,
    /// Currently active window ID inside this workspace.
    #[serde(default)]
    pub active_window_id: Option<u64>,
}

/// Niri window layout coordinates inside scrolling strip.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NiriWindowLayout {
    /// `(column_idx, tile_idx)` inside the scrolling workspace layout.
    #[serde(default)]
    pub pos_in_scrolling_layout: Option<(usize, usize)>,
    /// Window size in logical pixels `(width, height)`.
    #[serde(default)]
    pub window_size: (i32, i32),
}

/// Niri window descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiriWindow {
    /// Unique compositor window ID.
    pub id: u64,
    /// Window title.
    #[serde(default)]
    pub title: Option<String>,
    /// Wayland `app_id`.
    #[serde(default)]
    pub app_id: Option<String>,
    /// Process ID owning the window.
    #[serde(default)]
    pub pid: Option<i32>,
    /// Hosting workspace ID.
    #[serde(default)]
    pub workspace_id: Option<u64>,
    /// True if window currently has keyboard focus.
    #[serde(default)]
    pub is_focused: bool,
    /// True if floating above tiled columns.
    #[serde(default)]
    pub is_floating: bool,
    /// True if window has requested urgent attention.
    #[serde(default)]
    pub is_urgent: bool,
    /// Scrolling strip placement metadata.
    #[serde(default)]
    pub layout: NiriWindowLayout,
}

/// Live synchronized snapshot of Niri compositor state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NiriState {
    /// True when connected to the Niri IPC socket.
    pub connected: bool,
    /// Connected outputs keyed by connector name.
    pub outputs: BTreeMap<String, NiriOutput>,
    /// Sorted list of workspaces.
    pub workspaces: Vec<NiriWorkspace>,
    /// Tracked windows sorted by workspace and scrolling position.
    pub windows: Vec<NiriWindow>,
    /// Available XKB layout display names.
    pub keyboard_layouts: Vec<String>,
    /// Active XKB layout index.
    pub current_keyboard_layout: usize,
    /// Whether Niri Overview mode is currently open.
    pub overview_open: bool,
}

impl NiriState {
    /// Returns the currently focused window, if any.
    #[must_use]
    pub fn focused_window(&self) -> Option<&NiriWindow> {
        self.windows.iter().find(|w| w.is_focused)
    }

    /// Returns the currently focused workspace, if any.
    #[must_use]
    pub fn focused_workspace(&self) -> Option<&NiriWorkspace> {
        self.workspaces.iter().find(|ws| ws.is_focused)
    }

    /// Returns the active keyboard layout short label.
    #[must_use]
    pub fn active_keyboard_layout_name(&self) -> &str {
        self.keyboard_layouts
            .get(self.current_keyboard_layout)
            .map_or("US", String::as_str)
    }

    /// Applies a single JSON line received from Niri's `EventStream`.
    ///
    /// Returns `true` if state was recognized and updated.
    pub fn apply_event_json(&mut self, line: &str) -> bool {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            return false;
        };
        let Some(obj) = value.as_object() else {
            return false;
        };

        if let Some(ws) = obj.get("WorkspacesChanged") {
            if let Some(list) = ws.get("workspaces") {
                if let Ok(mut parsed) = serde_json::from_value::<Vec<NiriWorkspace>>(list.clone()) {
                    parsed.sort_by_key(|w| (w.output.clone(), w.idx));
                    self.workspaces = parsed;
                    return true;
                }
            }
        }

        if let Some(act) = obj.get("WorkspaceActivated") {
            let id = act.get("id").and_then(serde_json::Value::as_u64);
            let focused = act
                .get("focused")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if let Some(target_id) = id {
                let target_output = self
                    .workspaces
                    .iter()
                    .find(|w| w.id == target_id)
                    .and_then(|w| w.output.clone());
                for ws in &mut self.workspaces {
                    if ws.output == target_output {
                        ws.is_active = ws.id == target_id;
                    }
                    if focused {
                        ws.is_focused = ws.id == target_id;
                    }
                }
                return true;
            }
        }

        if let Some(urg) = obj.get("WorkspaceUrgencyChanged") {
            if let (Some(id), Some(urgent)) = (
                urg.get("id").and_then(serde_json::Value::as_u64),
                urg.get("urgent").and_then(serde_json::Value::as_bool),
            ) {
                if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == id) {
                    ws.is_urgent = urgent;
                    return true;
                }
            }
        }

        if let Some(wins) = obj.get("WindowsChanged") {
            if let Some(list) = wins.get("windows") {
                if let Ok(mut parsed) = serde_json::from_value::<Vec<NiriWindow>>(list.clone()) {
                    sort_windows(&mut parsed);
                    self.windows = parsed;
                    return true;
                }
            }
        }

        if let Some(opened) = obj.get("WindowOpenedOrChanged") {
            if let Some(win_val) = opened.get("window") {
                if let Ok(win) = serde_json::from_value::<NiriWindow>(win_val.clone()) {
                    if win.is_focused {
                        for existing in &mut self.windows {
                            existing.is_focused = false;
                        }
                    }
                    if let Some(slot) = self.windows.iter_mut().find(|w| w.id == win.id) {
                        *slot = win;
                    } else {
                        self.windows.push(win);
                    }
                    sort_windows(&mut self.windows);
                    return true;
                }
            }
        }

        if let Some(closed) = obj.get("WindowClosed") {
            if let Some(id) = closed.get("id").and_then(serde_json::Value::as_u64) {
                self.windows.retain(|w| w.id != id);
                return true;
            }
        }

        if let Some(focus) = obj.get("WindowFocusChanged") {
            let focused_id = focus.get("id").and_then(serde_json::Value::as_u64);
            for win in &mut self.windows {
                win.is_focused = Some(win.id) == focused_id;
            }
            return true;
        }

        if let Some(urg) = obj.get("WindowUrgencyChanged") {
            if let (Some(id), Some(urgent)) = (
                urg.get("id").and_then(serde_json::Value::as_u64),
                urg.get("urgent").and_then(serde_json::Value::as_bool),
            ) {
                if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                    win.is_urgent = urgent;
                    return true;
                }
            }
        }

        if let Some(kbs) = obj.get("KeyboardLayoutsChanged") {
            if let Some(layouts) = kbs.get("keyboard_layouts") {
                if let Some(names) = layouts.get("names").and_then(serde_json::Value::as_array) {
                    self.keyboard_layouts = names
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect();
                }
                if let Some(idx) = layouts
                    .get("current_idx")
                    .and_then(serde_json::Value::as_u64)
                {
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        self.current_keyboard_layout = idx as usize;
                    }
                }
                return true;
            }
        }

        if let Some(kb) = obj.get("KeyboardLayoutSwitched") {
            if let Some(idx) = kb.get("idx").and_then(serde_json::Value::as_u64) {
                #[allow(clippy::cast_possible_truncation)]
                {
                    self.current_keyboard_layout = idx as usize;
                }
                return true;
            }
        }

        if let Some(ov) = obj.get("OverviewOpenedOrClosed") {
            if let Some(is_open) = ov.get("is_open").and_then(serde_json::Value::as_bool) {
                self.overview_open = is_open;
                return true;
            }
        }

        false
    }
}

fn sort_windows(windows: &mut [NiriWindow]) {
    windows.sort_by_key(|w| {
        (
            w.workspace_id.unwrap_or(u64::MAX),
            w.layout
                .pos_in_scrolling_layout
                .unwrap_or((usize::MAX, usize::MAX)),
            w.id,
        )
    });
}

/// Sends a single Niri IPC request string (e.g. `"\"Outputs\""` or `"\"Workspaces\""`) and reads
/// the one-line JSON response.
///
/// # Errors
///
/// Returns an `std::io::Error` if the socket is unavailable or fails I/O.
pub async fn send_raw_request(socket_path: &Path, request_json: &str) -> std::io::Result<String> {
    let stream = UnixStream::connect(socket_path).await?;
    let (reader, mut writer) = stream.into_split();
    writer.write_all(request_json.as_bytes()).await?;
    writer.write_all(b"\n").await?;
    writer.shutdown().await?;

    let mut buf_reader = BufReader::new(reader);
    let mut line = String::new();
    buf_reader.read_line(&mut line).await?;
    Ok(line)
}

/// Queries connected outputs directly from Niri IPC.
pub async fn query_outputs(socket_path: &Path) -> BTreeMap<String, NiriOutput> {
    let mut result = BTreeMap::new();
    let Ok(line) = send_raw_request(socket_path, "\"Outputs\"").await else {
        return result;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) else {
        return result;
    };
    let Some(outputs) = val
        .get("Ok")
        .and_then(|ok| ok.get("Outputs"))
        .and_then(serde_json::Value::as_object)
    else {
        return result;
    };

    for (name, item) in outputs {
        let make = item
            .get("make")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let model = item
            .get("model")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let logical_size = item.get("logical").and_then(|l| {
            let w = l.get("width")?.as_u64()?;
            let h = l.get("height")?.as_u64()?;
            #[allow(clippy::cast_possible_truncation)]
            Some((w as u32, h as u32))
        });
        result.insert(
            name.clone(),
            NiriOutput {
                name: name.clone(),
                make,
                model,
                logical_size,
            },
        );
    }

    result
}

/// Queries active workspaces and windows once for initial startup hydration or `loom doctor`.
pub async fn query_initial_state(socket_path: &Path) -> NiriState {
    let mut state = NiriState {
        connected: true,
        outputs: query_outputs(socket_path).await,
        ..NiriState::default()
    };

    if let Ok(line) = send_raw_request(socket_path, "\"Workspaces\"").await {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
            if let Some(arr) = val.get("Ok").and_then(|ok| ok.get("Workspaces")) {
                if let Ok(mut ws) = serde_json::from_value::<Vec<NiriWorkspace>>(arr.clone()) {
                    ws.sort_by_key(|w| (w.output.clone(), w.idx));
                    state.workspaces = ws;
                }
            }
        }
    }

    if let Ok(line) = send_raw_request(socket_path, "\"Windows\"").await {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
            if let Some(arr) = val.get("Ok").and_then(|ok| ok.get("Windows")) {
                if let Ok(mut wins) = serde_json::from_value::<Vec<NiriWindow>>(arr.clone()) {
                    sort_windows(&mut wins);
                    state.windows = wins;
                }
            }
        }
    }

    state
}

/// Focuses a Niri workspace by numeric reference ID or index.
///
/// # Errors
///
/// Returns an `std::io::Error` if `$NIRI_SOCKET` is absent or the IPC write fails.
pub async fn focus_workspace_id(id: u64) -> std::io::Result<()> {
    let sock = discover_niri_socket().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "NIRI_SOCKET is not set")
    })?;
    let payload = serde_json::json!({
        "Action": {
            "FocusWorkspace": {
                "reference": { "Id": id }
            }
        }
    });
    let _ = send_raw_request(&sock, &payload.to_string()).await?;
    Ok(())
}

/// Focuses a Niri window by ID.
///
/// # Errors
///
/// Returns an `std::io::Error` if `$NIRI_SOCKET` is absent or the IPC write fails.
pub async fn focus_window_id(id: u64) -> std::io::Result<()> {
    let sock = discover_niri_socket().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "NIRI_SOCKET is not set")
    })?;
    let payload = serde_json::json!({
        "Action": {
            "FocusWindow": { "id": id }
        }
    });
    let _ = send_raw_request(&sock, &payload.to_string()).await?;
    Ok(())
}

/// Synchronous helper focusing a Niri workspace from UI callbacks without spawning a runtime.
/// Synchronous helper focusing a Niri workspace from UI callbacks without spawning a runtime.
///
/// # Errors
/// Returns an I/O error if `NIRI_SOCKET` cannot be reached or rejects the action.
pub fn focus_workspace_id_sync(id: u64) -> std::io::Result<()> {
    let payload = serde_json::json!({
        "Action": { "FocusWorkspace": { "reference": { "Id": id } } }
    });
    send_raw_request_sync(&payload.to_string())
}

/// Synchronous helper focusing a Niri window from UI callbacks without spawning a runtime.
///
/// # Errors
/// Returns an I/O error if `NIRI_SOCKET` cannot be reached or rejects the action.
pub fn focus_window_id_sync(id: u64) -> std::io::Result<()> {
    let payload = serde_json::json!({
        "Action": { "FocusWindow": { "id": id } }
    });
    send_raw_request_sync(&payload.to_string())
}

/// Synchronous helper toggling Niri Overview from UI callbacks.
///
/// # Errors
/// Returns an I/O error if `NIRI_SOCKET` cannot be reached or rejects the action.
pub fn toggle_overview_sync() -> std::io::Result<()> {
    let payload = serde_json::json!({
        "Action": { "ToggleOverview": {} }
    });
    send_raw_request_sync(&payload.to_string())
}

fn send_raw_request_sync(request_json: &str) -> std::io::Result<()> {
    use std::io::Write;
    let sock = discover_niri_socket().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "NIRI_SOCKET is not set")
    })?;
    let mut stream = std::os::unix::net::UnixStream::connect(sock)?;
    stream.write_all(request_json.as_bytes())?;
    stream.write_all(b"\n")?;
    Ok(())
}

/// Toggles Niri's native overview mode.
///
/// # Errors
///
/// Returns an `std::io::Error` if `$NIRI_SOCKET` is absent or the IPC write fails.
pub async fn toggle_overview() -> std::io::Result<()> {
    let sock = discover_niri_socket().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "NIRI_SOCKET is not set")
    })?;
    let payload = serde_json::json!({
        "Action": { "ToggleOverview": {} }
    });
    let _ = send_raw_request(&sock, &payload.to_string()).await?;
    Ok(())
}

/// Runs the background Niri IPC `EventStream` subscription loop, automatically reconnecting on
/// socket reset.
pub async fn run_event_stream_loop<F>(mut on_state: F)
where
    F: FnMut(NiriState) + Send,
{
    let mut backoff = Duration::from_millis(250);
    loop {
        let Some(socket_path) = discover_niri_socket() else {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        };

        let outputs = query_outputs(&socket_path).await;
        match UnixStream::connect(&socket_path).await {
            Ok(stream) => {
                backoff = Duration::from_millis(250);
                let (reader, mut writer) = stream.into_split();
                if let Err(err) = writer.write_all(b"\"EventStream\"\n").await {
                    warn!("failed to subscribe to Niri EventStream: {err}");
                    tokio::time::sleep(backoff).await;
                    continue;
                }
                let mut state = NiriState {
                    connected: true,
                    outputs,
                    ..NiriState::default()
                };
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if line.trim().is_empty() {
                        continue;
                    }
                    if state.apply_event_json(&line) {
                        debug!("niri state updated ({} windows)", state.windows.len());
                        on_state(state.clone());
                    }
                }
            }
            Err(err) => {
                warn!(
                    "failed to connect to Niri socket {}: {err}",
                    socket_path.display()
                );
            }
        }

        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod tests {
    use super::NiriState;

    #[test]
    fn parses_real_niri_events() {
        let mut state = NiriState::default();
        let ws_event = r#"{"WorkspacesChanged":{"workspaces":[{"id":4,"idx":2,"name":null,"output":"eDP-1","is_urgent":false,"is_active":false,"is_focused":false,"active_window_id":null},{"id":1,"idx":1,"name":null,"output":"eDP-1","is_urgent":false,"is_active":true,"is_focused":true,"active_window_id":2}]}}"#;
        assert!(state.apply_event_json(ws_event));
        assert_eq!(state.workspaces.len(), 2);
        assert_eq!(state.workspaces[0].idx, 1);
        assert_eq!(state.focused_workspace().map(|w| w.id), Some(1));

        let win_event = r#"{"WindowsChanged":{"windows":[{"id":2,"title":"Ghostty","app_id":"com.mitchellh.ghostty","pid":1234,"workspace_id":1,"is_focused":true,"is_floating":false,"is_urgent":false,"layout":{"pos_in_scrolling_layout":[1,1],"window_size":[1828,1040]}}]}}"#;
        assert!(state.apply_event_json(win_event));
        assert_eq!(
            state.focused_window().and_then(|w| w.title.as_deref()),
            Some("Ghostty")
        );

        let ov_event = r#"{"OverviewOpenedOrClosed":{"is_open":true}}"#;
        assert!(state.apply_event_json(ov_event));
        assert!(state.overview_open);
    }
}
