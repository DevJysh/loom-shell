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
  A complete, lean Wayland desktop shell built in pure Rust for <a href="https://github.com/YaLTeR/niri">Niri</a> — uniting a segmented comic-style bar, a native Rust multi-mode launcher, a GPU-accelerated file explorer, and a custom zero-leak Wayland runtime.
</p>

<p align="center">
  <img src="assets/bar-preview.svg" alt="Loom Shell Segmented Comic Top Bar" width="100%">
</p>

---

## Why Loom Shell

Most Wayland setups stitch together half a dozen unrelated tools with mismatched themes, heavy toolkits, and subtle memory leaks. Loom Shell takes a single, disciplined approach:

- **One Native Stack, Zero Bloat** — Built directly on `smithay-client-toolkit`, `wgpu`/`vello`, `taffy`, and `cosmic-text`. No Qt, no GTK, no Electron, and no custom self-updater daemon.
- **Compositor-Respectful** — Niri owns window management and scrolling layouts; Loom Shell focuses strictly on presentation, controls, overlays, and daily desktop utilities.
- **Comic Editorial Craft (*Ligne Claire*)** — Crisp `2px` ink borders, tight corners, hard offset contact shadows, subtle paper-grain textures, and intentional typographic hierarchy.
- **Smooth, Frame-Paced Motion** — Critically damped spring physics synchronized to Wayland frame callbacks. When the shell is still, it renders **zero frames**.
- **Engineered Not to Leak** — Arena-backed UI trees, strict RAII Wayland/GPU surface cleanup, hard-capped texture LRU caches, `unsafe_code = "deny"`, and automated leak soak tests.

---

## Core Suite

### 1. Desktop Shell (`loom-shell` & `loom-qs`)

A unified, single-process Wayland shell with hot-reloadable configuration and sandboxed Luau extensibility (`Loom Hub`):

- **Segmented Comic Bar** — Default top bar organized into three inked capsule zones (Left: crest, active window, now playing, tray, updates · Center: running-app & workspace dock with bold active underline · Right: audio, network, battery, CPU, clock, night light, notifications). Configurable to `top`, `bottom`, `left`, or `right`.
- **Control Center, Notifications & OSD** — Attached quick-settings panel (PipeWire, MPRIS, NetworkManager, BlueZ, power profiles, brightness), Freedesktop notification center, and lockscreen-safe volume/brightness OSDs.
- **Visual Settings Studio** — Every setting is paired with a live miniature preview showing exactly what it changes.
- **Desktop Canvas & Calm Lockscreen** — `16px` snap-to-grid desktop widget canvas with wallpaper busy-region avoidance, plus a native `ext-session-lock-v1` lockscreen with PAM authentication, live MPRIS controls, and GPU shader transitions (`ink-wash`, `page-wipe`, `diamond`, `melt`).
- **Deep Niri Integration** — Persistent `niri msg --json event-stream` subscription, column-aware carousel window switcher, and automatic `loom.kdl` theme synchronization.

### 2. Multi-Mode Launcher (`loom-launcher`)

A Rofi-class application launcher rebuilt from scratch in pure Rust and redesigned from the ground up to match Loom Shell's comic aesthetic:

