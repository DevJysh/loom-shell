//! `loom-shell` — Pure-Rust Wayland desktop shell daemon for Niri.

#![allow(clippy::cast_precision_loss)]

mod ipc_server;
mod state;
mod surfaces;

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Local;
use loom_accel::niri::{focus_window_id_sync, focus_workspace_id_sync};
use loom_accel::state::AccelDaemon;
use loom_core::config::{AutoHideMode, LoomConfig, TransitionKind};
use loom_core::ipc::{
    socket_path, AudioCommand, BrightnessCommand, DoctorReport, IpcRequest, IpcResponse,
    MediaCommand, MemoryDiagnostics, PanelKind, SessionCommand,
};
use loom_core::spring::{MotionPreset, SpringConfig};
use loom_core::{BarEdge, VisualStyle};
use loom_launcher::LauncherMode;
use loom_qs::arena::UiTree;
use loom_qs::wayland::{
    run_wayland_app, Keysym, LayerSpec, Ping, RenderFrame, RuntimeEvent, WaylandApp, WaylandCtx,
    WindowSpec,
};
use notify::RecommendedWatcher;
use tracing::{error, info};

use crate::ipc_server::{read_rss_kib, spawn_ipc_server, start_config_watcher, PendingIpcQueue};
use crate::state::{SettingsTab, ShellAppState, ShellSprings};
use crate::surfaces::{bar, control_center, desktop, lockscreen, overlays, settings, wallpaper};

struct LoomShellApp {
    state: ShellAppState,
    ping: Ping,
    lock_on_suspend: Arc<AtomicBool>,
    pam_result: Arc<Mutex<Option<Result<(), String>>>>,
    pam_busy: Arc<AtomicBool>,
    _config_watcher: Option<RecommendedWatcher>,
    last_clock_second: i64,
    last_clock_minute: i64,
    output_keys: Vec<String>,
    last_bar_specs: BTreeMap<String, LayerSpec>,
    last_dock_enabled: bool,
    last_desktop_enabled: bool,
    last_panel: Option<PanelKind>,
    osd_visible: bool,
    toasts_visible: bool,
    polkit_visible: bool,
    files_open: bool,
}

impl LoomShellApp {
    fn new(
        config: LoomConfig,
        accel: AccelDaemon,
        pending_ipc: PendingIpcQueue,
        ping: Ping,
        lock_on_suspend: Arc<AtomicBool>,
        config_watcher: Option<RecommendedWatcher>,
    ) -> Self {
        let now = Local::now();
        let last_clock_second = now.timestamp();
        let last_clock_minute = last_clock_second / 60;
        let state = ShellAppState::new(config, accel, pending_ipc);
        Self {
            state,
            ping,
            lock_on_suspend,
            pam_result: Arc::new(Mutex::new(None)),
            pam_busy: Arc::new(AtomicBool::new(false)),
            _config_watcher: config_watcher,
            last_clock_second,
            last_clock_minute,
            output_keys: Vec::new(),
            last_bar_specs: BTreeMap::new(),
            last_dock_enabled: false,
            last_desktop_enabled: false,
            last_panel: None,
            osd_visible: false,
            toasts_visible: false,
            polkit_visible: false,
            files_open: false,
        }
    }

    fn current_outputs(ctx: &WaylandCtx) -> Vec<String> {
        let outs = ctx.outputs();
        if outs.is_empty() {
            vec!["default".to_owned()]
        } else {
            outs.iter().map(|o| o.name.clone()).collect()
        }
    }

    fn has_windows_on_focused(&self) -> bool {
        let Ok(snap) = self.state.accel.snapshot.read() else {
            return false;
        };
        let Some(focused_ws) = snap.niri.focused_workspace() else {
            return !snap.niri.windows.is_empty();
        };
        snap.niri
            .windows
            .iter()
            .any(|w| w.workspace_id == Some(focused_ws.id))
    }

