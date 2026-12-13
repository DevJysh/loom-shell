//! `smithay-client-toolkit` 0.19 + `calloop` 0.13 Wayland layer-shell, window, and session-lock
//! runtime with RAII surface cleanup and damage-driven frame pacing.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::ping::make_ping;
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::protocol::{
    wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface,
};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::session_lock::{
    SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
    SessionLockSurfaceConfigure,
};
use smithay_client_toolkit::shell::wlr_layer::{
    LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::xdg::window::{
    Window, WindowConfigure, WindowDecorations, WindowHandler,
};
use smithay_client_toolkit::shell::xdg::XdgShell;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_session_lock, delegate_shm, delegate_xdg_shell,
    delegate_xdg_window, registry_handlers,
};
use thiserror::Error;
use tracing::warn;

pub use smithay_client_toolkit::reexports::calloop::ping::Ping;
pub use smithay_client_toolkit::seat::keyboard::{Keysym, Modifiers};
pub use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, Layer};

use crate::arena::{HitBox, UiTree};
use crate::comic::{write_pixmap_to_argb8888, ComicCanvas};
use crate::layout::{compute_layout, hit_test};

/// Errors raised while initializing or dispatching the Wayland event loop.
#[derive(Debug, Error)]
pub enum WaylandError {
    /// Failed to connect to `$WAYLAND_DISPLAY`.
    #[error("failed to connect to Wayland display: {0}")]
    Connect(String),
    /// Missing required Wayland global (`wl_compositor`, `wl_shm`, etc.).
    #[error("required Wayland protocol `{0}` is unavailable")]
    MissingGlobal(&'static str),
    /// Event loop initialization or dispatch error.
    #[error("Wayland event loop error: {0}")]
    EventLoop(String),
}

/// Logical descriptor of a connected Wayland monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaylandOutputInfo {
    /// Output connector name (e.g. `eDP-1`, `DP-1`).
    pub name: String,
    /// Logical width in compositor coordinates.
    pub width: u32,
    /// Logical height in compositor coordinates.
    pub height: u32,
    /// Integer display scale factor.
    pub scale_factor: i32,
}

/// Configuration for creating or updating a `zwlr_layer_shell_v1` surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerSpec {
    /// Layer namespace identifier.
    pub namespace: String,
    /// Wayland layer (`Background`, `Bottom`, `Top`, `Overlay`).
    pub layer: Layer,
    /// Screen edge anchor flags.
    pub anchor: Anchor,
    /// Requested logical width (`0` stretches across anchored horizontal edges).
    pub width: u32,
    /// Requested logical height (`0` stretches across anchored vertical edges).
    pub height: u32,
    /// Exclusive compositor zone (`-1` lets floating surfaces span over reserved bars).
    pub exclusive_zone: i32,
    /// Margin offsets `(top, right, bottom, left)`.
    pub margin: (i32, i32, i32, i32),
    /// Keyboard focus behavior.
    pub keyboard: KeyboardInteractivity,
    /// Optional target output connector name (`None` = compositor default).
    pub output_name: Option<String>,
}

/// Configuration for creating an `xdg_toplevel` application window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowSpec {
    /// Window title bar string.
    pub title: String,
    /// Wayland `app_id`.
    pub app_id: String,
    /// Initial width in logical pixels.
    pub width: u32,
    /// Initial height in logical pixels.
    pub height: u32,
    /// Optional minimum window dimensions.
    pub min_size: Option<(u32, u32)>,
}

/// Result returned by [`WaylandApp::render_surface`].
#[derive(Debug)]
pub struct RenderFrame {
    /// Generational UI tree to lay out and rasterize.
    pub tree: UiTree,
    /// True while springs/animations are actively running so frame callbacks continue.
    pub animating: bool,
}

