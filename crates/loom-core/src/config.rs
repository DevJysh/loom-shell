//! Full TOML configuration schema, loader, and validator for Loom Shell.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::spring::MotionPreset;
use crate::{BarEdge, MemoryBudget, ThemeMode, VisualStyle, DEFAULT_PALETTE};

/// Errors emitted while loading or saving Loom Shell configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// I/O error reading or writing a TOML configuration file.
    #[error("configuration I/O error on `{path}`: {source}")]
    Io {
        /// File path involved.
        path: PathBuf,
        /// Underlying OS error.
        source: std::io::Error,
    },
    /// TOML syntax or schema mismatch.
    #[error("failed to parse `{path}`: {source}")]
    TomlDecode {
        /// File path involved.
        path: PathBuf,
        /// TOML parse error.
        source: toml::de::Error,
    },
    /// TOML serialization failure.
    #[error("failed to serialize configuration: {0}")]
    TomlEncode(#[from] toml::ser::Error),
}

/// Bar visibility and reveal policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AutoHideMode {
    /// Bar stays permanently anchored and reserves exclusive compositor space.
    #[default]
    AlwaysVisible,
    /// Bar slides off-screen until the pointer touches the screen edge.
    AutoHide,
    /// Bar reveals when workspaces change or active workspace has no windows.
    SmartAutoHide,
}

/// Wallpaper and lockscreen GPU transition effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransitionKind {
    /// Smooth ink bleed reveal from edge to center.
    #[default]
    InkWash,
    /// Crisp editorial page wipe.
    PageWipe,
    /// Symmetric frost diamond iris transition.
    Diamond,
    /// Soft melting vertical stripes.
    Melt,
}

/// Motion tuning section (`[motion]` inside `shell.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionSection {
    /// Selected curve preset (`calm`, `snappy`, `instant`).
    pub preset: MotionPreset,
    /// Spring stiffness coefficient.
    pub spring_stiffness: f32,
    /// Spring damping coefficient.
    pub spring_damping: f32,
    /// Disable motion transitions and snap immediately.
    pub reduce_motion: bool,
}

impl Default for MotionSection {
    fn default() -> Self {
        Self {
            preset: MotionPreset::Calm,
            spring_stiffness: 320.0,
            spring_damping: 35.8,
            reduce_motion: false,
        }
    }
}

/// Panel placement and sizing configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelSection {
    /// Placement strategy for the launcher (`floating` or `attached`).
    pub launcher_placement: String,
    /// Width of the launcher overlay in logical pixels.
    pub launcher_width: u32,
    /// Placement strategy for Control Center.
    pub control_center_placement: String,
    /// Width of Control Center in logical pixels.
    pub control_center_width: u32,
    /// Sidebar layout inside Control Center (`full`, `compact`, `hidden`).
    pub control_center_sidebar: String,
    /// Window switcher style (`carousel` or `grid`).
    pub window_switcher_style: String,
}

impl Default for PanelSection {
    fn default() -> Self {
        Self {
            launcher_placement: "floating".to_owned(),
            launcher_width: 760,
            control_center_placement: "attached".to_owned(),
            control_center_width: 700,
            control_center_sidebar: "compact".to_owned(),
            window_switcher_style: "carousel".to_owned(),
        }
    }
}

/// Notification popup defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsSection {
    /// Anchor position (`top_right`, `top_left`, `bottom_right`, `bottom_left`).
    pub position: String,
    /// Notification toast width in logical pixels.
    pub width: u32,
    /// Border stroke width in logical pixels.
    pub border_width: f32,
    /// Show timeout progress bar on toasts.
    pub show_progress_bar: bool,
    /// Default auto-dismiss timeout in milliseconds.
    pub timeout_ms: u64,
}

impl Default for NotificationsSection {
    fn default() -> Self {
        Self {
            position: "top_right".to_owned(),
            width: 370,
            border_width: 2.0,
            show_progress_bar: true,
            timeout_ms: 4800,
        }
    }
}

