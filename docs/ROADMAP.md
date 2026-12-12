# Loom Shell Roadmap

Development proceeds in vertical milestones so Loom Shell becomes daily-drivable on Niri early while upholding strict performance and zero-leak invariants.

## Milestones

- [ ] **M0 — Workspace & Protocol Foundation**
  - Cargo workspace (`loom-core`, `loom-qs`, `loom-accel`, `loom-cli`, `loom-hub-schema`, `loom-shell`)
  - TOML config loader, Anastasya palette engine, and Unix-socket IPC protocol
  - `loom-accel` Niri `event-stream` client and automatic `loom.kdl` theme sync
- [ ] **M1 — `loom-qs` Core & Comic Bar (*Folio*)**
  - `smithay-client-toolkit` Wayland layer-shell backend with multi-output & fractional scale support
  - `wgpu` + `vello` renderer with `comic_panel.wgsl` (ink borders, offset shadows, paper grain)
  - `taffy` layout + `cosmic-text` typography (horizontal & vertical bars)
  - Daily-drivable **Folio** bar (workspaces, clock, capsules, telemetry, OSD, notifications)
  - 1,000x popup open/close memory-leak soak test
- [ ] **M2 — Luau Plugin Host & Essential Panels**
  - Sandboxed `mlua` Luau runtime with per-plugin memory caps and `< 20ms` hot-reload
  - Fuzzy Command Launcher, Control Center (PipeWire, MPRIS, NetworkManager, BlueZ), Polkit agent, and region Screenshot tool
- [ ] **M3 — Desktop Canvas & Calm Lockscreen**
  - 16px snap-to-grid Desktop Canvas with wallpaper busy-region avoidance and GPU shader transitions
  - `ext-session-lock-v1` Lockscreen with PAM auth, MPRIS media card, and `logind` sleep inhibitor
- [ ] **M4 — All 4 Families & Visual Settings Studio**
  - **Weave** (dynamic island + dock), **Plate** (floating bar + spread dashboard), and **Desk** (taskbar + Start)
  - `Super+Shift+W` hot-switching with flat memory verification
  - Live-illustrated Settings Studio and Welcome Wizard
- [ ] **M5 — Template Engine & Loom Hub**
  - OKLCH wallpaper color extraction and atomic template sync (`niri`, `gtk3/4`, `qt`, `ghostty`, `alacritty`, `btop`)
  - Loom Hub registry, `loom hub check` validator, capability prompts, and in-shell Hub browser
- [ ] **M6 — Prebuilt Distribution & Release**
  - Cross-arch (`x86_64`, `aarch64`) CI release pipeline with SHA-256 manifests
  - `loom update` atomic staging and automatic rollback
  - Documentation site and curated asset packs (`loom-walls`, `loom-ink`)
