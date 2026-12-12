# Loom Shell Architecture

Loom Shell is a unified, native desktop shell suite written in pure Rust for Niri. Instead of stacking heavy general-purpose toolkits or maintaining a custom binary updater, every surface shares one lean Wayland + GPU runtime (`loom-qs`) and a single background services engine (`loom-accel`).

```mermaid
flowchart LR
    Niri["Niri Compositor\n(Wayland + IPC Socket)"] <-->|"zwlr_layer_shell / xdg-toplevel / session-lock"| QS["loom-qs\n(Pure-Rust GPU Runtime)"]
    Niri <-->|"event-stream JSON"| Accel["loom-accel\n(Services Engine)"]
    DBus["D-Bus / PipeWire / logind\n(MPRIS, Notify, Polkit, Portal)"] <--> Accel
    Accel <-->|"Typed State"| Shell["loom-shell\n(Bar · Panels · Canvas · Lock)"]
    QS --> Shell
    QS --> Launcher["loom-launcher\n(Multi-Mode & dmenu)"]
    QS --> Files["loom-files\n(Explorer & XDG Portal)"]
    CLI["loom-cli (`loom`)"] <-->|"Unix Socket IPC"| Shell
    Config["~/.config/loom/*.toml\n& Palettes"] --> Shell
    Config --> Launcher
    Config --> Files
```

## Compositor Separation

Loom Shell is strictly a desktop shell and companion utility suite — never a window manager. Niri owns tiling, scrolling columns, workspace policy, and input routing. Loom Shell hooks directly into standard Wayland protocols (`zwlr_layer_shell_v1`, `xdg_popup`, `ext-session-lock-v1`, `wp_fractional_scale_v1`, `zwlr_screencopy_manager_v1`) and Niri's native JSON IPC stream.

## Core Components

### 1. `loom-qs` — Pure-Rust Wayland UI Runtime

A lightweight declarative scene-graph runtime replacing Qt/GTK dependencies:

- **Wayland Backend**: `smithay-client-toolkit` with multi-output awareness and fractional scaling.
- **GPU Comic Renderer**: `wgpu` + `vello` vector rendering paired with custom WGSL shaders (`comic_panel.wgsl` for crisp `2px` ink borders, hard offset contact shadows, subtle paper grain, and halftone accents; `transition.wgsl` for wallpaper and lockscreen transitions).
- **Layout & Typography**: `taffy` (Flexbox & Grid) and `cosmic-text` (subpixel font shaping, Nerd Font fallback, and `tabular-nums` alignment).
- **Sandboxed Scripting**: Embedded Luau (`mlua`) for hot-reloadable widgets and Loom Hub extensions without bloating core Rust code.

### 2. `loom-accel` — Native Services Engine

Runs asynchronously off the UI thread so animations stay locked to monitor refresh rate:

- Persistent subscription to `niri msg --json event-stream`.
- Wallpaper OKLCH color extraction and busy-region complexity sampling.
- Bounded-LRU thumbnail, app icon, and album-art cache reusing FreeDesktop caches.
- Hardware telemetry (CPU, GPU, thermals, battery, network) without subprocess polling.
- Fuzzy application, window, and clipboard indexer.
- D-Bus & PipeWire integrations: MPRIS2, `org.freedesktop.Notifications`, NetworkManager, BlueZ, `logind`, Polkit agent, and audio volume/FFT spectrum.

### 3. `loom-launcher` — Rust Multi-Mode Launcher

A Rofi-class keyboard-first launcher redesigned in Loom Shell's comic editorial language:

- Modes: `drun`, `run`, `window` (Niri-aware), `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, and `dmenu` stdin/stdout piping.
- Sub-5ms fuzzy ranking with frecent weighting, tabbed mode navigation, and optional live preview pane.
- Works both integrated inside `loom-shell` (`loom msg panel-toggle launcher`) and standalone (`loom-launcher --dmenu`).

### 4. `loom-files` — Native Wayland File Explorer & Portal

A GPU-accelerated pure-Rust file manager designed for zero-stutter responsiveness:

- Single-process multi-window architecture with tabs and split-pane view.
- Grid, List, and Miller columns views with clickable breadcrumbs, instant filtering, and recursive search.
- Background async directory listing, sandboxed thumbnail decoding (reusing the FreeDesktop thumbnail cache), and undoable file operations (copy, move, symlink, batch rename, merge, Trash).
- Rich side preview panel (images, selectable text, PDFs, media), archive browsing/creation/extraction, and removable/LUKS/network drive integration.
- Native `xdg-desktop-portal` Open/Save file picker sharing Loom Shell's live theme hot-reload.

### 5. `loom-cli` (`loom`)

Low-latency Unix-socket IPC control plane:

- `loom msg panel-toggle <launcher|control-center|wallpaper|session>`
- `loom msg settings-toggle`
- `loom msg session lock`
- `loom msg volume-up|volume-down|volume-mute|mic-mute`
- `loom msg media play|stop|next|previous`
- `loom msg brightness-up|brightness-down`
- `loom style set <name>` / `loom theme apply <palette|wallpaper>`
- `loom hub search|install|remove|check`
- `loom doctor [--mem] [--wayland]`

## Zero-Leak Memory Invariants

Memory discipline is structural across the entire workspace:

1. **`unsafe_code = "deny"`** across workspace crates; low-level FFI stays strictly inside audited graphics/Wayland crates.
2. **Arena-Backed UI Trees**: Closing a popup, launcher, or reloading a plugin drops the entire UI node generation in O(1), preventing reference cycles.
3. **RAII Surface Ownership**: Every `LayerSurface`, `PopupSurface`, `ToplevelSurface`, and `LockSurface` destroys its Wayland protocol handles and GPU swapchain textures on `Drop`, including monitor hot-unplug and unlock events.
4. **Hard-Capped Caches**: All wallpaper, thumbnail, album-art, and glyph caches enforce explicit byte budgets with LRU eviction.
5. **Sandboxed Plugins**: Each Luau widget runs in an isolated state with an enforced heap budget (8 MiB default) and per-frame time cap.
6. **Automated Soak Testing**: CI validates repeated panel, launcher, file-window, wallpaper, and lock/unlock cycles for flat RSS and Wayland object counts.
