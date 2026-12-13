# Loom Shell Roadmap

Development proceeds in focused vertical milestones so every component stays lean, fast, and leak-free.

## Milestones

- [x] **M0 — Workspace & Protocol Foundation**
  - Pure-Rust monorepo workspace (`loom-core`, `loom-qs`, `loom-accel`, `loom-launcher`, `loom-files`, `loom-cli`, `loom-hub-schema`, `loom-shell`)
  - TOML config loader, Anastasya palette engine, and Unix-socket IPC (`loom msg ...`)
  - `loom-accel` Niri `EventStream` client and automatic `loom.kdl` theme sync
- [x] **M1 — `loom-qs` Runtime & Segmented Comic Bar**
  - `smithay-client-toolkit` 0.19 Wayland layer-shell / XDG backend with multi-output and scale support
  - `tiny-skia` + `taffy` + `cosmic-text` procedural Ligne Claire renderer (ink borders, offset contact shadows, subtle paper grain, halftone dots, Snowflake crest)
  - Segmented comic top bar (configurable to any edge, auto-hide, smart auto-hide, optional dock), OSD, and `org.freedesktop.Notifications` daemon
  - 1,000x UI arena / layout / render and 500x LRU cache thrash soak tests (`crates/loom-shell/tests/soak_leak.rs`)
- [x] **M2 — `loom-launcher` (Rust Multi-Mode Launcher & `dmenu`)**
  - Multi-mode engine (`drun`, `run`, `window`, `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, `dmenu`)
  - Fuzzy search, frecency ranking, and integrated + standalone Wayland overlay
  - Control Center (`PipeWire`, MPRIS2, brightness, notifications), Wallpaper Selector, Session Menu, Polkit prompt, and Niri Column Carousel switcher
- [x] **M3 — `loom-files` (Native Wayland File Explorer)**
  - Tabbed and split-pane explorer with Grid / List / Miller Columns views
  - Archive browsing/extraction, Trash + Undo/Redo, side previews, `FreeDesktop` thumbnail reuse, and `--picker` dialog mode
- [x] **M4 — Desktop Canvas, Calm Lockscreen & Visual Settings Studio**
  - `16px` snap-to-grid Desktop Canvas with wallpaper busy-region calm-zone analysis and full-bleed wallpaper rendering
  - `ext-session-lock-v1` Lockscreen with `pam-client` auth, MPRIS controls, and `logind` `PrepareForSleep` auto-lock
  - Visual Settings Studio with live style previews and Global Style hot-switching (`LigneClaire`, `NocturneInk`, `WashiPaper`, `QuietGlass`)
  - Built-in `loom wallpaper craft` comic-edition image composer (`2560x1440` PNG editions with calm margins and clean crop presets)
- [x] **M5 — Luau Plugin Host, Templates & Hub Validation**
  - Sandboxed `mlua` Luau runtime with 2 ms per-frame execution limits and hot-reload watcher
  - OKLCH wallpaper color extraction and atomic template sync (`niri`, `gtk3/4`, `qt`, `ghostty`, `alacritty`, `btop`)
  - Hub manifest schema (`loom-hub-schema`) and `loom hub check` validator
- [ ] **M6 — Hardening & Distribution Packaging**
  - Standalone `xdg-desktop-portal` D-Bus service adapter wrapping `loom-files --picker`
  - Optional `wgpu` + `vello` hardware-accelerated backend path inside `loom-qs`
  - Arch/AUR `PKGBUILD`, Nix flake, and RPM/DEB packaging definitions