/// On-screen display (OSD) configuration for volume/brightness feedback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OsdSection {
    /// Enable OSD pills.
    pub enabled: bool,
    /// Anchor position (`top_center` or `bottom_center`).
    pub position: String,
    /// Auto-hide delay in milliseconds.
    pub hide_delay_ms: u64,
}

impl Default for OsdSection {
    fn default() -> Self {
        Self {
            enabled: true,
            position: "top_center".to_owned(),
            hide_delay_ms: 1400,
        }
    }
}

/// Optional bottom or edge application dock configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockSection {
    /// Enable the optional standalone application dock.
    pub enabled: bool,
    /// Dock edge (`bottom`, `left`, `right`, `top`).
    pub position: BarEdge,
    /// Automatically hide dock until hovered or workspace empty.
    pub auto_hide: AutoHideMode,
    /// Pinned desktop application IDs or names.
    pub pinned_apps: Vec<String>,
}

impl Default for DockSection {
    fn default() -> Self {
        Self {
            enabled: false,
            position: BarEdge::Bottom,
            auto_hide: AutoHideMode::SmartAutoHide,
            pinned_apps: vec![
                "librewolf".to_owned(),
                "ghostty".to_owned(),
                "loom-files".to_owned(),
            ],
        }
    }
}

/// Core `[shell]` settings stored in `shell.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellSection {
    /// Active visual style preset.
    pub style: VisualStyle,
    /// Enable built-in Polkit authentication dialog agent.
    pub polkit_agent: bool,
    /// User avatar path for Control Center and Lockscreen.
    pub avatar_path: String,
    /// UI body font family.
    pub font_family: String,
    /// Display/masthead font family.
    pub display_font: String,
    /// Editorial serif accent font family.
    pub accent_font: String,
    /// Monospace telemetry font family.
    pub mono_font: String,
    /// Default panel corner radius in logical pixels.
    pub corner_radius: f32,
    /// Default ink border thickness in logical pixels.
    pub border_width: f32,
    /// Horizontal offset of comic contact shadows.
    pub shadow_offset_x: f32,
    /// Vertical offset of comic contact shadows.
    pub shadow_offset_y: f32,
    /// Subtle paper grain overlay opacity (`0.0..=0.2`).
    pub paper_grain_opacity: f32,
    /// Subtle halftone accent opacity (`0.0..=0.2`).
    pub halftone_opacity: f32,
    /// `strftime` format for bar and lockscreen time.
    pub time_format: String,
    /// `strftime` format for date readouts.
    pub date_format: String,
    /// Hard memory limits for caches and sandboxed plugins.
    pub budget: MemoryBudget,
}

impl Default for ShellSection {
    fn default() -> Self {
        Self {
            style: VisualStyle::LigneClaire,
            polkit_agent: true,
            avatar_path: "~/.face".to_owned(),
            font_family: "Space Grotesk".to_owned(),
            display_font: "Bebas Neue".to_owned(),
            accent_font: "Cinzel".to_owned(),
            mono_font: "JetBrains Mono".to_owned(),
            corner_radius: 2.0,
            border_width: 2.0,
            shadow_offset_x: 4.0,
            shadow_offset_y: 4.0,
            paper_grain_opacity: 0.04,
            halftone_opacity: 0.05,
            time_format: "%H:%M".to_owned(),
            date_format: "%A, %d %b".to_owned(),
            budget: MemoryBudget::default(),
        }
    }
}

/// Top-level `shell.toml` file wrapper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ShellConfigFile {
    /// General shell look and typography.
    pub shell: ShellSection,
    /// Spring motion configuration.
    pub motion: MotionSection,
    /// Panel placement and dimensions.
    pub panel: PanelSection,
    /// Notification toast preferences.
    pub notifications: NotificationsSection,
    /// OSD preferences.
    pub osd: OsdSection,
    /// Optional app dock configuration.
    pub dock: DockSection,
}