/// High-level events delivered to a [`WaylandApp`] implementation.
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    /// Application initialized and connected outputs discovered.
    Started,
    /// External background thread (`loom-accel`, IPC server) requested refresh via [`Ping`].
    Wakeup,
    /// Periodic animation/timer tick (`dt_secs`).
    Tick {
        /// Elapsed seconds since previous tick.
        dt_secs: f32,
    },
    /// Connected monitor geometry or scale factor changed.
    OutputsChanged,
    /// Pointer clicked on a surface at logical coordinates `(x, y)` and resolved `action`.
    Click {
        /// Surface key where click landed.
        surface: String,
        /// Logical X inside surface.
        x: f32,
        /// Logical Y inside surface.
        y: f32,
        /// Linux mouse button code (`0x110` left, `0x111` right, `0x112` middle).
        button: u32,
        /// Optional hit-tested action string from `UiNode::action`.
        action: Option<String>,
    },
    /// Pointer moved inside a surface.
    PointerMove {
        /// Target surface key.
        surface: String,
        /// Logical X coordinate.
        x: f32,
        /// Logical Y coordinate.
        y: f32,
    },
    /// Pointer exited a surface.
    PointerLeave {
        /// Surface key exited.
        surface: String,
    },
    /// Pointer scroll axis event.
    Scroll {
        /// Target surface key.
        surface: String,
        /// Vertical scroll delta (`> 0` down, `< 0` up).
        delta_y: f64,
    },
    /// Keyboard press or repeat event on the currently focused surface.
    KeyPress {
        /// Focused surface key if known.
        surface: Option<String>,
        /// XKB keysym.
        keysym: Keysym,
        /// UTF-8 character text if printable.
        utf8: Option<String>,
        /// Active keyboard modifiers.
        modifiers: Modifiers,
    },
    /// XKB modifier flags updated (including Caps Lock state).
    ModifiersChanged {
        /// Current modifier flags.
        modifiers: Modifiers,
    },
    /// An `xdg_toplevel` window close button was triggered.
    WindowClosed {
        /// Key of the closed window.
        surface: String,
    },
    /// Compositor engaged `ext-session-lock-v1`.
    SessionLocked,
    /// Compositor revoked or ended the session lock.
    SessionLockFinished,
}

/// Trait implemented by Loom Shell applications running on `loom-qs`.
pub trait WaylandApp {
    /// Handles lifecycle, timer, IPC wakeup, and input events.
    fn on_event(&mut self, ctx: &mut WaylandCtx, event: RuntimeEvent);

    /// Builds the UI tree for surface `key` at logical `(width, height)`.
    fn render_surface(
        &mut self,
        ctx: &WaylandCtx,
        key: &str,
        width: u32,
        height: u32,
    ) -> RenderFrame;

    /// Optional duration until next scheduled static UI wakeup (e.g. clock tick, OSD hide).
    fn next_wakeup(&self) -> Option<Duration> {
        None
    }
}

struct ManagedLayer {
    spec: LayerSpec,
    layer: LayerSurface,
    pool: SlotPool,
    width: u32,
    height: u32,
    scale: i32,
    configured: bool,
    dirty: bool,
    animating: bool,
    frame_pending: bool,
    hit_boxes: Vec<HitBox>,
    last_nodes: usize,
}

struct ManagedWindow {
    window: Window,
    pool: SlotPool,
    width: u32,
    height: u32,
    scale: i32,
    configured: bool,
    dirty: bool,
    animating: bool,
    frame_pending: bool,
    hit_boxes: Vec<HitBox>,
    last_nodes: usize,
}

struct ManagedLockSurface {
    surface: SessionLockSurface,
    pool: SlotPool,
    width: u32,
    height: u32,
    scale: i32,
    configured: bool,
    dirty: bool,
    animating: bool,
    frame_pending: bool,
    hit_boxes: Vec<HitBox>,
    last_nodes: usize,
}

/// Imperative Wayland context passed to [`WaylandApp`] callbacks.
pub struct WaylandCtx {
    conn: Connection,
    qh: QueueHandle<HostState>,
    compositor: CompositorState,
    layer_shell: Option<LayerShell>,
    xdg_shell: Option<XdgShell>,
    session_lock_state: Option<SessionLockState>,
    shm: Shm,
    output_state: OutputState,
    canvas: ComicCanvas,
    layers: BTreeMap<String, ManagedLayer>,
    windows: BTreeMap<String, ManagedWindow>,
    lock_session: Option<SessionLock>,
    lock_surfaces: BTreeMap<String, ManagedLockSurface>,
    outputs_cache: Vec<WaylandOutputInfo>,
    exit_requested: bool,
}

impl WaylandCtx {
    /// Connected monitor descriptors.
    #[must_use]
    pub fn outputs(&self) -> &[WaylandOutputInfo] {
        &self.outputs_cache
    }

    /// Updates font family names used for text shaping across all surfaces.
    pub fn set_font_families(&mut self, ui: &str, display: &str, mono: &str) {
        self.canvas.set_fonts(ui, display, mono);
    }

    /// Requests application loop termination.
    pub fn exit(&mut self) {
        self.exit_requested = true;
    }

