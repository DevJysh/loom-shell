//! Typed JSON-lines IPC contract between `loom-cli` and the running `loom-shell` daemon.

use std::env;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{BarEdge, ThemeMode, VisualStyle};

/// Returns the default Unix domain socket path for Loom Shell IPC.
#[must_use]
pub fn socket_path() -> PathBuf {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from);
    runtime.join("loom-shell.sock")
}

/// Interactive panels that can be toggled over IPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PanelKind {
    /// Application launcher (`Mod+Space`).
    Launcher,
    /// Quick-settings control center (`Mod+S`).
    ControlCenter,
    /// Wallpaper browser & OKLCH extractor (`Mod+Shift+Return`).
    Wallpaper,
    /// Power & session action drawer (`Mod+Shift+Q`).
    Session,
    /// Visual Settings Studio (`Mod+Shift+S`).
    Settings,
    /// Notification history drawer.
    Notifications,
    /// Niri column-aware window switcher.
    WindowSwitcher,
    /// Native file explorer window.
    Files,
}

impl PanelKind {
    /// Parses a panel name from CLI arguments.
    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "launcher" => Some(Self::Launcher),
            "control-center" | "controlcenter" | "cc" => Some(Self::ControlCenter),
            "wallpaper" | "wallpapers" => Some(Self::Wallpaper),
            "session" | "power" => Some(Self::Session),
            "settings" => Some(Self::Settings),
            "notifications" | "notify" => Some(Self::Notifications),
            "window-switcher" | "windows" => Some(Self::WindowSwitcher),
            "files" | "explorer" => Some(Self::Files),
            _ => None,
        }
    }
}

/// Session-level operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionCommand {
    /// Engage `ext-session-lock-v1` lockscreen.
    Lock,
    /// Exit Niri session cleanly.
    Logout,
    /// Suspend system via `logind`.
    Suspend,
    /// Reboot system via `logind`.
    Reboot,
    /// Power off system via `logind`.
    Shutdown,
}

/// `PipeWire` volume controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioCommand {
    /// Step speaker volume up (`+5%`).
    VolumeUp,
    /// Step speaker volume down (`-5%`).
    VolumeDown,
    /// Toggle speaker mute.
    VolumeMute,
    /// Toggle microphone mute.
    MicMute,
}

/// Display backlight controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BrightnessCommand {
    /// Increase backlight brightness (`+5%`).
    Up,
    /// Decrease backlight brightness (`-5%`).
    Down,
}

/// MPRIS playback controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaCommand {
    /// Toggle play/pause on the active player.
    PlayPause,
    /// Stop active playback.
    Stop,
    /// Advance to next track.
    Next,
    /// Return to previous track.
    Previous,
}

/// Live IPC requests handled by `loom-shell`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum IpcRequest {
    /// Health ping.
    Ping,
    /// Toggle a named shell surface.
    PanelToggle {
        /// Target panel.
        panel: PanelKind,
    },
    /// Toggle Visual Settings Studio.
    SettingsToggle,
    /// Trigger a session action (lock, logout, suspend, reboot, shutdown).
    Session {
        /// Target action.
        action: SessionCommand,
    },
    /// Execute a `PipeWire` audio command and display OSD.
    Audio {
        /// Target audio operation.
        action: AudioCommand,
    },
    /// Execute a backlight brightness command and display OSD.
    Brightness {
        /// Direction.
        action: BrightnessCommand,
    },
    /// Control active MPRIS media playback.
    Media {
        /// Playback command.
        action: MediaCommand,
    },
    /// Switch global visual style preset.
    SetStyle {
        /// Target visual style.
        style: VisualStyle,
    },
    /// Apply a named palette and polarity.
    ApplyPalette {
        /// Palette name (e.g. `"Anastasya"`).
        name: String,
        /// Optional dark/light polarity override.
        mode: Option<ThemeMode>,
    },
    /// Set bar screen edge dynamically.
    SetBarEdge {
        /// Target display edge.
        edge: BarEdge,
    },
    /// Toggle wallpaper night-light / redshift tint.
    NightLightToggle,
    /// Toggle notification Do-Not-Disturb mode.
    DndToggle,
    /// Toggle Desktop Canvas Edit Mode.
    DesktopEditToggle,
    /// Reload TOML configuration and Luau plugins from disk.
    ReloadConfig,
    /// Request live diagnostics & memory metrics.
    Doctor,
    /// Gracefully shut down the shell daemon.
    Quit,
}

/// Live process memory and Wayland object metrics returned by `loom doctor --mem`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MemoryDiagnostics {
    /// Process resident set size in KiB read from `/proc/self/statm`.
    pub rss_kib: u64,
    /// Active Wayland surfaces managed by `loom-qs`.
    pub active_surfaces: usize,
    /// Total UI arena nodes across active surfaces.
    pub arena_nodes: usize,
    /// Cached thumbnail / texture bytes in LRU cache.
    pub cache_used_bytes: usize,
    /// Hard cap on LRU texture cache bytes.
    pub cache_max_bytes: usize,
    /// Active sandboxed Luau plugins loaded.
    pub active_plugins: usize,
    /// Cumulative notification history entries stored.
    pub stored_notifications: usize,
}

/// Full runtime status returned by `IpcRequest::Doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DoctorReport {
    /// Running shell version.
    pub version: String,
    /// Connected Niri output count.
    pub outputs: usize,
    /// Active Niri workspaces count.
    pub workspaces: usize,
    /// Tracked Niri windows count.
    pub windows: usize,
    /// Active bar edge.
    pub bar_edge: BarEdge,
    /// Active visual style.
    pub style: VisualStyle,
    /// Active palette name.
    pub palette: String,
    /// Active theme mode.
    pub mode: ThemeMode,
    /// Live memory metrics.
    pub memory: MemoryDiagnostics,
}

/// Response returned by `loom-shell` over IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum IpcResponse {
    /// Request succeeded cleanly.
    Ok {
        /// Concise status summary.
        message: String,
    },
    /// Diagnostic payload response.
    Doctor {
        /// Runtime diagnostics report.
        report: DoctorReport,
    },
    /// Request failed with diagnostic reason.
    Error {
        /// Human-readable error explanation.
        error: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{AudioCommand, IpcRequest, IpcResponse, PanelKind};

    #[test]
    fn ipc_roundtrips_cleanly_over_json() {
        let req = IpcRequest::PanelToggle {
            panel: PanelKind::Launcher,
        };
        let line = serde_json::to_string(&req).expect("serialize");
        let parsed: IpcRequest = serde_json::from_str(&line).expect("deserialize");
        assert_eq!(req, parsed);

        let audio = IpcRequest::Audio {
            action: AudioCommand::VolumeUp,
        };
        let audio_json = serde_json::to_string(&audio).expect("serialize");
        assert!(audio_json.contains("volume-up"));

        let resp = IpcResponse::Ok {
            message: "toggled".to_owned(),
        };
        let resp_json = serde_json::to_string(&resp).expect("serialize");
        let resp_back: IpcResponse = serde_json::from_str(&resp_json).expect("deserialize");
        assert_eq!(resp, resp_back);
    }
}