/// Per-output override inside `bar.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BarOutputOverride {
    /// Override bar enabled state on this output.
    pub enabled: Option<bool>,
    /// Override edge placement on this output.
    pub position: Option<BarEdge>,
    /// Override bar thickness on this output.
    pub thickness: Option<u32>,
    /// Override auto-hide behavior on this output.
    pub auto_hide: Option<AutoHideMode>,
}

/// Configuration for a single bar instance (`[bar.primary]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarInstanceConfig {
    /// Whether this bar renders.
    pub enabled: bool,
    /// Edge where the bar anchors.
    pub position: BarEdge,
    /// Bar height (horizontal) or width (vertical) in logical pixels.
    pub thickness: u32,
    /// Outer inner padding inside bar frame.
    pub padding: u32,
    /// Spacing between widget capsules.
    pub widget_spacing: u32,
    /// Gap between screen edge and bar frame.
    pub margin_edge: i32,
    /// Gap along bar ends.
    pub margin_ends: i32,
    /// Bar frame corner radius.
    pub radius: f32,
    /// Bar border stroke width.
    pub border_width: f32,
    /// Draw individual comic capsules around bar widgets.
    pub capsule: bool,
    /// Capsule stroke thickness.
    pub capsule_border_width: f32,
    /// Draw offset comic contact shadow under bar and capsules.
    pub contact_shadow: bool,
    /// Horizontal offset for contact shadows.
    pub shadow_offset_x: f32,
    /// Vertical offset for contact shadows.
    pub shadow_offset_y: f32,
    /// Reserve exclusive zone with compositor when `AlwaysVisible`.
    pub reserve_space: bool,
    /// Auto-hide behavior.
    pub auto_hide: AutoHideMode,
    /// Reveal delay in milliseconds when hovering edge.
    pub auto_hide_delay_ms: u64,
    /// Left / start widget cluster.
    pub start: Vec<String>,
    /// Center widget cluster.
    pub center: Vec<String>,
    /// Right / end widget cluster.
    pub end: Vec<String>,
    /// Per-output overrides keyed by Wayland output name (`eDP-1`, `DP-1`, etc.).
    pub outputs: HashMap<String, BarOutputOverride>,
}

impl Default for BarInstanceConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            position: BarEdge::Top,
            thickness: 40,
            padding: 8,
            widget_spacing: 6,
            margin_edge: 8,
            margin_ends: 10,
            radius: 3.0,
            border_width: 2.0,
            capsule: true,
            capsule_border_width: 1.75,
            contact_shadow: true,
            shadow_offset_x: 2.0,
            shadow_offset_y: 2.0,
            reserve_space: true,
            auto_hide: AutoHideMode::AlwaysVisible,
            auto_hide_delay_ms: 180,
            start: vec![
                "crest".to_owned(),
                "active_window".to_owned(),
                "media".to_owned(),
                "tray".to_owned(),
                "updates".to_owned(),
            ],
            center: vec!["workspace_dock".to_owned()],
            end: vec![
                "audio".to_owned(),
                "network".to_owned(),
                "battery".to_owned(),
                "sysmon".to_owned(),
                "clock".to_owned(),
                "night_light".to_owned(),
                "notifications".to_owned(),
            ],
            outputs: HashMap::new(),
        }
    }
}

/// Top-level `bar.toml` wrapper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarConfigFile {
    /// Ordered list of active bar keys.
    pub order: Vec<String>,
    /// Primary segmented comic bar configuration.
    pub primary: BarInstanceConfig,
}

impl Default for BarConfigFile {
    fn default() -> Self {
        Self {
            order: vec!["primary".to_owned()],
            primary: BarInstanceConfig::default(),
        }
    }
}

/// `bar.toml` root table (`[bar]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BarRootFile {
    /// Nested `[bar]` configuration table.
    pub bar: BarConfigFile,
}

/// Palette source selection (`palette` or `wallpaper` dynamic OKLCH extraction).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeSource {
    /// Use a named JSON palette file (default: `Anastasya`).
    #[default]
    Palette,
    /// Extract a dynamic OKLCH palette from the active desktop wallpaper.
    Wallpaper,
}

