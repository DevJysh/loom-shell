//! `loom-accel` — Background native accelerator daemon for Loom Shell.
//!
//! Offloads Niri IPC event streaming, OKLCH wallpaper color extraction, busy-region sampling,
//! bounded-LRU thumbnail caching, hardware telemetry, fuzzy search, D-Bus notifications, and
//! MPRIS/PipeWire audio analysis away from the UI rendering loop.

pub mod apps;
pub mod audio;
pub mod brightness;
pub mod calc;
pub mod clipboard;
pub mod media;
pub mod niri;
pub mod notifications;
pub mod state;
pub mod sysmon;
pub mod wallpaper;

use std::env;
use std::path::PathBuf;

/// Environment variable exported by Niri pointing to its IPC Unix socket.
pub const NIRI_SOCKET_ENV: &str = "NIRI_SOCKET";

/// Discovers the active Niri IPC socket path from the current environment.
#[must_use]
pub fn discover_niri_socket() -> Option<PathBuf> {
    env::var_os(NIRI_SOCKET_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::NIRI_SOCKET_ENV;

    #[test]
    fn niri_socket_env_matches_upstream_name() {
        assert_eq!(NIRI_SOCKET_ENV, "NIRI_SOCKET");
    }
}
