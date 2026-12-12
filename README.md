<p align="center">
  <img src="assets/banner.svg" alt="Loom Shell — A calming presence for Niri" width="100%">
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
  <strong>Loom Shell</strong> — <em>a calming presence</em>.<br>
  A fast, leak-free Wayland desktop shell written in pure Rust for <a href="https://github.com/YaLTeR/niri">Niri</a>, built around a tactile <strong>Ligne Claire</strong> comic aesthetic, its own declarative Rust runtime, and a curated plugin hub.
</p>

---

## Highlights

- **Pure-Rust Runtime (`loom-qs`)** — Declarative Wayland layer-shell, popup, and session-lock runtime built on `smithay-client-toolkit`, `wgpu`/`vello`, `taffy`, `cosmic-text`, and a sandboxed Luau scripting engine. No Qt or C++ runtime overhead.
- **Zero-Leak Discipline** — Arena-backed UI trees, strict RAII Wayland & GPU surface teardown, hard-capped texture LRU caches, per-plugin heap budgets, and automated soak testing.
- **Graphic-Novel Clarity** — Crisp `2px` ink borders, tight corners, offset contact shadows, subtle paper-grain & halftone shaders, and restrained editorial typography.
- **Calm, Frame-Paced Motion** — Critically damped spring physics and GPU transitions (`ink-wash`, `page-wipe`, `diamond`, `melt`) synchronized to Wayland frame callbacks with zero idle wakeups.
- **Prebuilt & Verified Distribution** — Release builds are fetched prebuilt and verified by SHA-256 with atomic staging and instant rollback — zero local compilation required for end users.

---

## Core Surfaces

| Surface | Description |
| :--- | :--- |
| **Edge Bar & Capsules** | Left, right, top, or bottom bar with inked capsules, workspace strip, audio visualizer, telemetry, notifications, and attached comic panels. |
| **Command Launcher & Control Center** | Sub-5ms fuzzy app/window/clipboard launcher and attached quick-settings panel for PipeWire, MPRIS, NetworkManager, BlueZ, and brightness. |
| **Visual Settings Studio** | Every configuration option is illustrated by a live miniature preview of what it changes, with instant hot-apply. |
| **Desktop Canvas** | Per-monitor `16px` snap-to-grid widget canvas with sizing, z-stacking, and wallpaper busy-region avoidance. |
| **Calm Lockscreen** | Native `ext-session-lock-v1` lockscreen with editorial clock, live MPRIS media controls, PAM authentication, and GPU transitions. |
| **Loom Hub** | Curated registry of themes, bar/desktop/lockscreen widgets, templates, layouts, and web apps with explicit capability manifests and SHA-256 verification. |
| **Native Niri Integration** | Persistent `niri msg --json event-stream` subscription, column-aware carousel window switcher, and automatic `loom.kdl` focus/border theme sync. |

Four global material styles apply cleanly across every surface: **Ligne Claire** *(default)*, **Nocturne Ink**, **Washi Paper**, and **Quiet Glass**.

---

## Default Palette — Anastasya

Loom Shell ships with **Anastasya** ([`palettes/anastasya.json`](palettes/anastasya.json)) as its signature theme — glacial pale blue, silver snow, deep winter slate, and imperial filigree gold, tuned for both dark (*Winter*) and light (*Snow*) sessions.