    /// Returns `(active_surfaces, total_arena_nodes)` for `loom doctor --mem`.
    #[must_use]
    pub fn diagnostics(&self) -> (usize, usize) {
        let count = self.layers.len() + self.windows.len() + self.lock_surfaces.len();
        let nodes = self.layers.values().map(|l| l.last_nodes).sum::<usize>()
            + self.windows.values().map(|w| w.last_nodes).sum::<usize>()
            + self
                .lock_surfaces
                .values()
                .map(|l| l.last_nodes)
                .sum::<usize>();
        (count, nodes)
    }

    /// Marks surface `key` dirty for immediate re-render.
    pub fn mark_dirty(&mut self, key: &str) {
        if let Some(l) = self.layers.get_mut(key) {
            l.dirty = true;
        }
        if let Some(w) = self.windows.get_mut(key) {
            w.dirty = true;
        }
        if let Some(ls) = self.lock_surfaces.get_mut(key) {
            ls.dirty = true;
        }
    }

    /// Marks every currently mapped surface dirty for re-render.
    pub fn mark_all_dirty(&mut self) {
        for l in self.layers.values_mut() {
            l.dirty = true;
        }
        for w in self.windows.values_mut() {
            w.dirty = true;
        }
        for ls in self.lock_surfaces.values_mut() {
            ls.dirty = true;
        }
    }

    /// Creates or updates a `zwlr_layer_shell_v1` surface.
    pub fn ensure_layer(&mut self, key: &str, spec: LayerSpec) {
        if let Some(existing) = self.layers.get_mut(key) {
            if existing.spec != spec {
                existing.layer.set_layer(spec.layer);
                existing.layer.set_anchor(spec.anchor);
                existing.layer.set_size(spec.width, spec.height);
                existing.layer.set_exclusive_zone(spec.exclusive_zone);
                existing.layer.set_margin(
                    spec.margin.0,
                    spec.margin.1,
                    spec.margin.2,
                    spec.margin.3,
                );
                existing.layer.set_keyboard_interactivity(spec.keyboard);
                existing.layer.commit();
                existing.spec = spec;
            }
            existing.dirty = true;
            return;
        }

        let Some(ref layer_shell) = self.layer_shell else {
            warn!("compositor does not expose zwlr_layer_shell_v1");
            return;
        };

        let target_output = spec
            .output_name
            .as_deref()
            .and_then(|name| self.find_wl_output(name));
        let surface = self.compositor.create_surface(&self.qh);
        let layer = layer_shell.create_layer_surface(
            &self.qh,
            surface,
            spec.layer,
            Some(spec.namespace.clone()),
            target_output.as_ref(),
        );
        layer.set_anchor(spec.anchor);
        layer.set_size(spec.width, spec.height);
        layer.set_exclusive_zone(spec.exclusive_zone);
        layer.set_margin(spec.margin.0, spec.margin.1, spec.margin.2, spec.margin.3);
        layer.set_keyboard_interactivity(spec.keyboard);
        layer.commit();

        let init_w = spec.width.max(64);
        let init_h = spec.height.max(32);
        let Ok(pool) = SlotPool::new((init_w * init_h * 4 * 2) as usize, &self.shm) else {
            return;
        };

        self.layers.insert(
            key.to_owned(),
            ManagedLayer {
                spec,
                layer,
                pool,
                width: init_w,
                height: init_h,
                scale: 1,
                configured: false,
                dirty: true,
                animating: false,
                frame_pending: false,
                hit_boxes: Vec::new(),
                last_nodes: 0,
            },
        );
    }

    /// Destroys a layer surface immediately and reclaims its SHM buffer pool.
    pub fn remove_layer(&mut self, key: &str) {
        self.layers.remove(key);
    }

    /// Creates an `xdg_toplevel` window if not already open.
    pub fn ensure_window(&mut self, key: &str, spec: &WindowSpec) {
        if let Some(existing) = self.windows.get_mut(key) {
            existing.window.set_title(&spec.title);
            existing.dirty = true;
            return;
        }

        let Some(ref xdg_shell) = self.xdg_shell else {
            warn!("compositor does not expose xdg_wm_base");
            return;
        };

        let surface = self.compositor.create_surface(&self.qh);
        let window = xdg_shell.create_window(surface, WindowDecorations::RequestServer, &self.qh);
        window.set_title(&spec.title);
        window.set_app_id(&spec.app_id);
        if let Some(min) = spec.min_size {
            window.set_min_size(Some(min));
        }
        window.commit();

        let Ok(pool) = SlotPool::new(
            (spec.width.max(64) * spec.height.max(64) * 8) as usize,
            &self.shm,
        ) else {
            return;
        };

        self.windows.insert(
            key.to_owned(),
            ManagedWindow {
                window,
                pool,
                width: spec.width,
                height: spec.height,
                scale: 1,
                configured: false,
                dirty: true,
                animating: false,
                frame_pending: false,
                hit_boxes: Vec::new(),
                last_nodes: 0,
            },
        );
    }

