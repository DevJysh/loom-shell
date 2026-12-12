//! Core domain types and invariants shared across the Loom Shell workspace.

use std::fmt;

/// Default palette bundled with Loom Shell.
pub const DEFAULT_PALETTE: &str = "Anastasya";

/// The four swappable shell layout families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShellFamily {
    /// Edge-anchored comic bar with attached sidebars and capsules.
    #[default]
    Folio,
    /// Dynamic island on any edge paired with a quiet auto-hiding dock.
    Weave,
    /// Floating bar with a unified multi-page spread dashboard.
    Plate,
    /// Grounded taskbar with Start drawer and utility panels.
    Desk,
}

impl ShellFamily {
    /// Returns the next family in the `Super+Shift+W` hot-switch cycle.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Folio => Self::Weave,
            Self::Weave => Self::Plate,
            Self::Plate => Self::Desk,
            Self::Desk => Self::Folio,
        }
    }

    /// Returns the canonical lowercase identifier for configuration and IPC.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Folio => "folio",
            Self::Weave => "weave",
            Self::Plate => "plate",
            Self::Desk => "desk",
        }
    }
}

impl fmt::Display for ShellFamily {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Orthogonal visual styles applicable to any [`ShellFamily`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VisualStyle {
    /// Crisp ink borders, tight corners, offset contact shadows, and subtle paper grain.
    #[default]
    LigneClaire,
    /// High-contrast dark graphic-novel ink treatment.
    NocturneInk,
    /// Calm daytime warm-paper ink surfaces.
    WashiPaper,
    /// Soft frosted compositor blur with hairline ink borders.
    QuietGlass,
}

impl VisualStyle {
    /// Returns the canonical lowercase identifier for configuration and IPC.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LigneClaire => "ligne-claire",
            Self::NocturneInk => "nocturne-ink",
            Self::WashiPaper => "washi-paper",
            Self::QuietGlass => "quiet-glass",
        }
    }
}

impl fmt::Display for VisualStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Hard memory budgets enforced across caches and plugin sandboxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBudget {
    /// Maximum byte budget for the thumbnail, icon, and album-art LRU cache.
    pub texture_cache_bytes: usize,
    /// Maximum heap budget granted to an individual sandboxed plugin instance.
    pub plugin_heap_bytes: usize,
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self {
            texture_cache_bytes: 32 * 1024 * 1024,
            plugin_heap_bytes: 8 * 1024 * 1024,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_PALETTE, MemoryBudget, ShellFamily, VisualStyle};

    #[test]
    fn family_cycle_wraps_cleanly() {
        let start = ShellFamily::Folio;
        assert_eq!(start.next(), ShellFamily::Weave);
        assert_eq!(start.next().next(), ShellFamily::Plate);
        assert_eq!(start.next().next().next(), ShellFamily::Desk);
        assert_eq!(start.next().next().next().next(), ShellFamily::Folio);
    }

    #[test]
    fn defaults_match_design_contract() {
        assert_eq!(DEFAULT_PALETTE, "Anastasya");
        assert_eq!(ShellFamily::default().as_str(), "folio");
        assert_eq!(VisualStyle::default().as_str(), "ligne-claire");
        let budget = MemoryBudget::default();
        assert_eq!(budget.texture_cache_bytes, 32 * 1024 * 1024);
        assert_eq!(budget.plugin_heap_bytes, 8 * 1024 * 1024);
    }
}
