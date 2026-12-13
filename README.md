<p align="center">
  <img src="assets/banner.svg" alt="Loom Shell — A calming presence" width="100%">
</p>

<p align="center">
  <a href="https://github.com/DevJysh/loom-shell/actions/workflows/ci.yml">
    <img src="https://github.com/DevJysh/loom-shell/actions/workflows/ci.yml/badge.svg" alt="CI">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-MIT-93C9F5?style=flat&labelColor=0C1018" alt="License: MIT">
  </a>
  <img src="https://img.shields.io/badge/rust-1.82%2B-DFC180?style=flat&labelColor=0C1018" alt="Rust 1.82+">
  <img src="https://img.shields.io/badge/wayland-Niri-5D8CC2?style=flat&labelColor=0C1018" alt="Niri Wayland">
</p>

<p align="center">
  A lean, pure-Rust desktop shell for <a href="https://github.com/YaLTeR/niri">Niri</a> with a comic editorial aesthetic, smooth frame-paced animations, and zero memory leaks.
</p>

<p align="center">
  <img src="assets/bar-preview.svg" alt="Loom Shell Top Bar" width="100%">
</p>

---

## Overview

- **Pure-Rust Wayland Runtime (`loom-qs`)** — Direct `smithay-client-toolkit`, `tiny-skia`, `taffy`, and `cosmic-text` stack with procedural Ligne Claire comic styling and sandboxed Luau plugins. No Qt, GTK, or Electron.
- **Segmented Comic Bar & Panels** — Inked capsule top bar (configurable to any edge), Control Center, Notifications, OSD, Visual Settings Studio, Desktop Canvas, Wallpaper Crafter, and `ext-session-lock-v1` Lockscreen.
- **Native App Launcher (`loom-launcher`)** — Rofi-class multi-mode launcher (`drun`, `run`, `window`, `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, `dmenu`) rebuilt in Rust to match Loom Shell.
- **Native File Explorer (`loom-files`)** — Fast pure-Rust Wayland file manager and picker with tabs, split view, Grid/List/Miller views, rich previews, archives, and undo/redo.
- **Zero-Leak Architecture** — Arena-backed UI trees, strict RAII Wayland surface teardown, bounded LRU texture caches, `unsafe_code = "deny"`, and idle-quiet frame pacing.

---

## Palette

Default theme: **Anastasya** ([`palettes/anastasya.json`](palettes/anastasya.json)) — glacial ice blue, silver snow, deep winter slate, and imperial filigree gold in both dark (*Winter*) and light (*Snow*) modes.

![](https://img.shields.io/badge/Primary-%2393C9F5-93C9F5?style=flat&labelColor=0C1018)
![](https://img.shields.io/badge/Secondary-%23DFC180-DFC180?style=flat&labelColor=0C1018)
![](https://img.shields.io/badge/Tertiary-%235D8CC2-5D8CC2?style=flat&labelColor=0C1018)
![](https://img.shields.io/badge/Background-%230C1018-0C1018?style=flat&labelColor=4B6488)
![](https://img.shields.io/badge/Surface-%23121824-121824?style=flat&labelColor=4B6488)
![](https://img.shields.io/badge/Outline-%234B6488-4B6488?style=flat&labelColor=0C1018)

---

## Default Keybinds

Drop [`config/defaults/keybinds.kdl`](config/defaults/keybinds.kdl) into `~/.config/niri/` and include it in `config.kdl`.

| Keybind | Action |
| :--- | :--- |
| `Mod + Space` | App Launcher (`loom-launcher`) |
| `Mod + E` | File Explorer (`loom-files`) |
| `Mod + S` / `Mod + Shift + S` | Control Center / Settings Studio |
| `Mod + Shift + Return` | Wallpaper Selector |
| `Mod + Alt + L` / `Mod + Shift + Q` | Lock Screen / Session Menu |
| `Mod + T` / `Mod + W` | Terminal (`ghostty`) / Browser (`librewolf`) |
| `XF86Audio*` / `XF86MonBrightness*` | Media, Volume & Brightness *(works when locked)* |

---

## Workspace

| Crate | Role |
| :--- | :--- |
| [`loom-core`](crates/loom-core) | Shared types, configuration contracts, and memory budgets |
| [`loom-qs`](crates/loom-qs) | Pure-Rust declarative Wayland UI runtime and vector comic renderer |
| [`loom-accel`](crates/loom-accel) | Niri IPC, telemetry, color extraction, search, wallpaper crafting, and media services |
| [`loom-launcher`](crates/loom-launcher) | Multi-mode pure-Rust launcher and `dmenu` replacement |
| [`loom-files`](crates/loom-files) | Native Wayland file explorer and file picker (`--picker`) |
| [`loom-cli`](crates/loom-cli) | `loom` CLI control plane and diagnostics |
| [`loom-hub-schema`](crates/loom-hub-schema) | Plugin manifest schema and capability validation |
| [`loom-shell`](crates/loom-shell) | Main session entrypoint |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md), and [`docs/ROADMAP.md`](docs/ROADMAP.md) for details.

---

## Build

Requires Rust `1.82+`:

```bash
git clone https://github.com/DevJysh/loom-shell.git
cd loom-shell
cargo build --workspace --release
./target/release/loom doctor
./target/release/loom run
```

---

## License

[MIT](LICENSE) · See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`SECURITY.md`](SECURITY.md).