    /// Destroys an `xdg_toplevel` window and reclaims its SHM buffer pool.
    pub fn remove_window(&mut self, key: &str) {
        self.windows.remove(key);
    }

    /// Engages `ext-session-lock-v1` across all connected outputs.
    pub fn lock_session(&mut self) {
        if self.lock_session.is_some() {
            return;
        }
        let Some(ref lock_state) = self.session_lock_state else {
            warn!("compositor does not support ext-session-lock-v1");
            return;
        };
        match lock_state.lock(&self.qh) {
            Ok(lock) => {
                self.lock_session = Some(lock);
            }
            Err(err) => {
                warn!("failed to acquire session lock: {err}");
            }
        }
    }

    /// Returns `true` while a session lock is active.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.lock_session.is_some()
    }

    /// Releases the active `ext-session-lock-v1` lock and drops all lock surfaces & SHM pools.
    pub fn unlock_session(&mut self) {
        if let Some(lock) = self.lock_session.take() {
            lock.unlock();
            let _ = self.conn.roundtrip();
        }
        self.lock_surfaces.clear();
    }

    fn find_wl_output(&self, name: &str) -> Option<wl_output::WlOutput> {
        for out in self.output_state.outputs() {
            if let Some(info) = self.output_state.info(&out) {
                if info.name.as_deref() == Some(name) {
                    return Some(out);
                }
            }
        }
        None
    }

    fn refresh_outputs_cache(&mut self) {
        let mut list = Vec::new();
        for out in self.output_state.outputs() {
            if let Some(info) = self.output_state.info(&out) {
                #[allow(clippy::cast_sign_loss)]
                let (w, h) = info.logical_size.map_or((1920, 1080), |(lw, lh)| {
                    (lw.max(1) as u32, lh.max(1) as u32)
                });
                list.push(WaylandOutputInfo {
                    name: info.name.unwrap_or_else(|| format!("output-{}", info.id)),
                    width: w,
                    height: h,
                    scale_factor: info.scale_factor.max(1),
                });
            }
        }
        self.outputs_cache = list;
    }

    fn lookup_surface_key(&self, surf: &wl_surface::WlSurface) -> Option<String> {
        for (k, v) in &self.layers {
            if v.layer.wl_surface() == surf {
                return Some(k.clone());
            }
        }
        for (k, v) in &self.windows {
            if v.window.wl_surface() == surf {
                return Some(k.clone());
            }
        }
        for (k, v) in &self.lock_surfaces {
            if v.surface.wl_surface() == surf {
                return Some(k.clone());
            }
        }
        None
    }

    fn lookup_hit_action(&self, key: &str, x: f32, y: f32) -> Option<String> {
        let boxes = self
            .layers
            .get(key)
            .map(|l| l.hit_boxes.as_slice())
            .or_else(|| self.windows.get(key).map(|w| w.hit_boxes.as_slice()))
            .or_else(|| {
                self.lock_surfaces
                    .get(key)
                    .map(|ls| ls.hit_boxes.as_slice())
            })?;
        hit_test(boxes, x, y).map(str::to_owned)
    }

    fn any_animating(&self) -> bool {
        self.layers.values().any(|l| l.animating)
            || self.windows.values().any(|w| w.animating)
            || self.lock_surfaces.values().any(|ls| ls.animating)
    }
}

struct HostState {
    ctx: WaylandCtx,
    app: Box<dyn WaylandApp>,
    registry_state: RegistryState,
    seat_state: SeatState,
    loop_handle: smithay_client_toolkit::reexports::calloop::LoopHandle<'static, Self>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    focused_surface: Option<String>,
    modifiers: Modifiers,
}