    fn sync_surfaces(&mut self, ctx: &mut WaylandCtx) {
        let outputs = Self::current_outputs(ctx);
        let outputs_changed = outputs != self.output_keys;
        if outputs_changed {
            for old in &self.output_keys {
                if !outputs.contains(old) {
                    ctx.remove_layer(&format!("bar:{old}"));
                    ctx.remove_layer(&format!("dock:{old}"));
                    ctx.remove_layer(&format!("desktop:{old}"));
                    self.last_bar_specs.remove(old);
                }
            }
            self.output_keys.clone_from(&outputs);
        }

        let bar_visible = self.state.is_bar_visible(self.has_windows_on_focused());
        let dock_enabled = self.state.config.shell.dock.enabled;
        let desktop_enabled = self.state.config.desktop.enabled;

        for out in &outputs {
            let cfg = self.state.config.bar_for_output(out);
            let bar_key = format!("bar:{out}");
            if cfg.enabled {
                let spec = bar::bar_layer_spec(&self.state, out, bar_visible);
                if self.last_bar_specs.get(out) != Some(&spec) {
                    ctx.ensure_layer(&bar_key, spec.clone());
                    self.last_bar_specs.insert(out.clone(), spec);
                }
            } else if self.last_bar_specs.remove(out).is_some() {
                ctx.remove_layer(&bar_key);
            }

            let dock_key = format!("dock:{out}");
            if dock_enabled {
                if outputs_changed || !self.last_dock_enabled {
                    ctx.ensure_layer(&dock_key, bar::dock_layer_spec(&self.state, out));
                }
            } else if self.last_dock_enabled || outputs_changed {
                ctx.remove_layer(&dock_key);
            }

            let desktop_key = format!("desktop:{out}");
            if desktop_enabled {
                if outputs_changed || !self.last_desktop_enabled {
                    ctx.ensure_layer(&desktop_key, desktop::desktop_canvas_spec(out));
                }
            } else if self.last_desktop_enabled || outputs_changed {
                ctx.remove_layer(&desktop_key);
            }
        }
        self.last_dock_enabled = dock_enabled;
        self.last_desktop_enabled = desktop_enabled;

        // Active modal/overlay panel.
        let panel = self.state.active_panel;
        if panel != self.last_panel {
            match panel {
                Some(PanelKind::Launcher) => {
                    ctx.ensure_layer("overlay:active", overlays::launcher_spec());
                }
                Some(PanelKind::ControlCenter | PanelKind::Notifications) => {
                    ctx.ensure_layer(
                        "overlay:active",
                        control_center::control_center_spec(&self.state),
                    );
                }
                Some(PanelKind::Wallpaper) => {
                    ctx.ensure_layer("overlay:active", wallpaper::wallpaper_spec());
                }
                Some(PanelKind::Session) => {
                    ctx.ensure_layer("overlay:active", overlays::session_spec());
                }
                Some(PanelKind::Settings) => {
                    ctx.ensure_layer("overlay:active", settings::settings_spec());
                }
                Some(PanelKind::WindowSwitcher) => {
                    ctx.ensure_layer("overlay:active", overlays::switcher_spec());
                }
                Some(PanelKind::Files) | None => {
                    ctx.remove_layer("overlay:active");
                }
            }
            self.last_panel = panel;
        } else if matches!(
            panel,
            Some(PanelKind::ControlCenter | PanelKind::Notifications)
        ) {
            // Re-sync width if Settings changed control_center_width dynamically.
        }

        // Embedded `loom-files` XDG window.
        let want_files = self.state.explorer.is_some();
        if want_files && !self.files_open {
            ctx.ensure_window(
                "files:main",
                &WindowSpec {
                    title: "Loom Files".to_owned(),
                    app_id: "dev.loom.files".to_owned(),
                    width: 1080,
                    height: 680,
                    min_size: Some((720, 440)),
                },
            );
            self.files_open = true;
        } else if !want_files && self.files_open {
            ctx.remove_window("files:main");
            self.files_open = false;
        }

        // Transient OSD pill.
        let want_osd = self.state.osd.is_some() && !ctx.is_locked();
        if want_osd && !self.osd_visible {
            ctx.ensure_layer("overlay:osd", overlays::osd_spec());
            self.osd_visible = true;
        } else if !want_osd && self.osd_visible {
            ctx.remove_layer("overlay:osd");
            self.osd_visible = false;
        }

        // Notification toast stack.
        let has_toasts = !ctx.is_locked()
            && self.state.accel.notifications.read().is_ok_and(|n| {
                !n.active_toasts(self.state.config.shell.notifications.timeout_ms)
                    .is_empty()
            });
        if has_toasts && !self.toasts_visible {
            ctx.ensure_layer("overlay:toasts", overlays::toasts_spec());
            self.toasts_visible = true;
        } else if !has_toasts && self.toasts_visible {
            ctx.remove_layer("overlay:toasts");
            self.toasts_visible = false;
        }

        // Native Polkit authentication prompt.
        let want_polkit = self.state.polkit_prompt.is_some() && !ctx.is_locked();
        if want_polkit && !self.polkit_visible {
            ctx.ensure_layer("overlay:polkit", overlays::polkit_spec());
            self.polkit_visible = true;
        } else if !want_polkit && self.polkit_visible {
            ctx.remove_layer("overlay:polkit");
            self.polkit_visible = false;
        }
    }

    fn mark_bars_dirty(&self, ctx: &mut WaylandCtx) {
        for out in &self.output_keys {
            ctx.mark_dirty(&format!("bar:{out}"));
        }
    }

    fn mark_desktops_dirty(&self, ctx: &mut WaylandCtx) {
        for out in &self.output_keys {
            ctx.mark_dirty(&format!("desktop:{out}"));
        }
    }

    fn engage_lock(&mut self, ctx: &mut WaylandCtx) {
        if !self.state.config.lockscreen.enabled {
            return;
        }
        self.state.active_panel = None;
        self.state.lockscreen.password.clear();
        self.state.lockscreen.error_message = None;
        self.state.lockscreen.locked_at = Some(Instant::now());
        ctx.lock_session();
        self.sync_surfaces(ctx);
        ctx.mark_all_dirty();
    }

    fn try_grace_unlock(&mut self, ctx: &mut WaylandCtx) -> bool {
        let grace = self.state.config.lockscreen.grace_period_secs;
        if grace > 0 {
            if let Some(locked_at) = self.state.lockscreen.locked_at {
                if locked_at.elapsed() <= Duration::from_secs(grace) {
                    self.state.lockscreen.password.clear();
                    self.state.lockscreen.error_message = None;
                    ctx.unlock_session();
                    return true;
                }
            }
        }
        false
    }

    fn submit_pam_auth(&mut self) {
        if self.pam_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let username = self
            .state
            .accel
            .snapshot
            .read()
            .ok()
            .map(|s| s.sysmon.username.clone())
            .filter(|u| !u.is_empty())
            .or_else(|| std::env::var("USER").ok())
            .unwrap_or_default();
        let password = self.state.lockscreen.password.clone();
        let result_slot = Arc::clone(&self.pam_result);
        let busy_flag = Arc::clone(&self.pam_busy);
        let ping = self.ping.clone();

        std::thread::spawn(move || {
            let res = lockscreen::verify_pam_password(&username, &password);
            if let Ok(mut guard) = result_slot.lock() {
                *guard = Some(res);
            }
            busy_flag.store(false, Ordering::SeqCst);
            ping.ping();
        });
    }

    fn build_doctor_report(&self, ctx: &WaylandCtx) -> DoctorReport {
        let stored_notifications = self
            .state
            .accel
            .notifications
            .read()
            .map_or(0, |n| n.all().len());

        let (outputs, workspaces, windows) =
            self.state
                .accel
                .snapshot
                .read()
                .map_or((ctx.outputs().len(), 0, 0), |s| {
                    (
                        s.niri.outputs.len().max(ctx.outputs().len()),
                        s.niri.workspaces.len(),
                        s.niri.windows.len(),
                    )
                });

        let (cache_used_bytes, cache_max_bytes) =
            self.state.accel.texture_cache.read().map_or((0, 0), |c| {
                let st = c.stats();
                (st.used_bytes, st.max_bytes)
            });

        let (active_surfaces, arena_nodes) = ctx.diagnostics();

        DoctorReport {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            outputs,
            workspaces,
            windows,
            bar_edge: self.state.primary_bar_edge(),
            style: self.state.config.shell.shell.style,
            palette: self.state.config.theme.theme.palette.clone(),
            mode: self.state.config.theme.theme.mode,
            memory: MemoryDiagnostics {
                rss_kib: read_rss_kib(),
                active_surfaces,
                arena_nodes,
                cache_used_bytes,
                cache_max_bytes,
                active_plugins: self.state.plugin_host.plugins.len(),
                stored_notifications,
            },
        }
    }

