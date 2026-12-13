//! `loom-launcher` — Pure-Rust multi-mode launcher and `dmenu` replacement for Loom Shell.
//!
//! Built from scratch in Rust to replace Rofi inside Loom Shell's Ligne Claire comic design
//! system: `drun`, `run`, `window`, `ssh`, `filebrowser`, `clipboard`, `calc`, `emoji`, and
//! `dmenu` stdin piping.

use std::fmt;
use std::path::PathBuf;
use std::process::Command;

use loom_accel::apps::{
    discover_desktop_entries, discover_path_executables, discover_ssh_hosts, emoji_catalog,
    DesktopEntry, FrecencyStore,
};
use loom_accel::calc;
use loom_accel::clipboard::ClipboardItem;
use loom_accel::niri::{focus_window_id_sync, NiriWindow};
use loom_core::fuzzy::fuzzy_match;
use loom_core::palette::{Color, PaletteScheme};
use loom_qs::arena::{Direction, Justify, NodeStyle, UiTree, VectorIcon, WidgetContent};

/// Built-in launcher interaction modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LauncherMode {
    /// Desktop application entries (`.desktop` files following XDG standards).
    #[default]
    Drun,
    /// Executables discovered in `$PATH`.
    Run,
    /// Live Niri windows across workspaces and columns.
    Window,
    /// SSH hosts parsed from `~/.ssh/config`.
    Ssh,
    /// Quick inline filesystem navigation.
    FileBrowser,
    /// Wayland clipboard history search.
    Clipboard,
    /// Live inline expression calculator.
    Calc,
    /// Unicode emoji and symbol picker.
    Emoji,
    /// Scriptable `dmenu`-compatible stdin/stdout selector.
    Dmenu,
}

impl LauncherMode {
    /// Parses a mode identifier from CLI flags or configuration.
    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "drun" | "apps" => Some(Self::Drun),
            "run" => Some(Self::Run),
            "window" | "win" | "windows" => Some(Self::Window),
            "ssh" => Some(Self::Ssh),
            "filebrowser" | "files" => Some(Self::FileBrowser),
            "clipboard" | "clip" => Some(Self::Clipboard),
            "calc" | "math" => Some(Self::Calc),
            "emoji" | "emo" => Some(Self::Emoji),
            "dmenu" => Some(Self::Dmenu),
            _ => None,
        }
    }

    /// Returns the canonical lowercase mode identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Drun => "drun",
            Self::Run => "run",
            Self::Window => "window",
            Self::Ssh => "ssh",
            Self::FileBrowser => "filebrowser",
            Self::Clipboard => "clipboard",
            Self::Calc => "calc",
            Self::Emoji => "emoji",
            Self::Dmenu => "dmenu",
        }
    }

    /// Short uppercase badge title for the launcher mode strip.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Drun => "APPS",
            Self::Run => "RUN",
            Self::Window => "WIN",
            Self::Ssh => "SSH",
            Self::FileBrowser => "FILES",
            Self::Clipboard => "CLIP",
            Self::Calc => "CALC",
            Self::Emoji => "EMOJI",
            Self::Dmenu => "DMENU",
        }
    }
}

impl fmt::Display for LauncherMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Configuration for a launcher invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherConfig {
    /// Initial active mode.
    pub mode: LauncherMode,
    /// Ordered tabs exposed in the launcher mode strip.
    pub enabled_modes: Vec<LauncherMode>,
    /// Show category icons alongside results.
    pub show_icons: bool,
    /// Custom prompt override (primarily for `--dmenu`).
    pub prompt: Option<String>,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            mode: LauncherMode::Drun,
            enabled_modes: vec![
                LauncherMode::Drun,
                LauncherMode::Window,
                LauncherMode::Run,
                LauncherMode::Clipboard,
                LauncherMode::Calc,
                LauncherMode::Emoji,
                LauncherMode::FileBrowser,
                LauncherMode::Ssh,
            ],
            show_icons: true,
            prompt: None,
        }
    }
}

