//! `loom-launcher` — Pure-Rust multi-mode launcher and `dmenu` replacement for Loom Shell.
//!
//! Reimagines a fast, keyboard-first modal launcher (`drun`, `run`, `window`, `ssh`, `filebrowser`,
//! `clipboard`, `calc`, `emoji`, and `dmenu` stdin piping) inside Loom Shell's Ligne Claire comic
//! design language.

use std::fmt;

/// Built-in launcher interaction modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LauncherMode {
    /// Desktop application entries (`.desktop` files following XDG standards).
    #[default]
    Drun,
    /// Executables discovered in `$PATH`.
    Run,
    /// Live Niri windows across workspaces and columns.
    Window,
    /// SSH hosts parsed from `~/.ssh/config`.
    Ssh,
    /// Quick inline filesystem navigation.
    FileBrowser,
    /// Wayland clipboard history search.
    Clipboard,
    /// Live inline expression calculator.
    Calc,
    /// Unicode emoji and symbol picker.
    Emoji,
    /// Scriptable `dmenu`-compatible stdin/stdout selector.
    Dmenu,
}

impl LauncherMode {
    /// Parses a mode identifier from CLI flags or configuration.
    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        match input {
            "drun" => Some(Self::Drun),
            "run" => Some(Self::Run),
            "window" => Some(Self::Window),
            "ssh" => Some(Self::Ssh),
            "filebrowser" | "files" => Some(Self::FileBrowser),
            "clipboard" => Some(Self::Clipboard),
            "calc" => Some(Self::Calc),
            "emoji" => Some(Self::Emoji),
            "dmenu" => Some(Self::Dmenu),
            _ => None,
        }
    }

    /// Returns the canonical lowercase mode identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Drun => "drun",
            Self::Run => "run",
            Self::Window => "window",
            Self::Ssh => "ssh",
            Self::FileBrowser => "filebrowser",
            Self::Clipboard => "clipboard",
            Self::Calc => "calc",
            Self::Emoji => "emoji",
            Self::Dmenu => "dmenu",
        }
    }
}

impl fmt::Display for LauncherMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Configuration for a launcher invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherConfig {
    /// Initial active mode.
    pub mode: LauncherMode,
    /// Ordered tabs exposed in the launcher mode strip.
    pub enabled_modes: Vec<LauncherMode>,
    /// Show application icons alongside results.
    pub show_icons: bool,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            mode: LauncherMode::Drun,
            enabled_modes: vec![
                LauncherMode::Drun,
                LauncherMode::Window,
                LauncherMode::Run,
                LauncherMode::Clipboard,
                LauncherMode::Calc,
            ],
            show_icons: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LauncherConfig, LauncherMode};

    #[test]
    fn parses_all_modes_cleanly() {
        assert_eq!(LauncherMode::parse("drun"), Some(LauncherMode::Drun));
        assert_eq!(LauncherMode::parse("window"), Some(LauncherMode::Window));
        assert_eq!(LauncherMode::parse("dmenu"), Some(LauncherMode::Dmenu));
        assert_eq!(LauncherMode::parse("unknown"), None);
    }

    #[test]
    fn default_launcher_starts_in_drun_mode() {
        let cfg = LauncherConfig::default();
        assert_eq!(cfg.mode, LauncherMode::Drun);
        assert!(cfg.show_icons);
    }
}