    fn toggle_night_light(&mut self) {
        let enabled = if let Ok(mut snap) = self.state.accel.snapshot.write() {
            snap.night_light = !snap.night_light;
            snap.night_light
        } else {
            return;
        };
        if enabled {
            let _ = Command::new("wlsunset").args(["-T", "4200"]).spawn();
            self.state.show_osd("NIGHT LIGHT", 100, false);
        } else {
            let _ = Command::new("pkill").arg("wlsunset").spawn();
            self.state.show_osd("NIGHT LIGHT", 0, true);
        }
    }

    fn toggle_dnd(&mut self) {
        let dnd = if let Ok(mut notifs) = self.state.accel.notifications.write() {
            notifs.dnd = !notifs.dnd;
            notifs.dnd
        } else {
            return;
        };
        let state_word = if dnd { "DND ON" } else { "DND OFF" };
        let pct = if dnd { 0 } else { 100 };
        self.state.show_osd(state_word, pct, dnd);
    }

    #[allow(clippy::cast_possible_wrap)]
    fn snap_desktop_to_calm_zone(&mut self) {
        let cell_size = self.state.config.desktop.grid_cell_size.max(8);
        let (col, row) = self
            .state
            .accel
            .snapshot
            .read()
            .map_or((0, 0), |s| s.busy_grid.calmest_region(3, 3));

        let col_u32 = u32::try_from(col).unwrap_or(0);
        let row_u32 = u32::try_from(row).unwrap_or(0);
        let base_x = ((col_u32 * 120).clamp(32, 1280) / cell_size * cell_size) as i32;
        let mut cur_y = ((row_u32 * 120).clamp(64, 520) / cell_size * cell_size) as i32;

        for widget in &mut self.state.config.desktop.widgets {
            if !widget.enabled {
                continue;
            }
            widget.x = base_x;
            widget.y = cur_y;
            cur_y += (widget.height as i32) + (cell_size as i32);
        }
        self.state.save_config();
    }