/// Concrete payload executed when a launcher entry is activated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherAction {
    /// Spawn a parsed `.desktop` entry.
    Desktop(DesktopEntry),
    /// Execute a command binary directly.
    Command(String),
    /// Focus a live Niri window by ID.
    FocusWindow(u64),
    /// Open an SSH terminal session to a host alias.
    SshHost(String),
    /// Navigate into a directory or open a file in `loom-files`.
    OpenPath(PathBuf),
    /// Copy clipboard or emoji text to the Wayland clipboard.
    CopyText(String),
    /// Print selected `dmenu` line to stdout.
    DmenuOutput(String),
}

/// Single ranked result row displayed in the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherItem {
    /// Unique identifier for frecency tracking.
    pub id: String,
    /// Primary title text.
    pub title: String,
    /// Secondary description / path / workspace tag.
    pub subtitle: String,
    /// Badge icon rendered on the left.
    pub icon: VectorIcon,
    /// Ranking score.
    pub score: i32,
    /// Activation action.
    pub action: LauncherAction,
}

/// Full launcher state engine supporting live filtering, quick prefixes, and keyboard nav.
#[derive(Debug, Clone)]
pub struct LauncherEngine {
    /// Configuration options.
    pub config: LauncherConfig,
    /// Current raw query typed into the launcher input.
    pub query: String,
    /// Highlighted row index.
    pub selected: usize,
    /// Scroll offset into `results`.
    pub scroll_offset: usize,
    /// Current ranked items matching `query`.
    pub results: Vec<LauncherItem>,
    /// Cached desktop applications.
    pub desktop_apps: Vec<DesktopEntry>,
    /// Cached `$PATH` executables.
    pub executables: Vec<String>,
    /// Cached live Niri windows.
    pub windows: Vec<NiriWindow>,
    /// Cached SSH host aliases.
    pub ssh_hosts: Vec<String>,
    /// Cached clipboard snippets.
    pub clipboard: Vec<ClipboardItem>,
    /// Lines supplied to `--dmenu` stdin.
    pub dmenu_lines: Vec<String>,
    /// Active directory browsed by `FileBrowser` mode.
    pub file_dir: PathBuf,
    /// Persisted launch frequency ranking.
    pub frecency: FrecencyStore,
}

impl LauncherEngine {
    /// Creates a launcher engine hydrated with local apps, binaries, and SSH hosts.
    #[must_use]
    pub fn new(config: LauncherConfig) -> Self {
        let mut engine = Self {
            config,
            query: String::new(),
            selected: 0,
            scroll_offset: 0,
            results: Vec::new(),
            desktop_apps: discover_desktop_entries(),
            executables: discover_path_executables(),
            windows: Vec::new(),
            ssh_hosts: discover_ssh_hosts(),
            clipboard: Vec::new(),
            dmenu_lines: Vec::new(),
            file_dir: dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")),
            frecency: FrecencyStore::load(),
        };
        engine.recompute();
        engine
    }

    /// Creates a lightweight engine with explicit pre-seeded items (useful for tests or shell
    /// snapshots without re-scanning disk).
    #[must_use]
    pub fn from_sources(
        config: LauncherConfig,
        desktop_apps: Vec<DesktopEntry>,
        executables: Vec<String>,
        windows: Vec<NiriWindow>,
        ssh_hosts: Vec<String>,
        clipboard: Vec<ClipboardItem>,
        frecency: FrecencyStore,
    ) -> Self {
        let mut engine = Self {
            config,
            query: String::new(),
            selected: 0,
            scroll_offset: 0,
            results: Vec::new(),
            desktop_apps,
            executables,
            windows,
            ssh_hosts,
            clipboard,
            dmenu_lines: Vec::new(),
            file_dir: PathBuf::from("."),
            frecency,
        };
        engine.recompute();
        engine
    }