impl HostState {
    fn render_dirty_surfaces(&mut self) {
        let layer_keys: Vec<String> = self
            .ctx
            .layers
            .iter()
            .filter(|(_, s)| s.configured && (s.dirty || (s.animating && !s.frame_pending)))
            .map(|(k, _)| k.clone())
            .collect();

        for key in layer_keys {
            let Some((w, h, scale)) = self
                .ctx
                .layers
                .get(&key)
                .map(|l| (l.width, l.height, l.scale))
            else {
                continue;
            };
            let frame = self.app.render_surface(&self.ctx, &key, w, h);
            let layout = compute_layout(&frame.tree, w as f32, h as f32);
            let pixmap =
                self.ctx
                    .canvas
                    .render_tree(&frame.tree, &layout.rects, w, h, scale as f32);

            if let Some(entry) = self.ctx.layers.get_mut(&key) {
                let phys_w = pixmap.width() as i32;
                let phys_h = pixmap.height() as i32;
                let stride = phys_w * 4;
                let needed = (stride * phys_h * 2).max(4096) as usize;
                if entry.pool.len() < needed || entry.pool.len() > needed * 4 {
                    if let Ok(new_pool) = SlotPool::new(needed, &self.ctx.shm) {
                        entry.pool = new_pool;
                    }
                }
                if let Ok((buffer, buf_slice)) =
                    entry
                        .pool
                        .create_buffer(phys_w, phys_h, stride, wl_shm::Format::Argb8888)
                {
                    write_pixmap_to_argb8888(&pixmap, buf_slice);
                    let wl_surf = entry.layer.wl_surface();
                    wl_surf.set_buffer_scale(scale);
                    wl_surf.damage_buffer(0, 0, phys_w, phys_h);
                    if frame.animating {
                        wl_surf.frame(&self.ctx.qh, wl_surf.clone());
                        entry.frame_pending = true;
                    } else {
                        entry.frame_pending = false;
                    }
                    let _ = buffer.attach_to(wl_surf);
                    entry.layer.commit();
                }
                entry.hit_boxes = layout.hit_boxes;
                entry.last_nodes = frame.tree.node_count();
                entry.dirty = false;
                entry.animating = frame.animating;
            }
        }

        let win_keys: Vec<String> = self
            .ctx
            .windows
            .iter()
            .filter(|(_, s)| s.configured && (s.dirty || (s.animating && !s.frame_pending)))
            .map(|(k, _)| k.clone())
            .collect();

        for key in win_keys {
            let Some((w, h, scale)) = self
                .ctx
                .windows
                .get(&key)
                .map(|win| (win.width, win.height, win.scale))
            else {
                continue;
            };
            let frame = self.app.render_surface(&self.ctx, &key, w, h);
            let layout = compute_layout(&frame.tree, w as f32, h as f32);
            let pixmap =
                self.ctx
                    .canvas
                    .render_tree(&frame.tree, &layout.rects, w, h, scale as f32);

            if let Some(entry) = self.ctx.windows.get_mut(&key) {
                let phys_w = pixmap.width() as i32;
                let phys_h = pixmap.height() as i32;
                let stride = phys_w * 4;
                let needed = (stride * phys_h * 2).max(4096) as usize;
                if entry.pool.len() < needed || entry.pool.len() > needed * 4 {
                    if let Ok(new_pool) = SlotPool::new(needed, &self.ctx.shm) {
                        entry.pool = new_pool;
                    }
                }
                if let Ok((buffer, buf_slice)) =
                    entry
                        .pool
                        .create_buffer(phys_w, phys_h, stride, wl_shm::Format::Argb8888)
                {
                    write_pixmap_to_argb8888(&pixmap, buf_slice);
                    let wl_surf = entry.window.wl_surface();
                    wl_surf.set_buffer_scale(scale);
                    wl_surf.damage_buffer(0, 0, phys_w, phys_h);
                    if frame.animating {
                        wl_surf.frame(&self.ctx.qh, wl_surf.clone());
                        entry.frame_pending = true;
                    } else {
                        entry.frame_pending = false;
                    }
                    let _ = buffer.attach_to(wl_surf);
                    entry.window.commit();
                }
                entry.hit_boxes = layout.hit_boxes;
                entry.last_nodes = frame.tree.node_count();
                entry.dirty = false;
                entry.animating = frame.animating;
            }
        }

        let lock_keys: Vec<String> = self
            .ctx
            .lock_surfaces
            .iter()
            .filter(|(_, s)| s.configured && (s.dirty || (s.animating && !s.frame_pending)))
            .map(|(k, _)| k.clone())
            .collect();

        for key in lock_keys {
            let Some((w, h, scale)) = self
                .ctx
                .lock_surfaces
                .get(&key)
                .map(|ls| (ls.width, ls.height, ls.scale))
            else {
                continue;
            };
            let frame = self.app.render_surface(&self.ctx, &key, w, h);
            let layout = compute_layout(&frame.tree, w as f32, h as f32);
            let pixmap =
                self.ctx
                    .canvas
                    .render_tree(&frame.tree, &layout.rects, w, h, scale as f32);

            if let Some(entry) = self.ctx.lock_surfaces.get_mut(&key) {
                let phys_w = pixmap.width() as i32;
                let phys_h = pixmap.height() as i32;
                let stride = phys_w * 4;
                let needed = (stride * phys_h * 2).max(4096) as usize;
                if entry.pool.len() < needed {
                    if let Ok(new_pool) = SlotPool::new(needed, &self.ctx.shm) {
                        entry.pool = new_pool;
                    }
                }
                if let Ok((buffer, buf_slice)) =
                    entry
                        .pool
                        .create_buffer(phys_w, phys_h, stride, wl_shm::Format::Argb8888)
                {
                    write_pixmap_to_argb8888(&pixmap, buf_slice);
                    let wl_surf = entry.surface.wl_surface();
                    wl_surf.set_buffer_scale(scale);
                    wl_surf.damage_buffer(0, 0, phys_w, phys_h);
                    if frame.animating {
                        wl_surf.frame(&self.ctx.qh, wl_surf.clone());
                        entry.frame_pending = true;
                    } else {
                        entry.frame_pending = false;
                    }
                    let _ = buffer.attach_to(wl_surf);
                    wl_surf.commit();
                }
                entry.hit_boxes = layout.hit_boxes;
                entry.last_nodes = frame.tree.node_count();
                entry.dirty = false;
                entry.animating = frame.animating;
            }
        }
    }