    fn handle_ipc_request(&mut self, ctx: &mut WaylandCtx, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::Ping => IpcResponse::Ok {
                message: "pong".to_owned(),
            },
            IpcRequest::PanelToggle { panel } => {
                if panel == PanelKind::Files {
                    self.state.open_files_window();
                } else {
                    self.state.toggle_panel(panel);
                }
                IpcResponse::Ok {
                    message: format!("toggled panel {panel:?}"),
                }
            }
            IpcRequest::SettingsToggle => {
                self.state.toggle_panel(PanelKind::Settings);
                IpcResponse::Ok {
                    message: "toggled settings studio".to_owned(),
                }
            }
            IpcRequest::Session { action } => {
                match action {
                    SessionCommand::Lock => self.engage_lock(ctx),
                    SessionCommand::Suspend => {
                        if self.state.config.lockscreen.lock_before_suspend {
                            self.engage_lock(ctx);
                        }
                        ShellAppState::trigger_session_command(action);
                    }
                    _ => ShellAppState::trigger_session_command(action),
                }
                IpcResponse::Ok {
                    message: format!("dispatched session {action:?}"),
                }
            }
            ref hw @ (IpcRequest::Audio { .. }
            | IpcRequest::Brightness { .. }
            | IpcRequest::Media { .. }) => {
                self.state.spawn_hardware_action(hw, &self.ping);
                IpcResponse::Ok {
                    message: "hardware command dispatched".to_owned(),
                }
            }
            IpcRequest::SetStyle { style } => {
                self.state.config.shell.shell.style = style;
                self.state.save_config();
                IpcResponse::Ok {
                    message: format!("style set to {style}"),
                }
            }
            IpcRequest::ApplyPalette { name, mode } => {
                self.state.apply_palette(&name, mode);
                self.state.save_config();
                IpcResponse::Ok {
                    message: format!("applied palette {name}"),
                }
            }
            IpcRequest::SetBarEdge { edge } => {
                self.state.config.bar.primary.position = edge;
                self.state.save_config();
                IpcResponse::Ok {
                    message: format!("bar edge set to {edge}"),
                }
            }
            IpcRequest::NightLightToggle => {
                self.toggle_night_light();
                IpcResponse::Ok {
                    message: "toggled night-light".to_owned(),
                }
            }
            IpcRequest::DndToggle => {
                self.toggle_dnd();
                IpcResponse::Ok {
                    message: "toggled DND".to_owned(),
                }
            }
            IpcRequest::DesktopEditToggle => {
                self.state.desktop_edit_mode = !self.state.desktop_edit_mode;
                IpcResponse::Ok {
                    message: "toggled desktop edit mode".to_owned(),
                }
            }
            IpcRequest::ReloadConfig => {
                self.state.reload_from_disk();
                self.state.active_wallpaper_frame = None;
                self.state.springs = ShellSprings::new(&self.state.config);
                ctx.set_font_families(
                    &self.state.config.shell.shell.font_family,
                    &self.state.config.shell.shell.display_font,
                    &self.state.config.shell.shell.mono_font,
                );
                IpcResponse::Ok {
                    message: "reloaded configuration".to_owned(),
                }
            }
            IpcRequest::Doctor => IpcResponse::Doctor {
                report: self.build_doctor_report(ctx),
            },
            IpcRequest::Quit => {
                ctx.exit();
                IpcResponse::Ok {
                    message: "shutting down loom-shell".to_owned(),
                }
            }
        }
    }

    fn handle_click_action(&mut self, ctx: &mut WaylandCtx, surface: &str, act: &str) {
        if ctx.is_locked() {
            if self.try_grace_unlock(ctx) {
                return;
            }
            match act {
                "lock:reveal" => {
                    self.state.lockscreen.reveal_password = !self.state.lockscreen.reveal_password;
                }
                "lock:submit" => self.submit_pam_auth(),
                "media:play-pause" => {
                    self.state.spawn_hardware_action(
                        &IpcRequest::Media {
                            action: MediaCommand::PlayPause,
                        },
                        &self.ping,
                    );
                }
                "media:next" => {
                    self.state.spawn_hardware_action(
                        &IpcRequest::Media {
                            action: MediaCommand::Next,
                        },
                        &self.ping,
                    );
                }
                "media:prev" => {
                    self.state.spawn_hardware_action(
                        &IpcRequest::Media {
                            action: MediaCommand::Previous,
                        },
                        &self.ping,
                    );
                }
                _ => {}
            }
            ctx.mark_all_dirty();
            return;
        }

        if surface == "files:main" {
            let close_win = self
                .state
                .explorer
                .as_mut()
                .is_some_and(|exp| exp.handle_action(act));
            if close_win || act == "files:close" {
                self.state.explorer = None;
            }
            self.sync_surfaces(ctx);
            ctx.mark_dirty("files:main");
            return;
        }

        match act {
            "bar:reveal" => {
                self.state.bar_hovered = true;
                self.state.smart_reveal_until = Some(Instant::now() + Duration::from_secs(4));
            }
            "panel:close" => self.state.active_panel = None,
            "panel:launcher" => self.state.toggle_panel(PanelKind::Launcher),
            "panel:control-center" => self.state.toggle_panel(PanelKind::ControlCenter),
            "panel:wallpaper" => self.state.toggle_panel(PanelKind::Wallpaper),
            "panel:session" => self.state.toggle_panel(PanelKind::Session),
            "panel:settings" => self.state.toggle_panel(PanelKind::Settings),
            "panel:notifications" => self.state.toggle_panel(PanelKind::Notifications),
            "panel:window-switcher" => self.state.toggle_panel(PanelKind::WindowSwitcher),
            "panel:files" => self.state.open_files_window(),
            "session:lock" => self.engage_lock(ctx),
            "session:logout" => ShellAppState::trigger_session_command(SessionCommand::Logout),
            "session:suspend" => {
                if self.state.config.lockscreen.lock_before_suspend {
                    self.engage_lock(ctx);
                }
                ShellAppState::trigger_session_command(SessionCommand::Suspend);
            }
            "session:reboot" => ShellAppState::trigger_session_command(SessionCommand::Reboot),
            "session:shutdown" => ShellAppState::trigger_session_command(SessionCommand::Shutdown),
            "toggle:night-light" => self.toggle_night_light(),
            "toggle:dnd" => self.toggle_dnd(),
            "toggle:desktop-edit" => {
                self.state.desktop_edit_mode = !self.state.desktop_edit_mode;
            }
            "desktop:snap-calm" => {
                self.snap_desktop_to_calm_zone();
                self.mark_desktops_dirty(ctx);
            }
            "audio:up" => self.state.spawn_hardware_action(
                &IpcRequest::Audio {
                    action: AudioCommand::VolumeUp,
                },
                &self.ping,
            ),
            "audio:down" => self.state.spawn_hardware_action(
                &IpcRequest::Audio {
                    action: AudioCommand::VolumeDown,
                },
                &self.ping,
            ),
            "audio:mute" => self.state.spawn_hardware_action(
                &IpcRequest::Audio {
                    action: AudioCommand::VolumeMute,
                },
                &self.ping,
            ),
            "mic:mute" => self.state.spawn_hardware_action(
                &IpcRequest::Audio {
                    action: AudioCommand::MicMute,
                },
                &self.ping,
            ),
            "brightness:up" => self.state.spawn_hardware_action(
                &IpcRequest::Brightness {
                    action: BrightnessCommand::Up,
                },
                &self.ping,
            ),
            "brightness:down" => self.state.spawn_hardware_action(
                &IpcRequest::Brightness {
                    action: BrightnessCommand::Down,
                },
                &self.ping,
            ),
            "media:play-pause" => self.state.spawn_hardware_action(
                &IpcRequest::Media {
                    action: MediaCommand::PlayPause,
                },
                &self.ping,
            ),
            "media:next" => self.state.spawn_hardware_action(
                &IpcRequest::Media {
                    action: MediaCommand::Next,
                },
                &self.ping,
            ),
            "media:prev" => self.state.spawn_hardware_action(
                &IpcRequest::Media {
                    action: MediaCommand::Previous,
                },
                &self.ping,
            ),
            "notify:clear" => {
                if let Ok(mut n) = self.state.accel.notifications.write() {
                    n.clear_all();
                }
            }
            "polkit:cancel" => self.state.polkit_prompt = None,
            "polkit:submit" => self.submit_polkit(),
            other => self.handle_prefixed_action(other),
        }

        self.sync_surfaces(ctx);
        ctx.mark_all_dirty();
    }

    fn submit_polkit(&mut self) {
        let Some(ref mut prompt) = self.state.polkit_prompt else {
            return;
        };
        let user = std::env::var("USER").unwrap_or_default();
        match lockscreen::verify_pam_password(&user, &prompt.password) {
            Ok(()) => self.state.polkit_prompt = None,
            Err(msg) => {
                prompt.password.clear();
                prompt.status = Some(msg);
            }
        }
    }

    fn handle_prefixed_action(&mut self, act: &str) {
        if let Some(id_str) = act.strip_prefix("notify:remove:") {
            if let (Ok(id), Ok(mut n)) = (
                id_str.parse::<u32>(),
                self.state.accel.notifications.write(),
            ) {
                n.remove(id);
            }
        } else if let Some(ws_str) = act.strip_prefix("niri:ws:") {
            if let Ok(id) = ws_str.parse::<u64>() {
                std::thread::spawn(move || {
                    let _ = focus_workspace_id_sync(id);
                });
            }
        } else if let Some(win_str) = act.strip_prefix("switcher:focus:") {
            if let Ok(id) = win_str.parse::<u64>() {
                self.state.active_panel = None;
                std::thread::spawn(move || {
                    let _ = focus_window_id_sync(id);
                });
            }
        } else if let Some(app) = act.strip_prefix("dock:launch:") {
            if app == "loom-files" {
                self.state.open_files_window();
            } else if !app.is_empty() {
                let cmd = app.to_owned();
                let _ = Command::new(cmd).spawn();
            }
        } else if let Some(mode_str) = act.strip_prefix("launcher:mode:") {
            if let Some(m) = LauncherMode::parse(mode_str) {
                self.state.launcher.set_mode(m);
            }
        } else if let Some(idx_str) = act.strip_prefix("launcher:pick:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                let _ = self.state.launcher.activate(Some(idx));
                self.state.active_panel = None;
            }
        } else if act.starts_with("wall:") {
            self.handle_wallpaper_action(act);
        } else if act.starts_with("settings:") {
            self.handle_settings_action(act);
        }
    }

    fn handle_wallpaper_action(&mut self, act: &str) {
        if let Some(idx_str) = act.strip_prefix("wall:pick:") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                self.state.wallpaper_cursor = idx;
            }
        } else if act == "wall:apply" || act == "wall:apply-oklch" {
            let extract = act == "wall:apply-oklch";
            if let Some((path, _)) = self
                .state
                .wallpaper_thumbs
                .get(self.state.wallpaper_cursor)
                .cloned()
            {
                self.state.apply_wallpaper(&path, extract);
                self.state.save_config();
            }
        } else if let Some(tr) = act.strip_prefix("wall:tr:") {
            self.state.config.lockscreen.transition = match tr {
                "page-wipe" => TransitionKind::PageWipe,
                "diamond" => TransitionKind::Diamond,
                "melt" => TransitionKind::Melt,
                _ => TransitionKind::InkWash,
            };
            self.state.save_config();
        }
    }

    fn handle_settings_action(&mut self, act: &str) {
        match act {
            "settings:save" => {
                self.state.save_config();
                self.state.show_osd("CONFIG SAVED", 100, false);
            }
            "settings:tab:bar" => self.state.settings_tab = SettingsTab::Bar,
            "settings:tab:style" => self.state.settings_tab = SettingsTab::StyleTheme,
            "settings:tab:desktop" => self.state.settings_tab = SettingsTab::Desktop,
            "settings:tab:lock" => self.state.settings_tab = SettingsTab::Lockscreen,
            "settings:tab:plugins" => self.state.settings_tab = SettingsTab::Plugins,
            "settings:autohide:always" => {
                self.state.config.bar.primary.auto_hide = AutoHideMode::AlwaysVisible;
            }
            "settings:autohide:auto" => {
                self.state.config.bar.primary.auto_hide = AutoHideMode::AutoHide;
            }
            "settings:autohide:smart" => {
                self.state.config.bar.primary.auto_hide = AutoHideMode::SmartAutoHide;
            }
            "settings:dock:toggle" => {
                self.state.config.shell.dock.enabled = !self.state.config.shell.dock.enabled;
            }
            "settings:mode:toggle" => {
                self.state.config.theme.theme.mode = self.state.config.theme.theme.mode.toggled();
                self.state.sync_theme_templates();
            }
            "settings:motion:calm" => self.set_motion_preset(MotionPreset::Calm),
            "settings:motion:snappy" => self.set_motion_preset(MotionPreset::Snappy),
            "settings:motion:instant" => self.set_motion_preset(MotionPreset::Instant),
            "settings:desktop:toggle" => {
                self.state.config.desktop.enabled = !self.state.config.desktop.enabled;
            }
            "settings:lock:suspend-toggle" => {
                self.state.config.lockscreen.lock_before_suspend =
                    !self.state.config.lockscreen.lock_before_suspend;
                self.lock_on_suspend.store(
                    self.state.config.lockscreen.lock_before_suspend,
                    Ordering::Relaxed,
                );
            }
            "settings:lock:media-toggle" => {
                self.state.config.lockscreen.show_media = !self.state.config.lockscreen.show_media;
            }
            "settings:plugins:reload" => {
                let dir = LoomConfig::config_dir().join("plugins");
                self.state.plugin_host.reload_from_dir(&dir);
            }
            _ => {
                if let Some(style_str) = act.strip_prefix("settings:style:") {
                    if let Some(st) = VisualStyle::parse(style_str) {
                        self.state.config.shell.shell.style = st;
                    }
                } else if let Some(pal) = act.strip_prefix("settings:palette:") {
                    self.state.apply_palette(pal, None);
                } else if let Some(edge_str) = act.strip_prefix("settings:bar-edge:") {
                    if let Some(edge) = BarEdge::parse(edge_str) {
                        self.state.config.bar.primary.position = edge;
                    }
                }
            }
        }
    }

    fn set_motion_preset(&mut self, preset: MotionPreset) {
        self.state.config.shell.motion.preset = preset;
        let sc = SpringConfig::from_preset(preset);
        self.state.springs.panel_reveal.set_config(sc);
        self.state.springs.bar_reveal.set_config(sc);
    }

    fn handle_key_press(
        &mut self,
        ctx: &mut WaylandCtx,
        surface: Option<&str>,
        keysym: Keysym,
        utf8: Option<&str>,
        modifiers: loom_qs::wayland::Modifiers,
    ) {
        if ctx.is_locked() {
            if self.try_grace_unlock(ctx) {
                return;
            }
            if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                self.submit_pam_auth();
            } else if keysym == Keysym::Escape {
                self.state.lockscreen.password.clear();
                self.state.lockscreen.error_message = None;
            } else if keysym == Keysym::BackSpace {
                self.state.lockscreen.password.pop();
            } else if let Some(text) = utf8 {
                if !modifiers.ctrl && !modifiers.alt && text.chars().all(|c| !c.is_control()) {
                    self.state.lockscreen.password.push_str(text);
                }
            }
            ctx.mark_all_dirty();
            return;
        }

        if surface == Some("files:main") {
            self.handle_files_key_press(ctx, keysym, utf8, modifiers);
            return;
        }

        if self.state.polkit_prompt.is_some() {
            if keysym == Keysym::Escape {
                self.state.polkit_prompt = None;
            } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                self.submit_polkit();
            } else if keysym == Keysym::BackSpace {
                if let Some(ref mut p) = self.state.polkit_prompt {
                    p.password.pop();
                }
            } else if let Some(text) = utf8 {
                if !modifiers.ctrl && !modifiers.alt && text.chars().all(|c| !c.is_control()) {
                    if let Some(ref mut p) = self.state.polkit_prompt {
                        p.password.push_str(text);
                    }
                }
            }
            self.sync_surfaces(ctx);
            ctx.mark_dirty("overlay:polkit");
            return;
        }

        match self.state.active_panel {
            Some(PanelKind::Launcher) => {
                if keysym == Keysym::Escape {
                    self.state.active_panel = None;
                } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                    let _ = self.state.launcher.activate(None);
                    self.state.active_panel = None;
                } else if keysym == Keysym::Up || (modifiers.ctrl && keysym == Keysym::k) {
                    self.state.launcher.move_selection(-1);
                } else if keysym == Keysym::Down || (modifiers.ctrl && keysym == Keysym::j) {
                    self.state.launcher.move_selection(1);
                } else if keysym == Keysym::Tab {
                    self.state.launcher.cycle_mode(!modifiers.shift);
                } else if keysym == Keysym::ISO_Left_Tab {
                    self.state.launcher.cycle_mode(false);
                } else if keysym == Keysym::BackSpace {
                    self.state.launcher.pop_char();
                } else if let Some(text) = utf8 {
                    if !modifiers.ctrl && !modifiers.alt && text.chars().all(|c| !c.is_control()) {
                        self.state.launcher.push_input(text);
                    }
                }
                self.sync_surfaces(ctx);
                ctx.mark_dirty("overlay:active");
            }
            Some(PanelKind::WindowSwitcher) => {
                let win_count = self
                    .state
                    .accel
                    .snapshot
                    .read()
                    .map_or(0, |s| s.niri.windows.len());
                if keysym == Keysym::Escape {
                    self.state.active_panel = None;
                } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                    let target_id =
                        self.state.accel.snapshot.read().ok().and_then(|s| {
                            s.niri.windows.get(self.state.switcher_cursor).map(|w| w.id)
                        });
                    if let Some(id) = target_id {
                        self.state.active_panel = None;
                        std::thread::spawn(move || {
                            let _ = focus_window_id_sync(id);
                        });
                    }
                } else if win_count > 0
                    && (keysym == Keysym::Right || keysym == Keysym::Down || keysym == Keysym::Tab)
                {
                    self.state.switcher_cursor = (self.state.switcher_cursor + 1) % win_count;
                } else if win_count > 0
                    && (keysym == Keysym::Left
                        || keysym == Keysym::Up
                        || keysym == Keysym::ISO_Left_Tab)
                {
                    self.state.switcher_cursor = if self.state.switcher_cursor == 0 {
                        win_count - 1
                    } else {
                        self.state.switcher_cursor - 1
                    };
                }
                self.sync_surfaces(ctx);
                ctx.mark_dirty("overlay:active");
            }
            Some(PanelKind::Wallpaper) => {
                let total = self.state.wallpaper_thumbs.len();
                if keysym == Keysym::Escape {
                    self.state.active_panel = None;
                } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                    if let Some((path, _)) = self
                        .state
                        .wallpaper_thumbs
                        .get(self.state.wallpaper_cursor)
                        .cloned()
                    {
                        self.state.apply_wallpaper(&path, false);
                        self.state.save_config();
                    }
                    self.state.active_panel = None;
                } else if total > 0 && (keysym == Keysym::Right || keysym == Keysym::Down) {
                    self.state.wallpaper_cursor = (self.state.wallpaper_cursor + 1) % total;
                } else if total > 0 && (keysym == Keysym::Left || keysym == Keysym::Up) {
                    self.state.wallpaper_cursor = if self.state.wallpaper_cursor == 0 {
                        total - 1
                    } else {
                        self.state.wallpaper_cursor - 1
                    };
                }
                self.sync_surfaces(ctx);
                ctx.mark_all_dirty();
            }
            Some(PanelKind::Session) => {
                if keysym == Keysym::Escape {
                    self.state.active_panel = None;
                } else if keysym == Keysym::l {
                    self.engage_lock(ctx);
                } else if keysym == Keysym::e {
                    ShellAppState::trigger_session_command(SessionCommand::Logout);
                } else if keysym == Keysym::s {
                    if self.state.config.lockscreen.lock_before_suspend {
                        self.engage_lock(ctx);
                    }
                    ShellAppState::trigger_session_command(SessionCommand::Suspend);
                } else if keysym == Keysym::r {
                    ShellAppState::trigger_session_command(SessionCommand::Reboot);
                } else if keysym == Keysym::p {
                    ShellAppState::trigger_session_command(SessionCommand::Shutdown);
                }
                self.sync_surfaces(ctx);
                ctx.mark_dirty("overlay:active");
            }
            Some(_) if keysym == Keysym::Escape => {
                self.state.active_panel = None;
                self.sync_surfaces(ctx);
                ctx.mark_all_dirty();
            }
            _ => {}
        }
    }

    fn handle_files_key_press(
        &mut self,
        ctx: &mut WaylandCtx,
        keysym: Keysym,
        utf8: Option<&str>,
        modifiers: loom_qs::wayland::Modifiers,
    ) {
        let Some(ref mut exp) = self.state.explorer else {
            return;
        };

        if keysym == Keysym::Escape {
            if exp.path_edit_active {
                exp.path_edit_active = false;
            } else if exp.current_tab().filter_focused {
                let hidden = exp.config.show_hidden;
                let tab = exp.current_tab_mut();
                tab.filter_focused = false;
                tab.filter.clear();
                tab.refresh(hidden);
            } else {
                self.state.explorer = None;
                self.sync_surfaces(ctx);
                return;
            }
            ctx.mark_dirty("files:main");
            return;
        }

        if exp.path_edit_active {
            if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                let target = PathBuf::from(exp.path_input.trim());
                if target.is_dir() {
                    let hidden = exp.config.show_hidden;
                    exp.current_tab_mut().navigate(target, hidden);
                    exp.refresh_preview();
                }
                exp.path_edit_active = false;
            } else if keysym == Keysym::BackSpace {
                exp.path_input.pop();
            } else if let Some(text) = utf8 {
                if !modifiers.ctrl && !modifiers.alt && text.chars().all(|c| !c.is_control()) {
                    exp.path_input.push_str(text);
                }
            }
            ctx.mark_dirty("files:main");
            return;
        }

        if exp.current_tab().filter_focused {
            let hidden = exp.config.show_hidden;
            if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
                exp.current_tab_mut().filter_focused = false;
            } else if keysym == Keysym::BackSpace {
                let tab = exp.current_tab_mut();
                tab.filter.pop();
                tab.refresh(hidden);
            } else if let Some(text) = utf8 {
                if !modifiers.ctrl && !modifiers.alt && text.chars().all(|c| !c.is_control()) {
                    let tab = exp.current_tab_mut();
                    tab.filter.push_str(text);
                    tab.refresh(hidden);
                }
            }
            exp.refresh_preview();
            ctx.mark_dirty("files:main");
            return;
        }

        if modifiers.ctrl && keysym == Keysym::l {
            exp.path_input = exp.current_tab().cwd.display().to_string();
            exp.path_edit_active = true;
        } else if modifiers.ctrl && keysym == Keysym::z {
            exp.undo();
        } else if modifiers.ctrl && keysym == Keysym::y {
            exp.redo();
        } else if modifiers.ctrl && keysym == Keysym::t {
            exp.open_new_tab();
        } else if modifiers.ctrl && keysym == Keysym::h {
            exp.config.show_hidden = !exp.config.show_hidden;
            exp.reload_current();
        } else if keysym == Keysym::BackSpace {
            let hidden = exp.config.show_hidden;
            exp.current_tab_mut().go_up(hidden);
            exp.refresh_preview();
        } else if keysym == Keysym::Up || keysym == Keysym::k {
            exp.current_tab_mut().move_selection(-1);
            exp.refresh_preview();
        } else if keysym == Keysym::Down || keysym == Keysym::j {
            exp.current_tab_mut().move_selection(1);
            exp.refresh_preview();
        } else if keysym == Keysym::Return || keysym == Keysym::KP_Enter {
            let _ = exp.activate_selected();
        } else if keysym == Keysym::Delete {
            exp.trash_selected();
        } else if keysym == Keysym::F5 {
            exp.reload_current();
        } else if keysym == Keysym::slash {
            exp.current_tab_mut().filter_focused = true;
        }
        ctx.mark_dirty("files:main");
    }
}