    /// Resolves the effective mode and trimmed filter query, recognizing quick prefixes such as
    /// `/calc 2+2`, `/emo frost`, `/win term`, `/run htop`, `/ssh prod`, `/clip `, `/files `.
    #[must_use]
    pub fn effective_mode_and_query(&self) -> (LauncherMode, &str) {
        if self.config.mode == LauncherMode::Dmenu {
            return (LauncherMode::Dmenu, self.query.trim());
        }
        let q = self.query.trim_start();
        let prefixes: &[(&str, LauncherMode)] = &[
            ("/calc ", LauncherMode::Calc),
            ("= ", LauncherMode::Calc),
            ("/emo ", LauncherMode::Emoji),
            ("/win ", LauncherMode::Window),
            ("/run ", LauncherMode::Run),
            ("/ssh ", LauncherMode::Ssh),
            ("/clip ", LauncherMode::Clipboard),
            ("/files ", LauncherMode::FileBrowser),
        ];
        for &(prefix, mode) in prefixes {
            if let Some(rest) = q.strip_prefix(prefix) {
                return (mode, rest.trim());
            }
        }
        (self.config.mode, self.query.trim())
    }

    /// Appends UTF-8 input to the search query and refreshes ranked items.
    pub fn push_input(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
        self.scroll_offset = 0;
        self.recompute();
    }

    /// Deletes the last Unicode scalar from the search query.
    pub fn pop_char(&mut self) {
        if self.query.pop().is_some() {
            self.selected = 0;
            self.scroll_offset = 0;
            self.recompute();
        }
    }

    /// Clears query text and resets selection.
    pub fn reset_query(&mut self) {
        self.query.clear();
        self.selected = 0;
        self.scroll_offset = 0;
        self.recompute();
    }

    /// Cycles to the next or previous enabled mode tab.
    pub fn cycle_mode(&mut self, forward: bool) {
        if self.config.mode == LauncherMode::Dmenu || self.config.enabled_modes.is_empty() {
            return;
        }
        let len = self.config.enabled_modes.len();
        let idx = self
            .config
            .enabled_modes
            .iter()
            .position(|&m| m == self.config.mode)
            .unwrap_or(0);
        let next = if forward {
            (idx + 1) % len
        } else {
            (idx + len - 1) % len
        };
        self.config.mode = self.config.enabled_modes[next];
        self.selected = 0;
        self.scroll_offset = 0;
        self.recompute();
    }

    /// Switches directly to `mode`.
    pub fn set_mode(&mut self, mode: LauncherMode) {
        self.config.mode = mode;
        self.selected = 0;
        self.scroll_offset = 0;
        self.recompute();
    }

    /// Moves keyboard selection up or down with wrap-free clamping.
    pub fn move_selection(&mut self, delta: isize) {
        if self.results.is_empty() {
            self.selected = 0;
            return;
        }
        let max_idx = self.results.len() - 1;
        #[allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
        let next = (self.selected as isize + delta).clamp(0, max_idx as isize) as usize;
        self.selected = next;
        let visible_rows = 7_usize;
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible_rows {
            self.scroll_offset = self.selected + 1 - visible_rows;
        }
    }

