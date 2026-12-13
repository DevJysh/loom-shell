//! Core domain types, configuration contracts, color systems, and utilities for Loom Shell.

pub mod cache;
pub mod config;
pub mod fuzzy;
pub mod ipc;
pub mod palette;
pub mod spring;
pub mod templates;

use std::fmt;

use serde::{Deserialize, Serialize};

/// Default palette bundled with Loom Shell.
pub const DEFAULT_PALETTE: &str = "Anastasya";

/// Screen edge where a primary bar or panel anchors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarEdge {
    /// Anchored to the top display edge.
    #[default]
    Top,
    /// Anchored to the bottom display edge.
    Bottom,
    /// Anchored to the left display edge.
    Left,
    /// Anchored to the right display edge.
    Right,
}

impl BarEdge {
    /// Parses a bar edge from a lowercase string.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Self::Top),
            "bottom" => Some(Self::Bottom),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    /// Returns the canonical lowercase identifier for configuration and IPC.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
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
    /// Parses a visual style identifier.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "ligne-claire" | "ligne_claire" => Some(Self::LigneClaire),
            "nocturne-ink" | "nocturne_ink" => Some(Self::NocturneInk),
            "washi-paper" | "washi_paper" => Some(Self::WashiPaper),
            "quiet-glass" | "quiet_glass" => Some(Self::QuietGlass),
            _ => None,
        }
    }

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

/// Color mode selection for theme resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    /// Dark graphic-novel mode (*Anastasya Winter*).
    #[default]
    Dark,
    /// Light porcelain-snow mode (*Anastasya Snow*).
    Light,
}

impl ThemeMode {
    /// Parses a theme mode string (`dark` or `light`).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    /// Returns the canonical lowercase mode name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    /// Toggles between dark and light mode.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

impl fmt::Display for ThemeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Hard memory budgets enforced across caches and plugin sandboxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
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
    use super::{BarEdge, MemoryBudget, ThemeMode, VisualStyle, DEFAULT_PALETTE};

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
        assert_eq!(BarEdge::default().as_str(), "top");
        assert_eq!(VisualStyle::default().as_str(), "ligne-claire");
        assert_eq!(ThemeMode::default().as_str(), "dark");
        let budget = MemoryBudget::default();
        assert_eq!(budget.texture_cache_bytes, 32 * 1024 * 1024);
        assert_eq!(budget.plugin_heap_bytes, 8 * 1024 * 1024);
    }
}
