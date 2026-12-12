# Loom Shell Architecture

Loom Shell is structured around strict separation of concerns between **rendering**, **background system services**, **CLI control**, and **third-party extensions**, all written in pure Rust.

```mermaid
flowchart LR
    Niri["Niri Compositor\n(Wayland + IPC Socket)"] <-->|"zwlr_layer_shell / session-lock"| QS["loom-qs\n(Pure-Rust Runtime)"]
    Niri <-->|"event-stream JSON"| Accel["loom-accel\n(Background Daemon)"]
    DBus["D-Bus / PipeWire / logind\n(MPRIS, Notify, Polkit, Audio)"] <--> Accel
    Accel <-->|"Typed Shared State"| QS
    CLI["loom-cli (`loom`)"] <-->|"Unix Socket IPC"| Accel
    CLI <-->|"Live UI Commands"| QS
    Hub["Loom Hub\n(SHA-256 Verified Packages)"] -.->|"Install / Check"| CLI
    Hub -.->|"Sandboxed Luau + Assets"| QS
    Config["~/.config/loom/*.toml\n& Palettes"] --> QS
    Config --> Accel
```

## Components

### 1. `loom-qs` — Pure-Rust Wayland UI Runtime

A custom declarative Wayland shell runtime designed to deliver hot-reloadable UI composition without heavy C++/Qt dependencies:

- **Wayland Backend**: `smithay-client-toolkit` supporting `zwlr_layer_shell_v1`, `xdg_popup`, `ext-session-lock-v1`, `wp_fractional_scale_v1`, and screencopy protocols. Multi-output aware by design.
- **GPU Comic Renderer**: `wgpu` + `vello` vector rendering paired with custom WGSL shaders (`comic_panel.wgsl` for crisp ink strokes, hard offset shadows, paper grain, and halftone dots; `transition.wgsl` for GPU wallpaper and lockscreen transitions).
- **Layout & Text**: `taffy` (Flexbox & Grid) and `cosmic-text` (subpixel font shaping, Nerd Font glyphs, and vertical bar typography).
- **Declarative Scripting**: Sandboxed Luau (`mlua`) exposing reactive UI primitives (`ui.panel`, `ui.row`, `ui.column`, `ui.capsule`, `ui.label`, `ui.image`, `ui.spring`, `ui.halftone`) with sub-20ms hot-reload.

### 2. `loom-accel` — Background Native Accelerator

Offloads I/O, IPC, and compute-heavy work from the rendering thread:

- Persistent subscription to `niri msg --json event-stream`.
- Wallpaper OKLCH / tonal color extraction and busy-region complexity sampling.
- Bounded-LRU thumbnail, app icon, and album-art cache.
- Hardware telemetry (CPU, GPU, thermals, battery, network) without subprocess polling.
- Fuzzy application, window, and clipboard indexer.
- D-Bus integrations: MPRIS2, `org.freedesktop.Notifications`, NetworkManager, BlueZ, `logind`, and Polkit agent.
- PipeWire audio volume control and FFT spectrum stream.

### 3. `loom-cli` (`loom`)

Low-latency control plane over Unix domain sockets:

- `loom msg panel-toggle <surface>` — Toggle launcher, control-center, wallpaper, or session panels.
- `loom msg settings-toggle` — Toggle the live Visual Settings Studio.
- `loom msg session lock` — Engage the native `ext-session-lock-v1` lockscreen.
- `loom msg volume-up|volume-down|volume-mute|mic-mute` — Audio controls (lockscreen-safe).
- `loom msg media play|stop|next|previous` — MPRIS playback controls.
- `loom msg brightness-up|brightness-down` — Display backlight controls.
- `loom style set <name>` — Switch visual style without restarting the shell.
- `loom theme apply <palette|wallpaper>` — Apply palette and sync templates atomically.
- `loom hub search|install|remove|update|check` — Manage and validate Loom Hub packages.
- `loom doctor [--mem] [--wayland]` — Audit compositor integration, memory usage, and active surfaces.
- `loom update [--check] [--rollback]` — Fetch SHA-256 verified prebuilt artifacts with atomic swap.

## Zero-Leak Memory Invariants

Memory stability is enforced structurally across all crates:

1. **`unsafe_code = "deny"`** at the workspace level for core logic, isolating platform FFI strictly to audited dependencies.
2. **Arena-Backed UI Trees**: Each Wayland surface owns a generational arena. Closing a panel, reloading a script, or switching styles frees the entire generation in O(1), preventing reference cycles.
3. **RAII Surface Ownership**: Every `LayerSurface`, `PopupSurface`, and `LockSurface` destroys its Wayland protocol handles and GPU swapchain textures on `Drop`, including on monitor unplug or session unlock.
4. **Hard-Capped Caches**: All wallpaper, thumbnail, album-art, and glyph caches enforce explicit byte budgets with LRU eviction.
5. **Plugin Sandboxing**: Each Hub plugin runs inside an isolated Luau state with an enforced memory limit (8 MiB default) and per-frame time budget.
6. **Soak-Test Verification**: CI validates repeated panel open/close, style switches, wallpaper transitions, and lock/unlock cycles for flat RSS and Wayland object counts.

## Distribution Model

End users install and update prebuilt, SHA-256 verified release bundles:

1. Release builds target `x86_64` and `aarch64` Linux with LTO and symbol stripping.
2. Each release publishes a signed manifest listing per-component SHA-256 digests.
3. `loom update` downloads changed artifacts to a staging directory, verifies every hash, swaps the active symlink atomically, and rolls back automatically if startup health checks fail.
4. User configuration (`~/.config/loom/`) and local plugins (`~/.config/loom/local-plugins/`) remain isolated from updates.