    /// Rebuilds `self.results` using the active mode and fuzzy query.
    pub fn recompute(&mut self) {
        let (mode, q) = self.effective_mode_and_query();
        let query = q.to_owned();
        let mut items = Vec::new();

        match mode {
            LauncherMode::Drun => {
                for app in &self.desktop_apps {
                    let match_score = if query.is_empty() {
                        0
                    } else if let Some(m) = fuzzy_match(&query, &app.name) {
                        m.score + 20
                    } else if let Some(m) = fuzzy_match(&query, &app.generic_name) {
                        m.score
                    } else {
                        continue;
                    };
                    let score = match_score + self.frecency.bonus(&app.id);
                    items.push(LauncherItem {
                        id: app.id.clone(),
                        title: app.name.clone(),
                        subtitle: if app.generic_name.is_empty() {
                            app.exec.clone()
                        } else {
                            app.generic_name.clone()
                        },
                        icon: icon_for_app(&app.id, app.terminal),
                        score,
                        action: LauncherAction::Desktop(app.clone()),
                    });
                }
                // Include inline calculator hint when query looks mathematical.
                if let Some(res) = calc::evaluate(&query) {
                    items.insert(
                        0,
                        LauncherItem {
                            id: format!("calc:{query}"),
                            title: format!("= {}", res.formatted),
                            subtitle: res.secondary.unwrap_or_else(|| "Copy result".to_owned()),
                            icon: VectorIcon::Sliders,
                            score: 10_000,
                            action: LauncherAction::CopyText(res.formatted),
                        },
                    );
                }
            }
            LauncherMode::Run => {
                for bin in &self.executables {
                    let score = if query.is_empty() {
                        self.frecency.bonus(bin)
                    } else if let Some(m) = fuzzy_match(&query, bin) {
                        m.score + self.frecency.bonus(bin)
                    } else {
                        continue;
                    };
                    items.push(LauncherItem {
                        id: format!("run:{bin}"),
                        title: bin.clone(),
                        subtitle: "Executable in $PATH".to_owned(),
                        icon: VectorIcon::Terminal,
                        score,
                        action: LauncherAction::Command(bin.clone()),
                    });
                }
            }
            LauncherMode::Window => {
                for win in &self.windows {
                    let title = win.title.clone().unwrap_or_else(|| "Window".to_owned());
                    let app_id = win.app_id.clone().unwrap_or_default();
                    let score = if query.is_empty() {
                        i32::from(win.is_focused) * 100
                    } else if let Some(m) = fuzzy_match(&query, &title) {
                        m.score + 10
                    } else if let Some(m) = fuzzy_match(&query, &app_id) {
                        m.score
                    } else {
                        continue;
                    };
                    let pos = win
                        .layout
                        .pos_in_scrolling_layout
                        .map_or_else(String::new, |(c, r)| format!("Col {c} · Row {r}"));
                    items.push(LauncherItem {
                        id: format!("win:{}", win.id),
                        title,
                        subtitle: if pos.is_empty() {
                            app_id
                        } else {
                            format!("{app_id}  ·  {pos}")
                        },
                        icon: VectorIcon::Window,
                        score,
                        action: LauncherAction::FocusWindow(win.id),
                    });
                }
            }
            LauncherMode::Ssh => {
                for host in &self.ssh_hosts {
                    let score = if query.is_empty() {
                        self.frecency.bonus(host)
                    } else if let Some(m) = fuzzy_match(&query, host) {
                        m.score
                    } else {
                        continue;
                    };
                    items.push(LauncherItem {
                        id: format!("ssh:{host}"),
                        title: host.clone(),
                        subtitle: format!("ssh {host}"),
                        icon: VectorIcon::Terminal,
                        score,
                        action: LauncherAction::SshHost(host.clone()),
                    });
                }
            }
            LauncherMode::Clipboard => {
                for (i, clip) in self.clipboard.iter().enumerate() {
                    let score = if query.is_empty() {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                        {
                            500 - (i as i32)
                        }
                    } else if let Some(m) = fuzzy_match(&query, &clip.text) {
                        m.score
                    } else {
                        continue;
                    };
                    items.push(LauncherItem {
                        id: format!("clip:{i}"),
                        title: clip.preview.clone(),
                        subtitle: format!("{} chars  ·  Copy to clipboard", clip.text.len()),
                        icon: VectorIcon::Copy,
                        score,
                        action: LauncherAction::CopyText(clip.text.clone()),
                    });
                }
            }
            LauncherMode::Calc => {
                if let Some(res) = calc::evaluate(&query) {
                    items.push(LauncherItem {
                        id: format!("calc:{query}"),
                        title: res.formatted.clone(),
                        subtitle: res
                            .secondary
                            .unwrap_or_else(|| "Enter copies result".to_owned()),
                        icon: VectorIcon::Sliders,
                        score: 1000,
                        action: LauncherAction::CopyText(res.formatted),
                    });
                } else {
                    items.push(LauncherItem {
                        id: "calc:hint".to_owned(),
                        title: "Type an expression or unit conversion".to_owned(),
                        subtitle: "Examples: sqrt(144) + 2^3   ·   100 c to f   ·   10 km to mi"
                            .to_owned(),
                        icon: VectorIcon::Sliders,
                        score: 0,
                        action: LauncherAction::CopyText(String::new()),
                    });
                }
            }
            LauncherMode::Emoji => {
                for entry in emoji_catalog() {
                    let score = if query.is_empty() {
                        0
                    } else if let Some(m) = fuzzy_match(&query, entry.name) {
                        m.score
                    } else {
                        continue;
                    };
                    items.push(LauncherItem {
                        id: format!("emo:{}", entry.glyph),
                        title: format!("{}  {}", entry.glyph, entry.name),
                        subtitle: "Copy glyph to clipboard".to_owned(),
                        icon: VectorIcon::Snowflake,
                        score,
                        action: LauncherAction::CopyText(entry.glyph.to_owned()),
                    });
                }
            }
            LauncherMode::FileBrowser => {
                if let Ok(entries) = std::fs::read_dir(&self.file_dir) {
                    for entry in entries.flatten().take(120) {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !query.is_empty() && fuzzy_match(&query, &name).is_none() {
                            continue;
                        }
                        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                        let score = if query.is_empty() {
                            i32::from(is_dir) * 10
                        } else {
                            fuzzy_match(&query, &name).map_or(0, |m| m.score)
                        };
                        items.push(LauncherItem {
                            id: format!("file:{name}"),
                            title: name,
                            subtitle: entry.path().display().to_string(),
                            icon: if is_dir {
                                VectorIcon::Folder
                            } else {
                                VectorIcon::File
                            },
                            score,
                            action: LauncherAction::OpenPath(entry.path()),
                        });
                    }
                }
            }
            LauncherMode::Dmenu => {
                for (i, line) in self.dmenu_lines.iter().enumerate() {
                    let score = if query.is_empty() {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                        {
                            10_000 - (i as i32)
                        }
                    } else if let Some(m) = fuzzy_match(&query, line) {
                        m.score
                    } else {
                        continue;
                    };
                    items.push(LauncherItem {
                        id: format!("dmenu:{i}"),
                        title: line.clone(),
                        subtitle: self
                            .config
                            .prompt
                            .clone()
                            .unwrap_or_else(|| "Select entry".to_owned()),
                        icon: VectorIcon::ChevronRight,
                        score,
                        action: LauncherAction::DmenuOutput(line.clone()),
                    });
                }
            }
        }

        items.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
        items.truncate(80);
        self.results = items;
        if self.selected >= self.results.len() {
            self.selected = 0;
        }
    }

