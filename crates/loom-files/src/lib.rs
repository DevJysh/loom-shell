//! `loom-files` — Native pure-Rust Wayland file explorer and `XDG Desktop Portal` picker.
//!
//! Built on the same rendering stack as Loom Shell (`loom-qs`) with multi-tab and split-pane
//! views, non-blocking I/O, `FreeDesktop` thumbnail cache reuse, rich side previews, archive
//! inspection/extraction, Trash support, and undo/redo history.

pub mod fs_ops;
pub mod portal;
pub mod thumbs;
pub mod ui;

use std::fmt;
use std::path::PathBuf;

/// Directory browsing layout modes supported by `loom-files`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FileViewMode {
    /// Visual icon and thumbnail grid.
    #[default]
    Grid,
    /// Sortable detailed list with metadata columns.
    List,
    /// Hierarchical multi-column Miller browser.
    MillerColumns,
}

impl FileViewMode {
    /// Parses a view mode flag (`grid`, `list`, or `miller`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "grid" => Some(Self::Grid),
            "list" => Some(Self::List),
            "miller" | "columns" => Some(Self::MillerColumns),
            _ => None,
        }
    }

    /// Returns the canonical lowercase identifier for configuration and CLI flags.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::List => "list",
            Self::MillerColumns => "miller",
        }
    }
}

impl fmt::Display for FileViewMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Configuration for a `loom-files` window instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerConfig {
    /// Initial directory opened on startup.
    pub initial_path: PathBuf,
    /// Active layout mode.
    pub view: FileViewMode,
    /// Show the side preview panel for images, text, and archives.
    pub show_preview: bool,
    /// Show dotfiles and hidden entries.
    pub show_hidden: bool,
    /// Enable split-pane browsing.
    pub split_view: bool,
}

impl Default for ExplorerConfig {
    fn default() -> Self {
        Self {
            initial_path: dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
            view: FileViewMode::Grid,
            show_preview: true,
            show_hidden: false,
            split_view: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ExplorerConfig, FileViewMode};

    #[test]
    fn explorer_defaults_to_grid_with_preview() {
        let cfg = ExplorerConfig::default();
        assert_eq!(cfg.view, FileViewMode::Grid);
        assert_eq!(cfg.view.as_str(), "grid");
        assert!(cfg.show_preview);
        assert!(!cfg.show_hidden);
    }
}