- **Full Mode Suite** — `drun` (XDG apps), `run` (`$PATH` executables), `window` (live Niri columns & workspaces), `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, and `dmenu` (scriptable stdin/stdout mode).
- **Keyboard-First & Instant** — Sub-5ms fuzzy matching, frecent ranking, tabbed mode switching, icon badges, preview pane, and spring-driven open/close transitions.
- **Standalone or Integrated** — Invoke directly from scripts (`loom-launcher --dmenu`) or toggle instantly through `loom msg panel-toggle launcher`.

### 3. Native File Explorer (`loom-files`)

A GPU-accelerated pure-Rust Wayland file explorer sharing Loom Shell's renderer and live theme engine:

- **Fast & Non-Blocking** — Single-process multi-window architecture with tabs and split view; directory scanning, file operations, and sandboxed thumbnail decoding run asynchronously off the UI thread while reusing the standard FreeDesktop thumbnail cache.
- **Flexible Views & Navigation** — Grid, List, and Miller columns layouts, clickable breadcrumbs, instant directory filtering, recursive search, and grouping.
- **Rich Previews & Archives** — Side preview panel for images, selectable text, PDFs, and media; browse, create, and extract archives (including password-protected formats) with drag-out support.
- **Everyday Power** — Undo/Redo for file operations, Trash support, batch rename, removable/LUKS/network mounts, and a native **`xdg-desktop-portal`** Open/Save file picker styled identically to the shell.

---

## Default Palette — Anastasya

Bundled in [`palettes/anastasya.json`](palettes/anastasya.json) with tuned dark (*Winter*) and light (*Snow*) modes — glacial pale blue, silver snow, deep winter slate, and imperial filigree gold.

| Role | Dark (*Winter*) | Light (*Snow*) | Usage |
| :--- | :--- | :--- | :--- |
| **Primary** | ![](https://img.shields.io/badge/%20-%2393C9F5-93C9F5?style=flat&labelColor=0C1018) `#93C9F5` | ![](https://img.shields.io/badge/%20-%232B659C-2B659C?style=flat&labelColor=F4F8FC) `#2B659C` | Active ink borders, focus rings, key indicators |
| **Secondary** | ![](https://img.shields.io/badge/%20-%23DFC180-DFC180?style=flat&labelColor=0C1018) `#DFC180` | ![](https://img.shields.io/badge/%20-%239A7730-9A7730?style=flat&labelColor=F4F8FC) `#9A7730` | Active dock underline, filigree rules, hover highlights |
| **Tertiary** | ![](https://img.shields.io/badge/%20-%235D8CC2-5D8CC2?style=flat&labelColor=0C1018) `#5D8CC2` | ![](https://img.shields.io/badge/%20-%23476E9E-476E9E?style=flat&labelColor=F4F8FC) `#476E9E` | Secondary accents, telemetry graphs |
| **Background** | ![](https://img.shields.io/badge/%20-%230C1018-0C1018?style=flat&labelColor=4B6488) `#0C1018` | ![](https://img.shields.io/badge/%20-%23F4F8FC-F4F8FC?style=flat&labelColor=384E6E) `#F4F8FC` | Base ink / porcelain snow canvas |
| **Surface** | ![](https://img.shields.io/badge/%20-%23121824-121824?style=flat&labelColor=4B6488) `#121824` | ![](https://img.shields.io/badge/%20-%23EAF1F8-EAF1F8?style=flat&labelColor=384E6E) `#EAF1F8` | Primary bars, panels, and explorer surfaces |
| **Outline** | ![](https://img.shields.io/badge/%20-%234B6488-4B6488?style=flat&labelColor=0C1018) `#4B6488` | ![](https://img.shields.io/badge/%20-%23384E6E-384E6E?style=flat&labelColor=F4F8FC) `#384E6E` | Crisp comic panel borders |

Four global material styles apply orthogonally across every surface: **Ligne Claire** *(default)*, **Nocturne Ink**, **Washi Paper**, and **Quiet Glass**.

---

## Default Keybinds

Drop [`config/defaults/keybinds.kdl`](config/defaults/keybinds.kdl) into `~/.config/niri/` and include it in `~/.config/niri/config.kdl`:

```kdl
include "keybinds.kdl"
```

| Keybind | Action | Target |
| :--- | :--- | :--- |
| `Mod + Space` | App Launcher | `loom msg panel-toggle launcher` |
| `Mod + E` | File Explorer | `loom-files` |
| `Mod + S` | Control Center | `loom msg panel-toggle control-center` |
| `Mod + Shift + S` | Settings Studio | `loom msg settings-toggle` |
| `Mod + Shift + Return` | Wallpaper Selector | `loom msg panel-toggle wallpaper` |
| `Mod + Alt + L` | Lock Screen | `loom msg session lock` |
| `Mod + Shift + Q` | Session Menu | `loom msg panel-toggle session` |
| `Mod + T` / `Mod + W` | Terminal / Browser | `ghostty` / `librewolf` |
| `XF86Audio*` | Volume, Mic & MPRIS *(lockscreen-safe)* | `loom msg volume-*` / `loom msg media *` |
| `XF86MonBrightness*` | Brightness *(lockscreen-safe)* | `loom msg brightness-up` / `brightness-down` |

<details>
<summary><strong>Full Niri Window, Column, Workspace & Mode Keybinds</strong></summary>

| Category | Keybind | Action |
| :--- | :--- | :--- |
| **Focus** | `Mod + H / J / K / L` or `Arrows` | Focus column left/right, window up/down |
| **Move** | `Mod + Ctrl + H / J / K / L` or `Arrows` | Move column left/right, window up/down |
| **Column Ends** | `Mod + Home / End` (`+ Ctrl` to move) | Focus or move to first / last column |
| **Monitors** | `Mod + Shift + Arrows` (`+ Ctrl` to move) | Focus or move column across monitors |
| **Consume / Expel** | `Mod + [` / `Mod + ]` · `Mod + ,` / `Mod + .` | Consume or expel windows in columns |
| **Sizing** | `Mod + R` / `Mod + Shift + R` · `Mod + -` / `Mod + =` | Preset column widths & ±10% (`+ Shift` height) |
| **Workspaces** | `Mod + 1..9` (`+ Ctrl` to move) · `Mod + Tab` | Switch/move workspace or return to previous |
| **Scroll** | `Mod + Wheel` (`+ Ctrl` / `+ Shift`) | Navigate workspaces or columns via wheel |
| **Layout** | `Mod + C` / `Mod + Ctrl + C` · `Mod + Ctrl + F` | Center column(s) / expand to available width |
| **Modes** | `Mod + A` / `Mod + D` / `Mod + F` / `Mod + M` | Float / maximize column / fullscreen / edges |
| **Tabs & Overview** | `Mod + Shift + W` · `Mod + O` · `Mod + Shift + V` | Tabbed column / Niri overview / float focus |
| **System** | `Print` · `Mod + Shift + P` · `Mod + Escape` · `Ctrl + Alt + Delete` | Screenshot / monitors off / inhibit escape / quit |

</details>

---

## Workspace Architecture

All components live in a single, cleanly partitioned Cargo workspace:

| Crate | Artifact | Responsibility |
| :--- | :--- | :--- |
| [`crates/loom-core`](crates/loom-core) | `loom_core` | Shared domain types, bar/style contracts, IPC definitions, and memory budgets |
| [`crates/loom-qs`](crates/loom-qs) | `loom_qs` | Pure-Rust declarative Wayland runtime (`sctk`, `wgpu`/`vello`, `taffy`, `cosmic-text`, Luau) |
| [`crates/loom-accel`](crates/loom-accel) | `loom_accel` | Background engine: Niri IPC, OKLCH color extraction, sensors, fuzzy index, MPRIS/PipeWire FFT |
| [`crates/loom-launcher`](crates/loom-launcher) | `loom-launcher` | Multi-mode pure-Rust launcher and `dmenu` replacement in Loom Shell's comic style |
| [`crates/loom-files`](crates/loom-files) | `loom-files` | GPU-accelerated pure-Rust Wayland file explorer and XDG Desktop Portal file picker |
| [`crates/loom-cli`](crates/loom-cli) | `loom` | CLI control plane (`loom msg`, `loom doctor`, `loom theme`, `loom hub`, completions) |
| [`crates/loom-hub-schema`](crates/loom-hub-schema) | `loom_hub_schema` | Plugin manifest schema, capability declarations, and package validation |
| [`crates/loom-shell`](crates/loom-shell) | `loom-shell` | Main session entrypoint integrating runtime, bar, panels, desktop canvas, and lockscreen |

Documentation:
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Runtime stack, component boundaries, and zero-leak engineering invariants
- [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md) — Ligne Claire grammar, top-bar capsule anatomy, Anastasya tokens, and motion curves
- [`docs/ROADMAP.md`](docs/ROADMAP.md) — Implementation milestones (`M0` – `M6`)

---

## Building from Source

> Loom Shell is in active early development (**Milestone 0** — workspace foundation and core contracts).

Requires Rust `1.82+`:

```bash
git clone https://github.com/DevJysh/loom-shell.git
cd loom-shell

# Run formatting, lints, and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Inspect session defaults
cargo run --bin loom -- doctor
```

---

## Contributing & License

Issues, design discussions, and pull requests are welcome. Please review [`CONTRIBUTING.md`](CONTRIBUTING.md), [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md), and [`SECURITY.md`](SECURITY.md).

Licensed under the [MIT License](LICENSE).