impl WaylandApp for LoomShellApp {
    fn on_event(&mut self, ctx: &mut WaylandCtx, event: RuntimeEvent) {
        match event {
            RuntimeEvent::Started | RuntimeEvent::OutputsChanged => {
                ctx.set_font_families(
                    &self.state.config.shell.shell.font_family,
                    &self.state.config.shell.shell.display_font,
                    &self.state.config.shell.shell.mono_font,
                );
                self.sync_surfaces(ctx);
            }
            RuntimeEvent::Wakeup => {
                let drained: Vec<_> = self
                    .state
                    .pending_ipc
                    .lock()
                    .map(|mut q| q.drain(..).collect())
                    .unwrap_or_default();
                for (req, reply) in drained {
                    let resp = self.handle_ipc_request(ctx, req);
                    if let Some(tx) = reply {
                        let _ = tx.send(resp);
                    }
                }

                if let Ok(mut slot) = self.pam_result.lock() {
                    if let Some(res) = slot.take() {
                        match res {
                            Ok(()) => {
                                self.state.lockscreen.password.clear();
                                self.state.lockscreen.error_message = None;
                                ctx.unlock_session();
                            }
                            Err(msg) => {
                                self.state.lockscreen.password.clear();
                                self.state.lockscreen.error_message = Some(msg);
                            }
                        }
                    }
                }

                if let Some(cpu_pct) = self
                    .state
                    .accel
                    .snapshot
                    .read()
                    .ok()
                    .map(|s| s.sysmon.cpu_percent)
                {
                    self.state.push_cpu_sample(cpu_pct);
                }

                self.sync_surfaces(ctx);
                ctx.mark_all_dirty();
            }
            RuntimeEvent::Tick { dt_secs } => {
                let springs_moving = self.state.springs.step(dt_secs);

                let osd_expired = self
                    .state
                    .osd
                    .as_ref()
                    .is_some_and(|o| Instant::now() >= o.expires_at);
                if osd_expired {
                    self.state.osd = None;
                }

                let now_sec = Local::now().timestamp();
                let sec_changed = now_sec != self.last_clock_second;
                let now_min = now_sec / 60;
                let min_changed = now_min != self.last_clock_minute;
                if sec_changed {
                    self.last_clock_second = now_sec;
                }
                if min_changed {
                    self.last_clock_minute = now_min;
                }

                self.sync_surfaces(ctx);

                if springs_moving {
                    ctx.mark_dirty("overlay:active");
                    self.mark_bars_dirty(ctx);
                } else {
                    if sec_changed && self.state.config.shell.shell.time_format.contains("%S") {
                        self.mark_bars_dirty(ctx);
                    }
                    if min_changed {
                        self.mark_bars_dirty(ctx);
                        self.mark_desktops_dirty(ctx);
                        if ctx.is_locked() {
                            ctx.mark_all_dirty();
                        }
                    }
                }
            }
            RuntimeEvent::ModifiersChanged { modifiers } => {
                self.state.lockscreen.caps_lock = modifiers.caps_lock;
                if ctx.is_locked() {
                    ctx.mark_all_dirty();
                }
            }
            RuntimeEvent::PointerMove { surface, .. } => {
                if surface.starts_with("bar:") && !self.state.bar_hovered {
                    self.state.bar_hovered = true;
                    self.sync_surfaces(ctx);
                    self.mark_bars_dirty(ctx);
                }
            }
            RuntimeEvent::PointerLeave { surface } => {
                if surface.starts_with("bar:") && self.state.bar_hovered {
                    self.state.bar_hovered = false;
                    self.sync_surfaces(ctx);
                    self.mark_bars_dirty(ctx);
                }
            }
            RuntimeEvent::Scroll { surface, delta_y } => {
                if surface.starts_with("bar:") {
                    let cmd = if delta_y < 0.0 {
                        AudioCommand::VolumeUp
                    } else {
                        AudioCommand::VolumeDown
                    };
                    self.state
                        .spawn_hardware_action(&IpcRequest::Audio { action: cmd }, &self.ping);
                    self.sync_surfaces(ctx);
                    ctx.mark_all_dirty();
                } else if surface == "files:main" {
                    if let Some(ref mut exp) = self.state.explorer {
                        let step = if delta_y > 0.0 { 1 } else { -1 };
                        exp.current_tab_mut().move_selection(step);
                        exp.refresh_preview();
                        ctx.mark_dirty("files:main");
                    }
                } else if surface == "overlay:active"
                    && self.state.active_panel == Some(PanelKind::Launcher)
                {
                    let step = if delta_y > 0.0 { 1 } else { -1 };
                    self.state.launcher.move_selection(step);
                    ctx.mark_dirty("overlay:active");
                }
            }
            RuntimeEvent::Click {
                surface,
                action: Some(act),
                ..
            } => {
                self.handle_click_action(ctx, &surface, &act);
            }
            RuntimeEvent::KeyPress {
                surface,
                keysym,
                utf8,
                modifiers,
            } => {
                self.handle_key_press(ctx, surface.as_deref(), keysym, utf8.as_deref(), modifiers);
            }
            RuntimeEvent::WindowClosed { surface } => {
                if surface == "files:main" {
                    self.state.explorer = None;
                    self.files_open = false;
                    ctx.remove_window("files:main");
                }
            }
            RuntimeEvent::SessionLocked => {
                self.state.lockscreen.locked_at = Some(Instant::now());
                ctx.mark_all_dirty();
            }
            RuntimeEvent::SessionLockFinished => {
                self.state.lockscreen.password.clear();
                self.state.lockscreen.error_message = None;
                self.state.lockscreen.locked_at = None;
                self.sync_surfaces(ctx);
                ctx.mark_all_dirty();
            }
            RuntimeEvent::Click { action: None, .. } => {}
        }
    }

