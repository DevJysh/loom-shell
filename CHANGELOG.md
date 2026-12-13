# Changelog

All notable changes to Loom Shell are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Pure-Rust Wayland UI Runtime (`loom-qs`)**: `smithay-client-toolkit` 0.19 and `calloop` 0.13 layer-shell, XDG toplevel, and `ext-session-lock-v1` backend paired with a `slotmap` generational UI arena, `taffy` flexbox layout, `cosmic-text` text shaping, procedural Ligne Claire `tiny-skia` vector rendering (ink borders, contact shadows, halftone/paper-grain textures, 6-point Snowflake crest, wallpaper wipe transitions), and a sandboxed `mlua` Luau plugin host with a 2 ms frame execution budget.
- **Full Desktop Shell Daemon (`loom-shell`)**: Segmented comic bar (any edge, auto-hide and smart auto-hide, multi-monitor overrides, optional dock), Control Center (PipeWire, brightness, MPRIS2, notifications), Live-Illustrated Settings Studio (`Bar`, `StyleTheme`, `Desktop`, `Lockscreen`, `Plugins`), Wallpaper Browser with OKLCH palette extraction, `16px` snap-to-grid Desktop Canvas with busy-region avoidance, OSD, Session Menu, Column Carousel Window Switcher, Polkit dialog, `ext-session-lock-v1` Lockscreen (`pam-client` + `logind` `PrepareForSleep` auto-lock), Unix domain socket IPC server, and debounced `~/.config/loom` hot-reload watcher.
- **Background Services & Wallpaper Crafter (`loom-accel`)**: Niri IPC `EventStream` client, `org.freedesktop.Notifications` D-Bus server, `sysinfo` hardware/network/battery telemetry, clipboard/application/SSH/frecency indexing, inline expression evaluator, `FreeDesktop` disk/memory thumbnail cache, and `craft_comic_editions` (`loom wallpaper craft`) producing framed `2560x1440` Loom-Edition comic wallpapers without altering originals.
- **Multi-Mode Launcher (`loom-launcher`)**: Pure-Rust `drun`, `run`, `window`, `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, and stdin/stdout `dmenu` engine runnable standalone or integrated inside `loom-shell`.
- **Native File Explorer & Picker (`loom-files`)**: Tabbed, split-pane Wayland file manager with Grid, List, and Miller Columns layouts, ZIP/TAR archive inspection and extraction, Trash + Undo/Redo stack, `FreeDesktop` thumbnail caching, and `--picker` support.
- **CLI Control Plane (`loom-cli`)**: Full `loom` command (`run`, `msg`, `theme`, `style`, `bar edge`, `wallpaper craft`, `hub`, `doctor --mem --wayland --json`) matching default Niri bindings in `config/defaults/keybinds.kdl`.
- **Default **Anastasya** Palette & Brand Assets**: Dual-polarity theme (`palettes/anastasya.json`, *Winter* dark / *Snow* light), atomic template sync (`niri`, `gtk`, `qt`, `ghostty`, `alacritty`, `btop`), and 6-point crystalline Snowflake SVG brand artwork (`assets/icon.svg`, `assets/banner.svg`, `assets/bar-preview.svg`).
- **Verification & Leak Soak Suite**: Workspace CI workflow enforcing `#![deny(unsafe_code)]`, `rustfmt`, strict Clippy (`-D warnings`), `rustdoc`, unit tests, and 1,000-cycle memory/arena soak tests (`crates/loom-shell/tests/soak_leak.rs`).