/// External template sync settings (`[theme.templates]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeTemplatesSection {
    /// Write generated theme files whenever theme/palette/wallpaper changes.
    pub enabled: bool,
    /// Target apps (`niri`, `gtk3`, `gtk4`, `qt`, `ghostty`, `alacritty`, `kitty`, `btop`).
    pub targets: Vec<String>,
}

impl Default for ThemeTemplatesSection {
    fn default() -> Self {
        Self {
            enabled: true,
            targets: vec![
                "niri".to_owned(),
                "gtk3".to_owned(),
                "gtk4".to_owned(),
                "qt".to_owned(),
                "ghostty".to_owned(),
                "alacritty".to_owned(),
                "btop".to_owned(),
            ],
        }
    }
}

/// Theme configuration inside `[theme]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSection {
    /// Color source (`palette` or `wallpaper`).
    pub source: ThemeSource,
    /// Named palette to load when `source = "palette"`.
    pub palette: String,
    /// Color polarity (`dark` or `light`).
    pub mode: ThemeMode,
    /// Synchronize desktop color-scheme preference.
    pub sync_color_scheme: bool,
    /// Active wallpaper path.
    pub wallpaper: String,
    /// Wallpaper transition animation style.
    pub wallpaper_transition: TransitionKind,
    /// Atomic template export settings.
    pub templates: ThemeTemplatesSection,
}

impl Default for ThemeSection {
    fn default() -> Self {
        Self {
            source: ThemeSource::Palette,
            palette: DEFAULT_PALETTE.to_owned(),
            mode: ThemeMode::Dark,
            sync_color_scheme: true,
            wallpaper: String::new(),
            wallpaper_transition: TransitionKind::InkWash,
            templates: ThemeTemplatesSection::default(),
        }
    }
}

/// Top-level `theme.toml` wrapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ThemeConfigFile {
    /// `[theme]` section.
    pub theme: ThemeSection,
}

/// Placement record for one widget on the Desktop Canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopWidgetPlacement {
    /// Unique placement ID.
    pub id: String,
    /// Built-in kind (`chronicle-clock`, `telemetry`, `media-deck`, or plugin `author/name`).
    pub kind: String,
    /// Wayland output name (`"*"` matches primary output).
    pub output: String,
    /// X coordinate on the 16px grid.
    pub x: i32,
    /// Y coordinate on the 16px grid.
    pub y: i32,
    /// Width in logical pixels.
    pub width: u32,
    /// Height in logical pixels.
    pub height: u32,
    /// Z-order stacking index.
    pub z_index: i32,
    /// Whether this widget is active.
    pub enabled: bool,
}

impl Default for DesktopWidgetPlacement {
    fn default() -> Self {
        Self {
            id: "chronicle-clock".to_owned(),
            kind: "chronicle-clock".to_owned(),
            output: "*".to_owned(),
            x: 48,
            y: 72,
            width: 384,
            height: 224,
            z_index: 1,
            enabled: true,
        }
    }
}

/// Desktop Canvas configuration (`desktop.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopConfigFile {
    /// Enable background desktop widget canvas.
    pub enabled: bool,
    /// Snap grid cell size in logical pixels (`16` default).
    pub grid_cell_size: u32,
    /// Show grid guidelines during Edit Mode.
    pub show_grid_in_edit_mode: bool,
    /// Highlight calm low-clutter wallpaper regions when placing widgets.
    pub avoid_busy_regions: bool,
    /// Placed desktop widgets.
    pub widgets: Vec<DesktopWidgetPlacement>,
}