    fn handle_key_event(&mut self, event: KeyEvent) {
        let ev = RuntimeEvent::KeyPress {
            surface: self.focused_surface.clone(),
            keysym: event.keysym,
            utf8: event.utf8,
            modifiers: self.modifiers,
        };
        self.app.on_event(&mut self.ctx, ev);
    }
}

/// Initializes a Wayland connection, runs the `calloop` event loop, and returns cleanly once
/// [`WaylandCtx::exit`] is requested.
///
/// # Errors
///
/// Returns [`WaylandError`] if connecting to Wayland fails or required globals are missing.
pub fn run_wayland_app<F>(init: F) -> Result<(), WaylandError>
where
    F: FnOnce(Ping, &mut WaylandCtx) -> Box<dyn WaylandApp>,
{
    let conn = Connection::connect_to_env().map_err(|e| WaylandError::Connect(e.to_string()))?;
    let (globals, event_queue) =
        registry_queue_init(&conn).map_err(|e| WaylandError::Connect(e.to_string()))?;
    let qh: QueueHandle<HostState> = event_queue.handle();

    let mut event_loop: EventLoop<HostState> =
        EventLoop::try_new().map_err(|e| WaylandError::EventLoop(e.to_string()))?;
    let loop_handle = event_loop.handle();

    WaylandSource::new(conn.clone(), event_queue)
        .insert(loop_handle.clone())
        .map_err(|e| WaylandError::EventLoop(e.to_string()))?;

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|_| WaylandError::MissingGlobal("wl_compositor"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|_| WaylandError::MissingGlobal("wl_shm"))?;
    let layer_shell = LayerShell::bind(&globals, &qh).ok();
    let xdg_shell = XdgShell::bind(&globals, &qh).ok();
    let session_lock_state = Some(SessionLockState::new(&globals, &qh));

    let registry_state = RegistryState::new(&globals);
    let seat_state = SeatState::new(&globals, &qh);
    let output_state = OutputState::new(&globals, &qh);

    let (ping, ping_source) = make_ping().map_err(|e| WaylandError::EventLoop(e.to_string()))?;

    let mut ctx = WaylandCtx {
        conn,
        qh,
        compositor,
        layer_shell,
        xdg_shell,
        session_lock_state,
        shm,
        output_state,
        canvas: ComicCanvas::default(),
        layers: BTreeMap::new(),
        windows: BTreeMap::new(),
        lock_session: None,
        lock_surfaces: BTreeMap::new(),
        outputs_cache: Vec::new(),
        exit_requested: false,
    };

    let app = init(ping, &mut ctx);
    let mut state = HostState {
        ctx,
        app,
        registry_state,
        seat_state,
        loop_handle: loop_handle.clone(),
        keyboard: None,
        pointer: None,
        focused_surface: None,
        modifiers: Modifiers::default(),
    };

    loop_handle
        .insert_source(ping_source, |(), (), state| {
            state.app.on_event(&mut state.ctx, RuntimeEvent::Wakeup);
        })
        .map_err(|e| WaylandError::EventLoop(e.to_string()))?;

    // Hydrate initial globals/outputs before invoking Started.
    let _ = event_loop.dispatch(Some(Duration::from_millis(20)), &mut state);
    state.ctx.refresh_outputs_cache();
    state.app.on_event(&mut state.ctx, RuntimeEvent::Started);
    state.render_dirty_surfaces();

    let mut last_tick = Instant::now();
    loop {
        if state.ctx.exit_requested {
            break;
        }
        let timeout = if state.ctx.any_animating() {
            Some(Duration::from_millis(16))
        } else {
            state.app.next_wakeup()
        };

        event_loop
            .dispatch(timeout, &mut state)
            .map_err(|e| WaylandError::EventLoop(e.to_string()))?;

        let now = Instant::now();
        let dt_secs = now.saturating_duration_since(last_tick).as_secs_f32();
        if state.ctx.any_animating() || state.app.next_wakeup().is_some() {
            last_tick = now;
            state
                .app
                .on_event(&mut state.ctx, RuntimeEvent::Tick { dt_secs });
        } else {
            last_tick = now;
        }

        state.render_dirty_surfaces();
    }

    Ok(())
}

