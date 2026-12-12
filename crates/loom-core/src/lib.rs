//! Core domain types and invariants shared across the Loom Shell workspace.

use std::fmt;

/// Default palette bundled with Loom Shell.
pub const DEFAULT_PALETTE: &str = "Anastasya";

/// Screen edge where a primary bar or panel anchors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BarEdge {
    /// Anchored to the left display edge.
    #[default]
    Left,
    /// Anchored to the right display edge.
    Right,
    /// Anchored to the top display edge.
    Top,
    /// Anchored to the bottom display edge.
    Bottom,
}

impl BarEdge {
    /// Returns the canonical lowercase identifier for configuration and IPC.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// Returns `true` when the bar renders vertically along a side edge.
    #[must_use]
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

impl fmt::Display for BarEdge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Visual styles applicable across all Loom Shell surfaces.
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
    use super::{BarEdge, MemoryBudget, VisualStyle, DEFAULT_PALETTE};

    #[test]
    fn bar_edge_orientation_matches_side() {
        assert!(BarEdge::Left.is_vertical());
        assert!(BarEdge::Right.is_vertical());
        assert!(!BarEdge::Top.is_vertical());
        assert!(!BarEdge::Bottom.is_vertical());
    }

    #[test]
    fn defaults_match_design_contract() {
        assert_eq!(DEFAULT_PALETTE, "Anastasya");
        assert_eq!(BarEdge::default().as_str(), "left");
        assert_eq!(VisualStyle::default().as_str(), "ligne-claire");
        let budget = MemoryBudget::default();
        assert_eq!(budget.texture_cache_bytes, 32 * 1024 * 1024);
        assert_eq!(budget.plugin_heap_bytes, 8 * 1024 * 1024);
    }
}
