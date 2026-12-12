# Loom Shell Roadmap

Development proceeds in focused vertical milestones so every component stays lean, fast, and leak-free from the start.

## Milestones

- [ ] **M0 — Workspace & Protocol Foundation**
  - Pure-Rust monorepo workspace (`loom-core`, `loom-qs`, `loom-accel`, `loom-launcher`, `loom-files`, `loom-cli`, `loom-hub-schema`, `loom-shell`)
  - TOML config loader, Anastasya palette engine, and Unix-socket IPC (`loom msg ...`)
  - `loom-accel` Niri `event-stream` client and automatic `loom.kdl` theme sync
- [ ] **M1 — `loom-qs` Runtime & Segmented Comic Bar**
  - `smithay-client-toolkit` Wayland layer-shell backend with multi-output & fractional scale support
  - `wgpu` + `vello` renderer with `comic_panel.wgsl` (`2px` ink borders, offset contact shadows, subtle paper grain)
  - `taffy` layout + `cosmic-text` typography
  - Daily-drivable segmented comic top bar (Left · Center dock · Right status capsules), OSD, and notifications
  - 1,000x popup open/close memory-leak soak test
- [ ] **M2 — `loom-launcher` (Rust Multi-Mode Launcher & `dmenu`)**
  - Full Rofi-class mode engine (`drun`, `run`, `window`, `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, `dmenu`)
  - Sub-5ms fuzzy search, frecent ranking, icon badges, preview pane, and comic editorial redesign
  - Control Center (PipeWire, MPRIS, NetworkManager, BlueZ), Wallpaper Selector, Session Menu, Polkit agent, and Screenshot tool
- [ ] **M3 — `loom-files` (Native GPU File Explorer & Portal)**
  - Single-process multi-window architecture with tabs, split view, and Grid / List / Miller columns layouts
  - Non-blocking background I/O, FreeDesktop thumbnail cache reuse, side preview panel, archive browsing, and undo/redo operations
  - Native `xdg-desktop-portal` Open/Save file picker synced with Loom Shell's live theme
- [ ] **M4 — Desktop Canvas, Calm Lockscreen & Visual Settings Studio**
  - `16px` snap-to-grid Desktop Canvas with wallpaper busy-region avoidance and GPU shader transitions
  - `ext-session-lock-v1` Lockscreen with PAM auth, MPRIS controls, and `logind` sleep inhibitor
  - Live-illustrated Settings Studio (*each option drawn as what it changes*) and Global Style hot-switching
- [ ] **M5 — Luau Plugin Host, Templates & Loom Hub**
  - Sandboxed `mlua` Luau runtime with per-plugin heap budgets and `< 20ms` hot-reload
  - OKLCH wallpaper color extraction and atomic template sync (`niri`, `gtk3/4`, `qt`, `ghostty`, `alacritty`, `btop`)
  - Loom Hub registry, `loom hub check` validator, capability prompts, and in-shell Hub browser
- [ ] **M6 — Hardening & Packaging**
  - Full soak-test suite (RSS, GPU texture budgets, Wayland surface counts)
  - Native Linux distribution packaging (Arch/AUR `PKGBUILD`, Nix flake, RPM/DEB specs) and polished documentation
