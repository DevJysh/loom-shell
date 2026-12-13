//! Shared runtime state, theme resolution, and helper transitions for `loom-shell`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use loom_accel::state::AccelDaemon;
use loom_accel::wallpaper::{
    analyze_wallpaper, load_thumbnail_cached, load_wallpaper_cover, BusyGrid, DecodedImage,
};
use loom_core::config::{AutoHideMode, LoomConfig, ThemeSource};
use loom_core::ipc::{
    AudioCommand, BrightnessCommand, IpcRequest, MediaCommand, PanelKind, SessionCommand,
};
use loom_core::palette::{Palette, PaletteScheme};
use loom_core::spring::{Spring, SpringConfig};
use loom_core::templates::{sync_templates, TemplateTarget};
use loom_core::{BarEdge, ThemeMode, VisualStyle};
use loom_files::portal::PickerMode;
use loom_files::ui::ExplorerState;
use loom_files::ExplorerConfig;
use loom_launcher::{LauncherConfig, LauncherEngine};
use loom_qs::sandbox::PluginHost;
use tracing::{info, warn};

/// Transient OSD readout banner (volume / mic / brightness).
#[derive(Debug, Clone)]
pub struct OsdState {
    /// Display label (`"VOLUME"`, `"MUTED"`, `"BRIGHTNESS"`, etc.).
    pub label: String,
    /// Normalized fill percentage (`0..=100`).
    pub percent: u8,
    /// True if muted state applies.
    pub muted: bool,
    /// Expiration deadline.
    pub expires_at: Instant,
}

/// Active tab inside the Visual Settings Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    /// Bar edge, thickness, capsule, and auto-hide settings.
    #[default]
    Bar,
    /// Visual style, palette, dark/light polarity, and template sync.
    StyleTheme,
    /// Desktop canvas grid and widget layout.
    Desktop,
    /// Lockscreen transition, grace window, and privacy toggles.
    Lockscreen,
    /// Loaded sandboxed Luau plugins & budgets.
    Plugins,
}

/// Lockscreen input and auth status.
#[derive(Debug, Default)]
pub struct LockscreenState {
    /// Typed password buffer (never logged).
    pub password: String,
    /// Show typed characters temporarily when toggled.
    pub reveal_password: bool,
    /// Caps Lock state reported by Wayland keyboard modifiers.
    pub caps_lock: bool,
    /// Timestamp when session lock engaged.
    pub locked_at: Option<Instant>,
    /// Error banner shown after failed PAM attempt.
    pub error_message: Option<String>,
}

/// Native Polkit authentication dialog state.
#[derive(Debug, Clone)]
pub struct PolkitPromptState {
    /// Requested Polkit action description.
    pub message: String,
    /// Typed password buffer.
    pub password: String,
    /// Optional status feedback.
    pub status: Option<String>,
}

/// Animated spring bank tracked by `loom-shell`.
#[derive(Debug)]
pub struct ShellSprings {
    /// Overlay reveal interpolation (`0.0..=1.0`).
    pub panel_reveal: Spring,
    /// Bar hover/auto-hide slide factor (`0.0` hidden .. `1.0` visible).
    pub bar_reveal: Spring,
}

impl ShellSprings {
    /// Initializes springs from configuration.
    #[must_use]
    pub fn new(cfg: &LoomConfig) -> Self {
        let mut sc = SpringConfig::from_preset(cfg.shell.motion.preset);
        sc.reduce_motion = cfg.shell.motion.reduce_motion;
        Self {
            panel_reveal: Spring::new(1.0, sc),
            bar_reveal: Spring::new(1.0, sc),
        }
    }

    /// Steps active springs and returns true if any spring is still animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = !self.panel_reveal.is_settled();
        let b = !self.bar_reveal.is_settled();
        if a {
            self.panel_reveal.step(dt_secs);
        }
        if b {
            self.bar_reveal.step(dt_secs);
        }
        a || b
    }

    /// Returns true while any spring has not converged.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        !self.panel_reveal.is_settled() || !self.bar_reveal.is_settled()
    }
}