impl CompositorHandler for HostState {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        let scale = new_factor.max(1);
        for entry in self.ctx.layers.values_mut() {
            if entry.layer.wl_surface() == surface {
                entry.scale = scale;
                entry.dirty = true;
            }
        }
        for entry in self.ctx.windows.values_mut() {
            if entry.window.wl_surface() == surface {
                entry.scale = scale;
                entry.dirty = true;
            }
        }
        for entry in self.ctx.lock_surfaces.values_mut() {
            if entry.surface.wl_surface() == surface {
                entry.scale = scale;
                entry.dirty = true;
            }
        }
    }

    fn transform_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _new_transform: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _time: u32,
    ) {
        if let Some(key) = self.ctx.lookup_surface_key(surface) {
            if let Some(l) = self.ctx.layers.get_mut(&key) {
                l.frame_pending = false;
                if l.animating {
                    l.dirty = true;
                }
            }
            if let Some(w) = self.ctx.windows.get_mut(&key) {
                w.frame_pending = false;
                if w.animating {
                    w.dirty = true;
                }
            }
            if let Some(ls) = self.ctx.lock_surfaces.get_mut(&key) {
                ls.frame_pending = false;
                if ls.animating {
                    ls.dirty = true;
                }
            }
        }
    }

    fn surface_enter(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _surface: &wl_surface::WlSurface,
        _output: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for HostState {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.ctx.output_state
    }

    fn new_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
        self.ctx.refresh_outputs_cache();
        self.app
            .on_event(&mut self.ctx, RuntimeEvent::OutputsChanged);
    }

    fn update_output(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
        self.ctx.refresh_outputs_cache();
        self.app
            .on_event(&mut self.ctx, RuntimeEvent::OutputsChanged);
    }

    fn output_destroyed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _output: wl_output::WlOutput,
    ) {
        self.ctx.refresh_outputs_cache();
        self.app
            .on_event(&mut self.ctx, RuntimeEvent::OutputsChanged);
    }
}

impl LayerShellHandler for HostState {
    fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, layer: &LayerSurface) {
        let target = self
            .ctx
            .layers
            .iter()
            .find(|(_, l)| l.layer.wl_surface() == layer.wl_surface())
            .map(|(k, _)| k.clone());
        if let Some(key) = target {
            self.ctx.layers.remove(&key);
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        for entry in self.ctx.layers.values_mut() {
            if entry.layer.wl_surface() == layer.wl_surface() {
                if configure.new_size.0 > 0 {
                    entry.width = configure.new_size.0;
                }
                if configure.new_size.1 > 0 {
                    entry.height = configure.new_size.1;
                }
                entry.configured = true;
                entry.dirty = true;
            }
        }
    }
}

impl WindowHandler for HostState {
    fn request_close(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, window: &Window) {
        let target = self
            .ctx
            .windows
            .iter()
            .find(|(_, w)| w.window.wl_surface() == window.wl_surface())
            .map(|(k, _)| k.clone());
        if let Some(key) = target {
            self.ctx.windows.remove(&key);
            self.app
                .on_event(&mut self.ctx, RuntimeEvent::WindowClosed { surface: key });
        }
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        window: &Window,
        configure: WindowConfigure,
        _serial: u32,
    ) {
        for entry in self.ctx.windows.values_mut() {
            if entry.window.wl_surface() == window.wl_surface() {
                if let Some(w) = configure.new_size.0 {
                    entry.width = w.get();
                }
                if let Some(h) = configure.new_size.1 {
                    entry.height = h.get();
                }
                entry.configured = true;
                entry.dirty = true;
            }
        }
    }
}