| Token | Dark (*Winter*) | Light (*Snow*) | Role |
| :--- | :--- | :--- | :--- |
| **Primary** | ![](https://img.shields.io/badge/%20-%2393C9F5-93C9F5?style=flat&labelColor=0C1018) `#93C9F5` | ![](https://img.shields.io/badge/%20-%232B659C-2B659C?style=flat&labelColor=F4F8FC) `#2B659C` | Active ink borders, focus rings, key indicators |
| **Secondary** | ![](https://img.shields.io/badge/%20-%23DFC180-DFC180?style=flat&labelColor=0C1018) `#DFC180` | ![](https://img.shields.io/badge/%20-%239A7730-9A7730?style=flat&labelColor=F4F8FC) `#9A7730` | Filigree rules, hover highlights, editorial accents |
| **Tertiary** | ![](https://img.shields.io/badge/%20-%235D8CC2-5D8CC2?style=flat&labelColor=0C1018) `#5D8CC2` | ![](https://img.shields.io/badge/%20-%23476E9E-476E9E?style=flat&labelColor=F4F8FC) `#476E9E` | Secondary accents, telemetry graphs |
| **Background** | ![](https://img.shields.io/badge/%20-%230C1018-0C1018?style=flat&labelColor=4B6488) `#0C1018` | ![](https://img.shields.io/badge/%20-%23F4F8FC-F4F8FC?style=flat&labelColor=384E6E) `#F4F8FC` | Base ink / snow canvas |
| **Surface** | ![](https://img.shields.io/badge/%20-%23121824-121824?style=flat&labelColor=4B6488) `#121824` | ![](https://img.shields.io/badge/%20-%23EAF1F8-EAF1F8?style=flat&labelColor=384E6E) `#EAF1F8` | Primary bars and panels |
| **Outline** | ![](https://img.shields.io/badge/%20-%234B6488-4B6488?style=flat&labelColor=0C1018) `#4B6488` | ![](https://img.shields.io/badge/%20-%23384E6E-384E6E?style=flat&labelColor=F4F8FC) `#384E6E` | Crisp comic panel strokes |

---

## Default Keybinds

Loom Shell ships with a drop-in Niri keybind configuration at [`config/defaults/keybinds.kdl`](config/defaults/keybinds.kdl). Include it directly in `~/.config/niri/config.kdl`:

```kdl
include "keybinds.kdl"
```

### Shell, Apps & Hardware

| Keybind | Action | Command |
| :--- | :--- | :--- |
| `Mod + Space` | App Launcher | `loom msg panel-toggle launcher` |
| `Mod + S` | Control Center | `loom msg panel-toggle control-center` |
| `Mod + Shift + S` | Settings Studio | `loom msg settings-toggle` |
| `Mod + Shift + Return` | Wallpaper Selector | `loom msg panel-toggle wallpaper` |
| `Mod + Alt + L` | Lock Screen | `loom msg session lock` |
| `Mod + Shift + Q` | Session Menu | `loom msg panel-toggle session` |
| `Mod + Shift + Escape` | Hotkey Overlay | `show-hotkey-overlay` |
| `Mod + T` / `Mod + W` / `Mod + E` | Terminal / Browser / Files | `ghostty` / `librewolf` / `nautilus` |
| `XF86Audio*` | Volume, Mic & MPRIS *(works when locked)* | `loom msg volume-*` / `loom msg media *` |
| `XF86MonBrightness*` | Display Brightness *(works when locked)* | `loom msg brightness-up` / `brightness-down` |

<details>
<summary><strong>Full Niri Window, Column, Workspace & Mode Keybinds</strong></summary>

| Category | Keybind | Action |
| :--- | :--- | :--- |
| **Focus** | `Mod + H / J / K / L` or `Arrow Keys` | Focus column left/right, window up/down |
| **Move** | `Mod + Ctrl + H / J / K / L` or `Arrows` | Move column left/right, window up/down |
| **Column Ends** | `Mod + Home / End` (`+ Ctrl` to move) | Jump or move to first / last column |
| **Monitors** | `Mod + Shift + Arrows` (`+ Ctrl` to move) | Focus or move column across monitors |
| **Consume / Expel** | `Mod + [` / `Mod + ]` · `Mod + ,` / `Mod + .` | Consume or expel windows in columns |
| **Sizing** | `Mod + R` / `Mod + Shift + R` · `Mod + -` / `Mod + =` | Preset widths & ±10% width (`+ Shift` for height) |
| **Workspaces** | `Mod + 1..9` (`+ Ctrl` to move) · `Mod + Tab` | Switch/move workspace or jump to previous |
| **Scroll** | `Mod + Wheel` (`+ Ctrl` / `+ Shift`) | Switch workspaces or columns by scroll |
| **Layout** | `Mod + C` / `Mod + Ctrl + C` · `Mod + Ctrl + F` | Center column(s) / expand to available width |
| **Modes** | `Mod + A` / `Mod + D` / `Mod + F` / `Mod + M` | Float / maximize column / fullscreen / maximize edges |
| **Tabs & Overview** | `Mod + Shift + W` · `Mod + O` · `Mod + Shift + V` | Tabbed column / Niri overview / float-tiling focus |
| **Capture & System** | `Print` · `Mod + Shift + P` · `Mod + Escape` · `Ctrl + Alt + Delete` | Screenshot / monitors off / inhibit escape / quit |

</details>

---

## Architecture & Workspace

Loom Shell is organized as a modular Rust workspace cleanly separating runtime rendering, background services, CLI control, and plugin validation:

| Crate | Artifact | Responsibility |
| :--- | :--- | :--- |
| [`crates/loom-core`](crates/loom-core) | `loom_core` | Shared domain types, bar/style contracts, IPC definitions, and memory budgets |
| [`crates/loom-qs`](crates/loom-qs) | `loom_qs` | Pure-Rust declarative Wayland layer-shell & session-lock runtime + GPU comic renderer |
| [`crates/loom-accel`](crates/loom-accel) | `loom_accel` | Background native daemon: Niri IPC, OKLCH color extraction, busy-region sampling, LRU thumbnails, sensors, fuzzy search, MPRIS/FFT |
| [`crates/loom-cli`](crates/loom-cli) | `loom` | CLI control plane: `loom msg`, `loom doctor`, `loom update`, `loom hub`, `loom theme`, completions |
| [`crates/loom-hub-schema`](crates/loom-hub-schema) | `loom_hub_schema` | Plugin manifest schema, capability declarations, and SHA-256 verification rules |
| [`crates/loom-shell`](crates/loom-shell) | `loom-shell` | Main session coordinator bundling runtime, daemon orchestration, and defaults |

Further documentation:
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — System design, zero-leak memory invariants, and prebuilt distribution pipeline
- [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md) — Ligne Claire grammar, Anastasya palette tokens, typography, and motion curves
- [`docs/ROADMAP.md`](docs/ROADMAP.md) — Phased implementation milestones (`M0` – `M6`)

---

## Quick Start

> Loom Shell is currently in active early development (**Milestone 0** — workspace foundation and core contracts).

Requires Rust `1.82+`:

```bash
git clone https://github.com/DevJysh/loom-shell.git
cd loom-shell
cargo test --workspace
cargo run --bin loom -- doctor
```

---

## Contributing & License

Contributions, bug reports, and design feedback are welcome. See [`CONTRIBUTING.md`](CONTRIBUTING.md), [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md), and [`SECURITY.md`](SECURITY.md).

Licensed under the [MIT License](LICENSE).