impl Default for DesktopConfigFile {
    fn default() -> Self {
        Self {
            enabled: true,
            grid_cell_size: 16,
            show_grid_in_edit_mode: true,
            avoid_busy_regions: true,
            widgets: vec![
                DesktopWidgetPlacement::default(),
                DesktopWidgetPlacement {
                    id: "telemetry".to_owned(),
                    kind: "telemetry".to_owned(),
                    output: "*".to_owned(),
                    x: 48,
                    y: 312,
                    width: 384,
                    height: 192,
                    z_index: 2,
                    enabled: true,
                },
                DesktopWidgetPlacement {
                    id: "media-deck".to_owned(),
                    kind: "media-deck".to_owned(),
                    output: "*".to_owned(),
                    x: 48,
                    y: 520,
                    width: 384,
                    height: 160,
                    z_index: 3,
                    enabled: true,
                },
            ],
        }
    }
}

/// Calm Lockscreen configuration (`lockscreen.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockscreenConfigFile {
    /// Enable `ext-session-lock-v1` lockscreen.
    pub enabled: bool,
    /// Engage lockscreen automatically before `logind` suspend.
    pub lock_before_suspend: bool,
    /// Optional passwordless unlock grace window in seconds after locking (`0` disables).
    pub grace_period_secs: u64,
    /// Optional custom lockscreen wallpaper path (defaults to active wallpaper / Anastasya dark canvas).
    pub wallpaper: String,
    /// GPU transition on lock/unlock.
    pub transition: TransitionKind,
    /// Transition duration in milliseconds.
    pub transition_duration_ms: u64,
    /// Show password reveal eye toggle.
    pub show_password_reveal: bool,
    /// Show live MPRIS media controls on lockscreen.
    pub show_media: bool,
    /// Show Caps Lock warning indicator.
    pub show_caps_lock: bool,
    /// Show active XKB layout indicator.
    pub show_keyboard_layout: bool,
    /// Show suspend/reboot/poweroff quick buttons on lockscreen.
    pub show_session_buttons: bool,
}

impl Default for LockscreenConfigFile {
    fn default() -> Self {
        Self {
            enabled: true,
            lock_before_suspend: true,
            grace_period_secs: 0,
            wallpaper: String::new(),
            transition: TransitionKind::InkWash,
            transition_duration_ms: 450,
            show_password_reveal: true,
            show_media: true,
            show_caps_lock: true,
            show_keyboard_layout: true,
            show_session_buttons: true,
        }
    }
}

/// Unified runtime configuration loaded from `~/.config/loom/`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoomConfig {
    /// `shell.toml` settings.
    pub shell: ShellConfigFile,
    /// `bar.toml` settings.
    pub bar: BarConfigFile,
    /// `theme.toml` settings.
    pub theme: ThemeConfigFile,
    /// `desktop.toml` settings.
    pub desktop: DesktopConfigFile,
    /// `lockscreen.toml` settings.
    pub lockscreen: LockscreenConfigFile,
}