/// Master state held by the Wayland shell coordinator.
pub struct ShellAppState {
    /// Active TOML configuration.
    pub config: LoomConfig,
    /// Loaded dual-polarity palette.
    pub palette: Palette,
    /// Resolved color scheme for active polarity.
    pub scheme: PaletteScheme,
    /// Background system telemetry & Niri IPC handle.
    pub accel: AccelDaemon,
    /// Multi-mode comic launcher engine.
    pub launcher: LauncherEngine,
    /// Optional embedded `loom-files` explorer window state.
    pub explorer: Option<ExplorerState>,
    /// Sandboxed Luau plugin host.
    pub plugin_host: PluginHost,
    /// Currently open popup/overlay panel.
    pub active_panel: Option<PanelKind>,
    /// Desktop canvas edit mode flag.
    pub desktop_edit_mode: bool,
    /// Transient OSD banner.
    pub osd: Option<OsdState>,
    /// Lockscreen state.
    pub lockscreen: LockscreenState,
    /// Active Polkit authentication modal, if any.
    pub polkit_prompt: Option<PolkitPromptState>,
    /// Active Settings Studio tab.
    pub settings_tab: SettingsTab,
    /// Highlighted wallpaper index inside Wallpaper Selector.
    pub wallpaper_cursor: usize,
    /// Decoded wallpaper thumbnails keyed by path index.
    pub wallpaper_thumbs: Vec<(PathBuf, Option<DecodedImage>)>,
    /// Cached full-bleed decoded wallpaper frame `(path, capped_w, capped_h, rgba)`.
    pub active_wallpaper_frame: Option<(PathBuf, u32, u32, Arc<Vec<u8>>)>,
    /// Selected window index inside Carousel Switcher.
    pub switcher_cursor: usize,
    /// Pointer hover state over bar (used for `AutoHide` reveal).
    pub bar_hovered: bool,
    /// Timestamp until which `SmartAutoHide` keeps bar visible after workspace activity.
    pub smart_reveal_until: Option<Instant>,
    /// Rolling CPU % history (`0.0..=1.0`) for telemetry sparkline.
    pub cpu_history: VecDeque<f32>,
    /// Animated motion springs.
    pub springs: ShellSprings,
    /// Shared command queue filled by IPC server / file watcher.
    pub pending_ipc: crate::ipc_server::PendingIpcQueue,
}

impl ShellAppState {
    /// Initializes master shell state, resolving palette, templates, and plugins.
    #[must_use]
    pub fn new(
        config: LoomConfig,
        accel: AccelDaemon,
        pending_ipc: crate::ipc_server::PendingIpcQueue,
    ) -> Self {
        let palette = Palette::load_by_name(&config.theme.theme.palette);
        let scheme = palette.scheme(config.theme.theme.mode).clone();

        let mut plugin_host = PluginHost::new(config.shell.shell.budget);
        let plugins_dir = LoomConfig::config_dir().join("plugins");
        plugin_host.reload_from_dir(&plugins_dir);

        let launcher = LauncherEngine::new(LauncherConfig::default());
        let springs = ShellSprings::new(&config);

        let mut state = Self {
            config,
            palette,
            scheme,
            accel,
            launcher,
            explorer: None,
            plugin_host,
            active_panel: None,
            desktop_edit_mode: false,
            osd: None,
            lockscreen: LockscreenState::default(),
            polkit_prompt: None,
            settings_tab: SettingsTab::Bar,
            wallpaper_cursor: 0,
            wallpaper_thumbs: Vec::new(),
            active_wallpaper_frame: None,
            switcher_cursor: 0,
            bar_hovered: false,
            smart_reveal_until: None,
            cpu_history: VecDeque::from(vec![0.05; 24]),
            springs,
            pending_ipc,
        };
        state.sync_theme_templates();
        state
    }

    /// Re-resolves [`PaletteScheme`] and writes enabled templates (`loom.kdl`, terminals, GTK/Qt).
    pub fn sync_theme_templates(&mut self) {
        self.scheme = self.palette.scheme(self.config.theme.theme.mode).clone();
        if self.config.theme.theme.templates.enabled {
            let targets = TemplateTarget::parse_list(&self.config.theme.theme.templates.targets);
            if let Err(err) = sync_templates(&self.scheme, self.config.theme.theme.mode, &targets) {
                warn!("failed syncing theme templates: {err}");
            }
        }
    }