impl SessionLockHandler for HostState {
    fn locked(&mut self, _conn: &Connection, qh: &QueueHandle<Self>, session_lock: SessionLock) {
        for output in self.ctx.output_state.outputs() {
            let key = self
                .ctx
                .output_state
                .info(&output)
                .and_then(|i| i.name)
                .map_or_else(|| "lock:default".to_owned(), |n| format!("lock:{n}"));
            let wl_surf = self.ctx.compositor.create_surface(qh);
            let lock_surface = session_lock.create_lock_surface(wl_surf, &output, qh);
            if let Ok(pool) = SlotPool::new(1920 * 1080 * 4, &self.ctx.shm) {
                self.ctx.lock_surfaces.insert(
                    key,
                    ManagedLockSurface {
                        surface: lock_surface,
                        pool,
                        width: 1920,
                        height: 1080,
                        scale: 1,
                        configured: false,
                        dirty: true,
                        animating: false,
                        frame_pending: false,
                        hit_boxes: Vec::new(),
                        last_nodes: 0,
                    },
                );
            }
        }
        self.app
            .on_event(&mut self.ctx, RuntimeEvent::SessionLocked);
    }

    fn finished(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _session_lock: SessionLock,
    ) {
        self.ctx.lock_session = None;
        self.ctx.lock_surfaces.clear();
        self.app
            .on_event(&mut self.ctx, RuntimeEvent::SessionLockFinished);
    }

    fn configure(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        session_lock_surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _serial: u32,
    ) {
        for entry in self.ctx.lock_surfaces.values_mut() {
            if entry.surface.wl_surface() == session_lock_surface.wl_surface() {
                entry.width = configure.new_size.0.max(1);
                entry.height = configure.new_size.1.max(1);
                entry.configured = true;
                entry.dirty = true;
            }
        }
    }
}

impl SeatHandler for HostState {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _conn: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            if let Ok(kbd) = self.seat_state.get_keyboard_with_repeat(
                qh,
                &seat,
                None,
                self.loop_handle.clone(),
                Box::new(|state, _wl_kbd, event| {
                    state.handle_key_event(event);
                }),
            ) {
                self.keyboard = Some(kbd);
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(ptr) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(ptr);
            }
        }
    }

    fn remove_capability(
        &mut self,
        _conn: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kbd) = self.keyboard.take() {
                kbd.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(ptr) = self.pointer.take() {
                ptr.release();
            }
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for HostState {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.focused_surface = self.ctx.lookup_surface_key(surface);
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if self.ctx.lookup_surface_key(surface) == self.focused_surface {
            self.focused_surface = None;
        }
    }

    fn press_key(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.handle_key_event(event);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _serial: u32,
        modifiers: Modifiers,
        _layout: u32,
    ) {
        self.modifiers = modifiers;
        self.app
            .on_event(&mut self.ctx, RuntimeEvent::ModifiersChanged { modifiers });
    }
}

impl PointerHandler for HostState {
    #[allow(clippy::cast_possible_truncation)]
    fn pointer_frame(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        _pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let Some(key) = self.ctx.lookup_surface_key(&event.surface) else {
                continue;
            };
            let px = event.position.0 as f32;
            let py = event.position.1 as f32;

            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    self.app.on_event(
                        &mut self.ctx,
                        RuntimeEvent::PointerMove {
                            surface: key,
                            x: px,
                            y: py,
                        },
                    );
                }
                PointerEventKind::Leave { .. } => {
                    self.app
                        .on_event(&mut self.ctx, RuntimeEvent::PointerLeave { surface: key });
                }
                PointerEventKind::Press { button, .. } => {
                    let action = self.ctx.lookup_hit_action(&key, px, py);
                    self.app.on_event(
                        &mut self.ctx,
                        RuntimeEvent::Click {
                            surface: key,
                            x: px,
                            y: py,
                            button,
                            action,
                        },
                    );
                }
                PointerEventKind::Release { .. } => {}
                PointerEventKind::Axis { vertical, .. } => {
                    let delta = if vertical.discrete != 0 {
                        f64::from(vertical.discrete)
                    } else {
                        vertical.absolute
                    };
                    if delta.abs() > 0.01 {
                        self.app.on_event(
                            &mut self.ctx,
                            RuntimeEvent::Scroll {
                                surface: key,
                                delta_y: delta,
                            },
                        );
                    }
                }
            }
        }
    }
}

impl ShmHandler for HostState {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.ctx.shm
    }
}

impl ProvidesRegistryState for HostState {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(HostState);
delegate_output!(HostState);
delegate_shm!(HostState);
delegate_seat!(HostState);
delegate_keyboard!(HostState);
delegate_pointer!(HostState);
delegate_layer!(HostState);
delegate_xdg_shell!(HostState);
delegate_xdg_window!(HostState);
delegate_session_lock!(HostState);
delegate_registry!(HostState);
