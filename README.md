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
  <img src="https://img.shields.io/badge/rust-pure%20rust-DFC180?style=flat&labelColor=0C1018" alt="Pure Rust">
  <img src="https://img.shields.io/badge/compositor-Niri-5D8CC2?style=flat&labelColor=0C1018" alt="Niri Wayland">
</p>

<p align="center">
  <strong>Loom Shell</strong> — <em>a calming presence</em>.<br>
  A fast, memory-safe Wayland desktop shell built in pure Rust for <a href="https://github.com/YaLTeR/niri">Niri</a>, featuring a crisp comic editorial aesthetic, its own declarative Rust runtime, and a modular plugin ecosystem.
</p>

---

## Philosophy

Loom Shell pairs **graphic-novel clarity** (*Ligne Claire* ink borders, tight corners, offset contact shadows, deliberate typography) with **engineering discipline**:

- **Pure Rust, Zero Qt Bloat**: Powered by `loom-qs`, a declarative Wayland shell runtime written from scratch on `smithay-client-toolkit`, `wgpu`/`vello`, `taffy`, `cosmic-text`, and a sandboxed Luau scripting layer.
- **Built to Not Leak**: Arena-backed UI trees, strict RAII Wayland & GPU surface lifetimes, hard-capped texture LRU budgets, isolated plugin heaps, and automated soak testing.
- **Calm, Physical Motion**: Critically damped spring curves and GPU shader transitions (`ink-wash`, `page-wipe`, `diamond`, `melt`) synchronized to Wayland frame callbacks with zero idle wakeups.
- **Prebuilt & Verified Distribution**: Release artifacts are designed to be fetched prebuilt and verified by SHA-256 with atomic updates and instant rollback — no local compilation required for end users.

---

## Shell Families

Switch between four distinct shell families on the fly with **`Super + Shift + W`** (or `loom family cycle`) without restarting background services or dropping state:

| Family | Layout | Description |
| :--- | :--- | :--- |
| **Folio** *(default)* | Edge bar + attached panels | Vertical or horizontal bar on any edge with inked capsules, attached Control Center, workspace strip, and editorial sidebars. |
| **Weave** | Dynamic Island + dock | One calm island on any edge that expands smoothly into media, notifications, quick controls, or launcher, paired with a quiet auto-hiding dock. |
| **Plate** | Floating bar + spread | A floating bar on any edge paired with one unified multi-page spread dashboard for Overview, Media, Telemetry, Calendar, and Notes. |
| **Desk** | Taskbar + Start drawer | A grounded taskbar with a structured application drawer and slide-out utility panels. |

Every family combines orthogonally with four global styles: **Ligne Claire** *(default comic)*, **Nocturne Ink**, **Washi Paper**, and **Quiet Glass**.

### Core Surfaces

- **Visual Settings Studio** — Every option is illustrated by a live miniature preview of what it changes.
- **Desktop Canvas** — 16px snap-to-grid widget placement, sizing, stacking, and wallpaper busy-region avoidance.
- **Calm Lockscreen** — Native `ext-session-lock-v1` composition with editorial clock, live MPRIS media controls, PAM authentication, and GPU transitions.
- **Deep Niri Integration** — Live `niri msg --json event-stream` subscription, column-aware carousel window switcher, and automatic `loom.kdl` theme generation.

---

## Default Palette: Anastasya

Loom Shell ships with **Anastasya** (`palettes/anastasya.json`) as its signature palette — glacial pale blue, silver snow, deep winter slate, and imperial filigree gold, available in both dark (*Winter*) and light (*Snow*) modes.

| Role | Dark (*Winter*) | Light (*Snow*) |
| :--- | :--- | :--- |
| **Primary (Frost Blue)** | `#93C9F5` | `#2B659C` |
| **Secondary (Filigree Gold)** | `#DFC180` | `#9A7730` |
| **Tertiary (Winter Cobalt)** | `#5D8CC2` | `#476E9E` |
| **Background (Ink / Snow)** | `#0C1018` | `#F4F8FC` |
| **Surface** | `#121824` | `#EAF1F8` |
| **Outline** | `#4B6488` | `#384E6E` |

---

## Workspace Architecture

Loom Shell is organized as a clean Rust monorepo workspace whose crates map directly to its modular runtime components:

| Crate | Binary / Library | Responsibility |
| :--- | :--- | :--- |
| [`crates/loom-core`](crates/loom-core) | `loom_core` | Shared domain types, families, styles, IPC contracts, and memory budget invariants |
| [`crates/loom-qs`](crates/loom-qs) | `loom_qs` | Pure-Rust declarative Wayland layer-shell / session-lock UI runtime and GPU comic renderer |
| [`crates/loom-accel`](crates/loom-accel) | `loom_accel` | Background native daemon: Niri IPC, OKLCH color extraction, busy-region sampling, thumbnails, sensors, fuzzy search, MPRIS/FFT |
| [`crates/loom-cli`](crates/loom-cli) | `loom` | CLI control plane: IPC, `loom doctor`, `loom update`, `loom hub`, `loom family`, `loom theme`, completions |
| [`crates/loom-hub-schema`](crates/loom-hub-schema) | `loom_hub_schema` | Plugin manifest schema, capability declarations, and SHA-256 verification rules for Loom Hub |
| [`crates/loom-shell`](crates/loom-shell) | `loom-shell` | Main session coordinator bundling runtime, daemon orchestration, and default shell definitions |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md), and [`docs/ROADMAP.md`](docs/ROADMAP.md) for full technical documentation.

---

## Development Status

Loom Shell is in active early development (Milestone 0 — workspace foundation and core contracts).

### Building from Source

Requires Rust `1.82+`:

```bash
git clone https://github.com/DevJysh/loom-shell.git
cd loom-shell
cargo test --workspace
cargo run --bin loom -- doctor
```

---

## Inspiration

Loom Shell takes architectural inspiration from [iNiR](https://github.com/snowarch/iNiR) and the wider Niri & Wayland shell community.

## Contributing

Contributions, design feedback, and issue reports are welcome. Please review [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) before opening a pull request.

## License

Licensed under the [MIT License](LICENSE).