    fn render_surface(
        &mut self,
        _ctx: &WaylandCtx,
        key: &str,
        width: u32,
        height: u32,
    ) -> RenderFrame {
        let animating = self.state.springs.is_animating();

        let tree = if let Some(_out) = key.strip_prefix("bar:") {
            let visible = self.state.is_bar_visible(self.has_windows_on_focused());
            bar::build_bar_tree(&self.state, width, height, visible)
        } else if key.starts_with("dock:") {
            bar::build_dock_tree(&self.state, width, height)
        } else if key.starts_with("desktop:") {
            desktop::build_desktop_tree(&mut self.state, width, height)
        } else if key.starts_with("lock:") {
            lockscreen::build_lockscreen_tree(&mut self.state, width, height)
        } else if key == "files:main" {
            if let Some(ref mut exp) = self.state.explorer {
                exp.build_ui_tree(&self.state.scheme, width, height)
            } else {
                UiTree::new()
            }
        } else if key == "overlay:osd" {
            overlays::build_osd_tree(&self.state, width, height)
        } else if key == "overlay:toasts" {
            overlays::build_toasts_tree(&self.state, width, height)
        } else if key == "overlay:polkit" {
            overlays::build_polkit_tree(&self.state, width, height)
        } else if key == "overlay:active" {
            match self.state.active_panel {
                Some(PanelKind::Launcher) => {
                    overlays::build_integrated_launcher_tree(&self.state, width, height)
                }
                Some(PanelKind::ControlCenter | PanelKind::Notifications) => {
                    control_center::build_control_center_tree(&self.state, width, height)
                }
                Some(PanelKind::Wallpaper) => {
                    wallpaper::build_wallpaper_tree(&self.state, width, height)
                }
                Some(PanelKind::Session) => {
                    overlays::build_session_tree(&self.state, width, height)
                }
                Some(PanelKind::Settings) => {
                    settings::build_settings_tree(&self.state, width, height)
                }
                Some(PanelKind::WindowSwitcher) => {
                    overlays::build_switcher_tree(&self.state, width, height)
                }
                _ => UiTree::new(),
            }
        } else {
            UiTree::new()
        };

        RenderFrame { tree, animating }
    }