    /// Activates the currently selected item (or explicit `idx`). Returns `Some(dmenu_text)`
    /// when in `Dmenu` mode so the caller can print to stdout and exit cleanly.
    pub fn activate(&mut self, idx: Option<usize>) -> Option<String> {
        let item = self.results.get(idx.unwrap_or(self.selected))?.clone();
        self.frecency.record(&item.id);
        match item.action {
            LauncherAction::Desktop(entry) => {
                entry.launch();
                None
            }
            LauncherAction::Command(bin) => {
                let _ = Command::new("sh").arg("-c").arg(bin).spawn();
                None
            }
            LauncherAction::FocusWindow(id) => {
                let _ = focus_window_id_sync(id);
                None
            }
            LauncherAction::SshHost(host) => {
                let _ = Command::new("ghostty").args(["-e", "ssh", &host]).spawn();
                None
            }
            LauncherAction::OpenPath(path) => {
                if path.is_dir() {
                    self.file_dir = path;
                    self.reset_query();
                    None
                } else {
                    let _ = Command::new("loom-files").arg(&path).spawn();
                    None
                }
            }
            LauncherAction::CopyText(text) => {
                if !text.is_empty() {
                    if let Ok(mut child) = Command::new("wl-copy")
                        .stdin(std::process::Stdio::piped())
                        .spawn()
                    {
                        if let Some(mut stdin) = child.stdin.take() {
                            use std::io::Write;
                            let _ = stdin.write_all(text.as_bytes());
                        }
                        let _ = child.wait();
                    }
                }
                None
            }
            LauncherAction::DmenuOutput(line) => Some(line),
        }
    }

