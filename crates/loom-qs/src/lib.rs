//! `loom-qs` — Pure-Rust declarative Wayland UI runtime for Loom Shell.
//!
//! Designed around arena-backed UI trees, damage-driven frame pacing, RAII Wayland surface
//! ownership, and custom GPU comic shaders.

use loom_core::{MemoryBudget, ShellFamily, VisualStyle};

/// Wayland surface role managed by the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceRole {
    /// Edge-anchored panel (`zwlr_layer_shell_v1`).
    Bar,
    /// Floating overlay such as launcher, OSD, or notifications.
    Overlay,
    /// Desktop widget canvas rendered on the background layer.
    DesktopCanvas,
    /// Attached popup menu or tooltip (`xdg_popup`).
    Popup,
    /// Full-screen session lock surface (`ext-session-lock-v1`).
    SessionLock,
}

/// Snapshot of active runtime configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RuntimeConfig {
    /// Active shell layout family.
    pub family: ShellFamily,
    /// Active visual style preset.
    pub style: VisualStyle,
    /// Enforced memory caps for texture caches and sandboxed plugins.
    pub budget: MemoryBudget,
}

#[cfg(test)]
mod tests {
    use super::RuntimeConfig;
    use loom_core::{ShellFamily, VisualStyle};

    #[test]
    fn runtime_config_uses_folio_ligne_claire_by_default() {
        let cfg = RuntimeConfig::default();
        assert_eq!(cfg.family, ShellFamily::Folio);
        assert_eq!(cfg.style, VisualStyle::LigneClaire);
    }
}