    /// Applies a named palette + optional dark/light polarity and refreshes templates.
    pub fn apply_palette(&mut self, name: &str, mode: Option<ThemeMode>) {
        self.config.theme.theme.source = ThemeSource::Palette;
        name.clone_into(&mut self.config.theme.theme.palette);
        if let Some(m) = mode {
            self.config.theme.theme.mode = m;
        }
        self.palette = Palette::load_by_name(name);
        self.sync_theme_templates();
    }

    /// Applies a wallpaper image, extracts an OKLCH palette (when source = Wallpaper or forced),
    /// and updates the Desktop Canvas busy-region grid.
    pub fn apply_wallpaper(&mut self, path: &Path, extract_oklch: bool) {
        self.config.theme.theme.wallpaper = path.display().to_string();
        self.active_wallpaper_frame = None;
        if let Some((extracted, busy_grid)) = analyze_wallpaper(path) {
            if let Ok(mut snap) = self.accel.snapshot.write() {
                snap.busy_grid = busy_grid;
            }
            if extract_oklch || self.config.theme.theme.source == ThemeSource::Wallpaper {
                self.config.theme.theme.source = ThemeSource::Wallpaper;
                self.palette = extracted;
                self.sync_theme_templates();
            }
        } else if let Ok(mut snap) = self.accel.snapshot.write() {
            snap.busy_grid = BusyGrid::default();
        }
    }

    /// Hydrates cached wallpaper thumbnails on demand inside `Wallpaper Selector`.
    pub fn ensure_wallpaper_thumbs(&mut self) {
        let paths = self
            .accel
            .snapshot
            .read()
            .map(|s| s.wallpapers.clone())
            .unwrap_or_default();
        let mut out = Vec::with_capacity(paths.len().min(12));
        if let Ok(mut cache) = self.accel.texture_cache.write() {
            for p in paths.into_iter().take(12) {
                let img = load_thumbnail_cached(&p, 160, &mut cache);
                out.push((p, img));
            }
        }
        self.wallpaper_thumbs = out;
    }