    /// Renders the Ligne Claire comic launcher UI tree into `UiTree` at `(width, height)`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn build_ui_tree(
        &self,
        scheme: &PaletteScheme,
        width: u32,
        height: u32,
        reveal_progress: f32,
    ) -> UiTree {
        let mut tree = UiTree::new();
        let bg = scheme.color(&scheme.surface);
        let container = scheme.color(&scheme.surface_container);
        let container_hi = scheme.color(&scheme.surface_container_high);
        let border = scheme.color(&scheme.primary);
        let outline = scheme.color(&scheme.outline);
        let text_col = scheme.color(&scheme.on_surface);
        let muted = scheme.color(&scheme.on_surface_variant);
        let primary = scheme.color(&scheme.primary);
        let gold = scheme.color(&scheme.secondary);
        let shadow = scheme.color(&scheme.shadow);

        let w = (width as f32 - 8.0).max(320.0);
        let h = ((height as f32 - 8.0) * reveal_progress.clamp(0.45, 1.0)).max(240.0);

        let outer = tree.add_node(
            NodeStyle {
                width: Some(width as f32),
                height: Some(height as f32),
                padding_x: 4.0,
                padding_y: 4.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );

        let panel = tree.add_node(
            NodeStyle {
                width: Some(w),
                height: Some(h),
                direction: Direction::Column,
                padding_x: 14.0,
                padding_y: 12.0,
                gap: 10.0,
                bg: Some(bg),
                border: Some(border),
                border_width: 2.0,
                radius: 4.0,
                shadow: Some((4.0, 4.0, shadow)),
                paper_grain: 0.03,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(outer, panel);

        // 1. Header bar with Snowflake crest + Mode tabs.
        let header = tree.add_node(
            NodeStyle {
                width: Some(w - 28.0),
                height: Some(32.0),
                direction: Direction::Row,
                align_center: true,
                justify: Justify::SpaceBetween,
                gap: 8.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(panel, header);

        let brand_row = tree.add_node(
            NodeStyle {
                direction: Direction::Row,
                align_center: true,
                gap: 8.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let crest = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Icon {
                icon: VectorIcon::Snowflake,
                size: 22.0,
                color: primary,
            },
            None,
        );
        let (eff_mode, _) = self.effective_mode_and_query();
        let title = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Text {
                text: self
                    .config
                    .prompt
                    .clone()
                    .unwrap_or_else(|| format!("LOOM // {}", eff_mode.label())),
                size: 12.0,
                color: gold,
                bold: true,
                mono: true,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(brand_row, crest);
        tree.append_child(brand_row, title);
        tree.append_child(header, brand_row);

        let tabs_row = tree.add_node(
            NodeStyle {
                direction: Direction::Row,
                gap: 6.0,
                align_center: true,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        for &mode in self.config.enabled_modes.iter().take(6) {
            let active = mode == eff_mode;
            let tab = tree.add_node(
                NodeStyle {
                    padding_x: 8.0,
                    padding_y: 4.0,
                    bg: Some(if active { container_hi } else { container }),
                    border: Some(if active { primary } else { outline }),
                    border_width: 1.5,
                    radius: 3.0,
                    underline: active.then_some((2.5, gold)),
                    ..NodeStyle::default()
                },
                WidgetContent::Text {
                    text: mode.label().to_owned(),
                    size: 10.5,
                    color: if active { text_col } else { muted },
                    bold: active,
                    mono: true,
                    display: false,
                    align_center: true,
                },
                Some(format!("launcher:mode:{}", mode.as_str())),
            );
            tree.append_child(tabs_row, tab);
        }
        tree.append_child(header, tabs_row);

        // 2. Search Input Box.
        let search_box = tree.add_node(
            NodeStyle {
                width: Some(w - 28.0),
                height: Some(42.0),
                direction: Direction::Row,
                align_center: true,
                padding_x: 12.0,
                gap: 10.0,
                bg: Some(scheme.color(&scheme.surface_container_lowest)),
                border: Some(primary),
                border_width: 2.0,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let search_icon = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Icon {
                icon: VectorIcon::Search,
                size: 16.0,
                color: primary,
            },
            None,
        );
        let query_display = if self.query.is_empty() {
            "Search apps, windows, /calc, /emo, /clip, /run ...".to_owned()
        } else {
            format!("{}|", self.query)
        };
        let query_text = tree.add_node(
            NodeStyle {
                flex_grow: 1.0,
                ..NodeStyle::default()
            },
            WidgetContent::Text {
                text: query_display,
                size: 14.5,
                color: if self.query.is_empty() {
                    muted
                } else {
                    text_col
                },
                bold: !self.query.is_empty(),
                mono: false,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(search_box, search_icon);
        tree.append_child(search_box, query_text);
        tree.append_child(panel, search_box);

        // 3. Body split: Results List (left) + Preview Card (right).
        let body = tree.add_node(
            NodeStyle {
                width: Some(w - 28.0),
                flex_grow: 1.0,
                direction: Direction::Row,
                gap: 12.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(panel, body);

        let list_w = ((w - 40.0) * 0.62).max(220.0);
        let list_col = tree.add_node(
            NodeStyle {
                width: Some(list_w),
                direction: Direction::Column,
                gap: 6.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(body, list_col);

        if self.results.is_empty() {
            let empty = tree.add_node(
                NodeStyle {
                    padding_x: 12.0,
                    padding_y: 14.0,
                    bg: Some(container),
                    border: Some(outline),
                    border_width: 1.5,
                    radius: 3.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Text {
                    text: "No matching entries.".to_owned(),
                    size: 13.0,
                    color: muted,
                    bold: false,
                    mono: false,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(list_col, empty);
        } else {
            for (idx, item) in self
                .results
                .iter()
                .enumerate()
                .skip(self.scroll_offset)
                .take(7)
            {
                let is_sel = idx == self.selected;
                let row = tree.add_node(
                    NodeStyle {
                        width: Some(list_w),
                        height: Some(42.0),
                        direction: Direction::Row,
                        align_center: true,
                        padding_x: 10.0,
                        gap: 10.0,
                        bg: Some(if is_sel { container_hi } else { container }),
                        border: Some(if is_sel { gold } else { outline }),
                        border_width: if is_sel { 2.0 } else { 1.25 },
                        radius: 3.0,
                        underline: is_sel.then_some((2.5, primary)),
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    Some(format!("launcher:pick:{idx}")),
                );
                let icon = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: item.icon,
                        size: 18.0,
                        color: if is_sel { gold } else { primary },
                    },
                    None,
                );
                let text_col_node = tree.add_node(
                    NodeStyle {
                        direction: Direction::Column,
                        flex_grow: 1.0,
                        gap: 1.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                let t_node = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Text {
                        text: truncate_chars(&item.title, 34),
                        size: 13.0,
                        color: text_col,
                        bold: is_sel,
                        mono: false,
                        display: false,
                        align_center: false,
                    },
                    None,
                );
                let s_node = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Text {
                        text: truncate_chars(&item.subtitle, 42),
                        size: 10.5,
                        color: muted,
                        bold: false,
                        mono: false,
                        display: false,
                        align_center: false,
                    },
                    None,
                );
                tree.append_child(text_col_node, t_node);
                tree.append_child(text_col_node, s_node);
                tree.append_child(row, icon);
                tree.append_child(row, text_col_node);
                tree.append_child(list_col, row);
            }
        }

        // Right Detail / Preview Card.
        let preview_w = ((w - 40.0) - list_w).max(160.0);
        let preview = tree.add_node(
            NodeStyle {
                width: Some(preview_w),
                direction: Direction::Column,
                padding_x: 12.0,
                padding_y: 12.0,
                gap: 8.0,
                bg: Some(container),
                border: Some(outline),
                border_width: 1.5,
                radius: 3.0,
                halftone: 0.04,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        tree.append_child(body, preview);

        if let Some(sel) = self.results.get(self.selected) {
            let p_icon = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Icon {
                    icon: sel.icon,
                    size: 36.0,
                    color: gold,
                },
                None,
            );
            let p_title = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: truncate_chars(&sel.title, 28),
                    size: 15.0,
                    color: text_col,
                    bold: true,
                    mono: false,
                    display: false,
                    align_center: false,
                },
                None,
            );
            let p_sub = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: truncate_chars(&sel.subtitle, 80),
                    size: 11.5,
                    color: muted,
                    bold: false,
                    mono: true,
                    display: false,
                    align_center: false,
                },
                None,
            );
            let p_id = tree.add_node(
                NodeStyle::default(),
                WidgetContent::Text {
                    text: format!("ID: {}", sel.id),
                    size: 10.0,
                    color: Color::from_hex_or(&scheme.tertiary, primary),
                    bold: false,
                    mono: true,
                    display: false,
                    align_center: false,
                },
                None,
            );
            tree.append_child(preview, p_icon);
            tree.append_child(preview, p_title);
            tree.append_child(preview, p_sub);
            tree.append_child(preview, p_id);
        }

        // 4. Footer keyboard guide.
        let footer = tree.add_node(
            NodeStyle {
                width: Some(w - 28.0),
                direction: Direction::Row,
                justify: Justify::SpaceBetween,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let hint = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Text {
                text: "Enter: Launch   ·   Tab: Switch Mode   ·   Esc: Close".to_owned(),
                size: 10.5,
                color: muted,
                bold: false,
                mono: true,
                display: false,
                align_center: false,
            },
            None,
        );
        let count = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Text {
                text: format!("{} items", self.results.len()),
                size: 10.5,
                color: primary,
                bold: true,
                mono: true,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(footer, hint);
        tree.append_child(footer, count);
        tree.append_child(panel, footer);

        tree
    }
}

fn truncate_chars(s: &str, max_len: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_len).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

fn icon_for_app(id: &str, terminal: bool) -> VectorIcon {
    if terminal || id.contains("ghostty") || id.contains("alacritty") || id.contains("kitty") {
        return VectorIcon::Terminal;
    }
    if id.contains("librewolf") || id.contains("firefox") || id.contains("browser") {
        return VectorIcon::Browser;
    }
    if id.contains("files") || id.contains("nautilus") || id.contains("thunar") {
        return VectorIcon::Folder;
    }
    if id.contains("spotify") || id.contains("music") || id.contains("mpv") {
        return VectorIcon::Music;
    }
    VectorIcon::Window
}

#[cfg(test)]
mod tests {
    use super::{LauncherConfig, LauncherEngine, LauncherMode};
    use loom_accel::apps::{DesktopEntry, FrecencyStore};
    use loom_core::palette::Palette;
    use loom_core::ThemeMode;

    #[test]
    fn parses_all_modes_and_prefixes() {
        assert_eq!(LauncherMode::parse("drun"), Some(LauncherMode::Drun));
        assert_eq!(LauncherMode::parse("window"), Some(LauncherMode::Window));
        assert_eq!(LauncherMode::parse("dmenu"), Some(LauncherMode::Dmenu));
        assert_eq!(LauncherMode::parse("unknown"), None);

        let apps = vec![
            DesktopEntry {
                id: "ghostty".to_owned(),
                name: "Ghostty".to_owned(),
                generic_name: "Terminal Emulator".to_owned(),
                exec: "ghostty".to_owned(),
                icon: String::new(),
                categories: Vec::new(),
                keywords: Vec::new(),
                terminal: false,
            },
            DesktopEntry {
                id: "librewolf".to_owned(),
                name: "LibreWolf".to_owned(),
                generic_name: "Web Browser".to_owned(),
                exec: "librewolf".to_owned(),
                icon: String::new(),
                categories: Vec::new(),
                keywords: Vec::new(),
                terminal: false,
            },
        ];
        let mut engine = LauncherEngine::from_sources(
            LauncherConfig::default(),
            apps,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            FrecencyStore::default(),
        );
        engine.push_input("ghost");
        assert_eq!(engine.results[0].title, "Ghostty");

        engine.reset_query();
        engine.push_input("/calc sqrt(144) + 8");
        assert_eq!(engine.results[0].title, "20");

        let palette = Palette::anastasya();
        let tree = engine.build_ui_tree(palette.scheme(ThemeMode::Dark), 760, 440, 1.0);
        assert!(tree.node_count() > 5);
    }

    #[test]
    fn filters_dmenu_lines_cleanly() {
        let mut engine = LauncherEngine::from_sources(
            LauncherConfig {
                mode: LauncherMode::Dmenu,
                ..LauncherConfig::default()
            },
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            FrecencyStore::default(),
        );
        engine.dmenu_lines = vec![
            "alpha".to_owned(),
            "anastasya".to_owned(),
            "gamma".to_owned(),
        ];
        engine.push_input("anas");
        assert_eq!(engine.results.len(), 1);
        assert_eq!(engine.results[0].title, "anastasya");
    }
}