impl LoomConfig {
    /// Returns the user Loom Shell config directory (`~/.config/loom`).
    #[must_use]
    pub fn config_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("loom")
    }

    /// Loads configuration from `~/.config/loom/`, falling back to defaults for any missing file.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if an existing TOML file is unreadable or syntactically invalid.
    pub fn load_or_default() -> Result<Self, ConfigError> {
        Self::load_from_dir(&Self::config_dir())
    }

    /// Loads configuration from an explicit directory, falling back to defaults when files are absent.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if an existing TOML file fails I/O or TOML deserialization.
    pub fn load_from_dir(dir: &Path) -> Result<Self, ConfigError> {
        let shell: ShellConfigFile = read_toml_or_default(&dir.join("shell.toml"))?;
        let bar_root: BarRootFile = read_toml_or_default(&dir.join("bar.toml"))?;
        let theme: ThemeConfigFile = read_toml_or_default(&dir.join("theme.toml"))?;
        let desktop: DesktopConfigFile = read_toml_or_default(&dir.join("desktop.toml"))?;
        let lockscreen: LockscreenConfigFile = read_toml_or_default(&dir.join("lockscreen.toml"))?;

        Ok(Self {
            shell,
            bar: bar_root.bar,
            theme,
            desktop,
            lockscreen,
        })
    }

    /// Saves all configuration files atomically into `~/.config/loom/`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if directories cannot be created or files cannot be written.
    pub fn save(&self) -> Result<(), ConfigError> {
        self.save_to_dir(&Self::config_dir())
    }

    /// Saves all configuration files atomically into `dir`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] on serialization or filesystem write failure.
    pub fn save_to_dir(&self, dir: &Path) -> Result<(), ConfigError> {
        fs::create_dir_all(dir).map_err(|source| ConfigError::Io {
            path: dir.to_path_buf(),
            source,
        })?;

        write_toml_atomic(&dir.join("shell.toml"), &self.shell)?;
        write_toml_atomic(
            &dir.join("bar.toml"),
            &BarRootFile {
                bar: self.bar.clone(),
            },
        )?;
        write_toml_atomic(&dir.join("theme.toml"), &self.theme)?;
        write_toml_atomic(&dir.join("desktop.toml"), &self.desktop)?;
        write_toml_atomic(&dir.join("lockscreen.toml"), &self.lockscreen)?;
        Ok(())
    }

    /// Resolves effective bar configuration for a specific output name (`eDP-1`, etc.).
    #[must_use]
    pub fn bar_for_output(&self, output_name: &str) -> BarInstanceConfig {
        let mut resolved = self.bar.primary.clone();
        if let Some(ov) = resolved.outputs.get(output_name).cloned() {
            if let Some(enabled) = ov.enabled {
                resolved.enabled = enabled;
            }
            if let Some(pos) = ov.position {
                resolved.position = pos;
            }
            if let Some(thick) = ov.thickness {
                resolved.thickness = thick;
            }
            if let Some(auto_hide) = ov.auto_hide {
                resolved.auto_hide = auto_hide;
            }
        }
        resolved
    }
}

fn read_toml_or_default<T>(path: &Path) -> Result<T, ConfigError>
where
    T: Default + for<'de> Deserialize<'de>,
{
    if !path.exists() {
        return Ok(T::default());
    }
    let raw = fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&raw).map_err(|source| ConfigError::TomlDecode {
        path: path.to_path_buf(),
        source,
    })
}

fn write_toml_atomic<T>(path: &Path, value: &T) -> Result<(), ConfigError>
where
    T: Serialize,
{
    let text = toml::to_string_pretty(value)?;
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text).map_err(|source| ConfigError::Io {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::{AutoHideMode, BarOutputOverride, LoomConfig};
    use crate::{BarEdge, ThemeMode, VisualStyle, DEFAULT_PALETTE};

    #[test]
    fn loads_repo_defaults_cleanly() {
        let repo_defaults =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/defaults");
        let cfg = LoomConfig::load_from_dir(&repo_defaults).expect("defaults must parse cleanly");
        assert_eq!(cfg.shell.shell.style, VisualStyle::LigneClaire);
        assert_eq!(cfg.bar.primary.position, BarEdge::Top);
        assert_eq!(cfg.bar.primary.thickness, 40);
        assert_eq!(cfg.theme.theme.palette, DEFAULT_PALETTE);
        assert_eq!(cfg.theme.theme.mode, ThemeMode::Dark);
    }

    #[test]
    fn resolves_per_output_bar_overrides() {
        let mut cfg = LoomConfig::default();
        cfg.bar.primary.outputs.insert(
            "DP-1".to_owned(),
            BarOutputOverride {
                enabled: Some(true),
                position: Some(BarEdge::Bottom),
                thickness: Some(44),
                auto_hide: Some(AutoHideMode::SmartAutoHide),
            },
        );
        let dp1 = cfg.bar_for_output("DP-1");
        assert_eq!(dp1.position, BarEdge::Bottom);
        assert_eq!(dp1.thickness, 44);
        assert_eq!(dp1.auto_hide, AutoHideMode::SmartAutoHide);

        let edp1 = cfg.bar_for_output("eDP-1");
        assert_eq!(edp1.position, BarEdge::Top);
    }
}