    fn next_wakeup(&self) -> Option<Duration> {
        if self.state.osd.is_some() {
            Some(Duration::from_millis(250))
        } else {
            Some(Duration::from_secs(1))
        }
    }
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    else {
        eprintln!("failed to initialize async runtime");
        return ExitCode::FAILURE;
    };
    let _rt_guard = rt.enter();

    let cfg = LoomConfig::load_or_default().unwrap_or_default();
    let (accel, mut accel_rx) = AccelDaemon::start(cfg.shell.shell.budget);
    let pending_ipc: PendingIpcQueue = Arc::new(Mutex::new(VecDeque::new()));
    let lock_on_suspend = Arc::new(AtomicBool::new(cfg.lockscreen.lock_before_suspend));

    info!(
        "starting loom-shell {} (palette={}, style={})",
        env!("CARGO_PKG_VERSION"),
        cfg.theme.theme.palette,
        cfg.shell.shell.style
    );

    let run_res = run_wayland_app(move |ping, ctx| {
        ctx.set_font_families(
            &cfg.shell.shell.font_family,
            &cfg.shell.shell.display_font,
            &cfg.shell.shell.mono_font,
        );

        let wakeup_ping = ping.clone();
        tokio::spawn(async move {
            while accel_rx.recv().await.is_some() {
                wakeup_ping.ping();
            }
        });

        spawn_ipc_server(Arc::clone(&pending_ipc), ping.clone());
        lockscreen::spawn_logind_sleep_watcher(
            Arc::clone(&pending_ipc),
            Arc::clone(&lock_on_suspend),
            ping.clone(),
        );
        let watcher = start_config_watcher(Arc::clone(&pending_ipc), ping.clone());

        Box::new(LoomShellApp::new(
            cfg,
            accel,
            pending_ipc,
            ping,
            lock_on_suspend,
            watcher,
        ))
    });

    let _ = fs::remove_file(socket_path());

    if let Err(err) = run_res {
        error!("loom-shell exited with error: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