    /// Resolves and caches a full-bleed cover-fit RGBA frame for the active wallpaper.
    pub fn ensure_wallpaper_frame(
        &mut self,
        width: u32,
        height: u32,
    ) -> Option<(u32, u32, Arc<Vec<u8>>)> {
        if width == 0 || height == 0 {
            return None;
        }
        let target_path = self.resolve_active_wallpaper_path()?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let scale = (1920.0 / f64::from(width))
            .min(1080.0 / f64::from(height))
            .min(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cap_w = ((f64::from(width) * scale).round() as u32).max(64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cap_h = ((f64::from(height) * scale).round() as u32).max(64);

        if let Some((ref p, cw, ch, ref rgba)) = self.active_wallpaper_frame {
            if p == &target_path && cw == cap_w && ch == cap_h {
                return Some((cap_w, cap_h, Arc::clone(rgba)));
            }
        }

        let decoded = load_wallpaper_cover(&target_path, width, height)?;
        let shared = Arc::new(decoded.rgba);
        self.active_wallpaper_frame = Some((
            target_path,
            decoded.width,
            decoded.height,
            Arc::clone(&shared),
        ));
        Some((decoded.width, decoded.height, shared))
    }

    fn resolve_active_wallpaper_path(&self) -> Option<PathBuf> {
        let configured = self.config.theme.theme.wallpaper.trim();
        if !configured.is_empty() {
            let expanded = if let Some(rest) = configured.strip_prefix("~/") {
                dirs::home_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(rest)
            } else {
                PathBuf::from(configured)
            };
            if expanded.is_file() {
                return Some(expanded);
            }
        }

        if let Some(pic) = dirs::picture_dir() {
            let spread = pic.join("Wallpapers/Anastasya/Loom-Edition/anastasya-comic-spread.png");
            if spread.is_file() {
                return Some(spread);
            }
        }

        self.accel
            .snapshot
            .read()
            .ok()
            .and_then(|s| s.wallpapers.first().cloned())
    }

    /// Opens or focuses the embedded `loom-files` explorer window.
    pub fn open_files_window(&mut self) {
        if self.explorer.is_none() {
            self.explorer = Some(ExplorerState::new(
                ExplorerConfig::default(),
                PickerMode::Explorer,
                self.config.shell.shell.budget,
            ));
        }
    }

    /// Toggles `panel`, updating launcher hydration or wallpaper thumbnails automatically.
    pub fn toggle_panel(&mut self, panel: PanelKind) {
        if panel == PanelKind::Files {
            self.open_files_window();
            return;
        }
        if self.active_panel == Some(panel) {
            self.active_panel = None;
        } else {
            self.active_panel = Some(panel);
            self.springs.panel_reveal.snap(0.76);
            self.springs.panel_reveal.set_target(1.0);
            if panel == PanelKind::Launcher {
                self.hydrate_launcher();
            } else if panel == PanelKind::Wallpaper {
                self.ensure_wallpaper_thumbs();
            }
        }
    }

    /// Syncs launcher engine lists from live `ShellSnapshot`.
    pub fn hydrate_launcher(&mut self) {
        if let Ok(snap) = self.accel.snapshot.read() {
            self.launcher.desktop_apps.clone_from(&snap.desktop_apps);
            self.launcher.executables.clone_from(&snap.executables);
            self.launcher.windows.clone_from(&snap.niri.windows);
            self.launcher.ssh_hosts.clone_from(&snap.ssh_hosts);
            self.launcher.clipboard = snap.clipboard.items();
        }
        self.launcher.reset_query();
    }

    /// Displays an OSD banner with configured hide timeout.
    pub fn show_osd(&mut self, label: impl Into<String>, percent: u8, muted: bool) {
        if !self.config.shell.osd.enabled {
            return;
        }
        let delay = Duration::from_millis(self.config.shell.osd.hide_delay_ms);
        self.osd = Some(OsdState {
            label: label.into(),
            percent,
            muted,
            expires_at: Instant::now() + delay,
        });
    }

    /// Records latest CPU % sample from `ShellSnapshot`.
    pub fn push_cpu_sample(&mut self, pct: f32) {
        if self.cpu_history.len() >= 24 {
            self.cpu_history.pop_front();
        }
        self.cpu_history.push_back((pct / 100.0).clamp(0.0, 1.0));
    }

    /// Returns whether the primary bar should currently appear expanded.
    #[must_use]
    pub fn is_bar_visible(&self, has_windows_on_focused: bool) -> bool {
        match self.config.bar.primary.auto_hide {
            AutoHideMode::AlwaysVisible => true,
            AutoHideMode::AutoHide => self.bar_hovered || self.active_panel.is_some(),
            AutoHideMode::SmartAutoHide => {
                self.bar_hovered
                    || !has_windows_on_focused
                    || self.active_panel.is_some()
                    || self.smart_reveal_until.is_some_and(|t| Instant::now() < t)
            }
        }
    }

    /// Reloads TOML config and Luau plugins cleanly from `~/.config/loom/`.
    pub fn reload_from_disk(&mut self) {
        if let Ok(cfg) = LoomConfig::load_or_default() {
            self.config = cfg;
            self.palette = Palette::load_by_name(&self.config.theme.theme.palette);
            self.sync_theme_templates();
            let plugins_dir = LoomConfig::config_dir().join("plugins");
            self.plugin_host.reload_from_dir(&plugins_dir);
            info!("reloaded Loom Shell configuration and plugins");
        }
    }

    /// Executes a desktop power/session command cleanly.
    pub fn trigger_session_command(cmd: SessionCommand) {
        match cmd {
            SessionCommand::Lock => {}
            SessionCommand::Logout => {
                let _ = std::process::Command::new("niri")
                    .args(["msg", "action", "quit", "--skip-confirmation"])
                    .spawn();
            }
            SessionCommand::Suspend => {
                let _ = std::process::Command::new("systemctl")
                    .arg("suspend")
                    .spawn();
            }
            SessionCommand::Reboot => {
                let _ = std::process::Command::new("systemctl")
                    .arg("reboot")
                    .spawn();
            }
            SessionCommand::Shutdown => {
                let _ = std::process::Command::new("systemctl")
                    .arg("poweroff")
                    .spawn();
            }
        }
    }

    /// Applies an audio, brightness, or media action asynchronously via `tokio::spawn`.
    pub fn spawn_hardware_action(&mut self, req: &IpcRequest, ping: &loom_qs::wayland::Ping) {
        let snap = Arc::clone(&self.accel.snapshot);
        match req {
            IpcRequest::Audio { action } => {
                let act = *action;
                if let Ok(g) = snap.read() {
                    let cur = g.audio.volume_percent;
                    let muted = g.audio.muted;
                    match act {
                        AudioCommand::VolumeUp => {
                            self.show_osd("VOLUME", cur.saturating_add(5).min(100), false);
                        }
                        AudioCommand::VolumeDown => {
                            self.show_osd("VOLUME", cur.saturating_sub(5), false);
                        }
                        AudioCommand::VolumeMute => {
                            let next_m = !muted;
                            self.show_osd(if next_m { "MUTED" } else { "VOLUME" }, cur, next_m);
                        }
                        AudioCommand::MicMute => {
                            let next_mic = !g.audio.mic_muted;
                            self.show_osd(
                                if next_mic { "MIC MUTED" } else { "MIC LIVE" },
                                100,
                                next_mic,
                            );
                        }
                    }
                }
                let p = ping.clone();
                tokio::spawn(async move {
                    let next = match act {
                        AudioCommand::VolumeUp => loom_accel::audio::adjust_volume("5%+").await,
                        AudioCommand::VolumeDown => loom_accel::audio::adjust_volume("5%-").await,
                        AudioCommand::VolumeMute => loom_accel::audio::toggle_mute().await,
                        AudioCommand::MicMute => loom_accel::audio::toggle_mic_mute().await,
                    };
                    if let Ok(mut g) = snap.write() {
                        g.audio.volume_percent = next.volume_percent;
                        g.audio.muted = next.muted;
                        g.audio.mic_muted = next.mic_muted;
                    }
                    p.ping();
                });
            }
            IpcRequest::Brightness { action } => {
                let delta = match action {
                    BrightnessCommand::Up => 5_i8,
                    BrightnessCommand::Down => -5_i8,
                };
                if let Ok(g) = snap.read() {
                    let next_pct = g
                        .brightness
                        .percent
                        .saturating_add_signed(delta)
                        .clamp(2, 100);
                    self.show_osd("BRIGHTNESS", next_pct, false);
                }
                let p = ping.clone();
                tokio::spawn(async move {
                    let next = loom_accel::brightness::step_brightness(delta).await;
                    if let Ok(mut g) = snap.write() {
                        g.brightness = next;
                    }
                    p.ping();
                });
            }
            IpcRequest::Media { action } => {
                let cmd = *action;
                let label = match cmd {
                    MediaCommand::PlayPause => "PLAY / PAUSE",
                    MediaCommand::Stop => "STOPPED",
                    MediaCommand::Next => "NEXT TRACK",
                    MediaCommand::Previous => "PREVIOUS TRACK",
                };
                self.show_osd(label, 100, false);
                let p = ping.clone();
                tokio::spawn(async move {
                    loom_accel::media::send_media_command(cmd).await;
                    p.ping();
                });
            }
            _ => {}
        }
    }

    /// Saves active `LoomConfig` atomically to `~/.config/loom/`.
    pub fn save_config(&self) {
        if let Err(err) = self.config.save() {
            warn!("failed saving config: {err}");
        }
    }

    /// Returns active style parameters adjusted for the current [`VisualStyle`].
    #[must_use]
    pub fn style_metrics(&self) -> (f32, f32, f32, f32) {
        let base_bw = self.config.shell.shell.border_width;
        let base_r = self.config.shell.shell.corner_radius;
        match self.config.shell.shell.style {
            VisualStyle::LigneClaire => (
                base_bw,
                base_r,
                self.config.shell.shell.paper_grain_opacity,
                1.0,
            ),
            VisualStyle::NocturneInk => (base_bw + 0.5, base_r.min(2.0), 0.02, 1.25),
            VisualStyle::WashiPaper => (base_bw, base_r + 1.0, 0.06, 0.85),
            VisualStyle::QuietGlass => (1.0, base_r + 4.0, 0.0, 0.4),
        }
    }

    /// Returns desired bar edge for primary bar.
    #[must_use]
    pub const fn primary_bar_edge(&self) -> BarEdge {
        self.config.bar.primary.position
    }
}
