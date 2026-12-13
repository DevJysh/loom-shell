//! Atomic theme template renderer syncing active colors to Niri, terminals, GTK, and tools.

use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::palette::PaletteScheme;
use crate::ThemeMode;

/// External application template targets supported by Loom Shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TemplateTarget {
    /// Niri compositor colors (`~/.config/niri/loom.kdl`).
    Niri,
    /// Ghostty terminal theme (`~/.config/ghostty/themes/loom`).
    Ghostty,
    /// Alacritty TOML colors (`~/.config/alacritty/loom.toml`).
    Alacritty,
    /// Kitty terminal theme (`~/.config/kitty/loom.conf`).
    Kitty,
    /// btop resource monitor theme (`~/.config/btop/themes/loom.theme`).
    Btop,
    /// GTK 3 CSS overrides (`~/.config/gtk-3.0/loom.css`).
    Gtk3,
    /// GTK 4 CSS overrides (`~/.config/gtk-4.0/loom.css`).
    Gtk4,
    /// Qt palette hint (`~/.config/qt6ct/colors/loom.conf`).
    Qt,
}

impl TemplateTarget {
    /// Parses a template target name from `theme.toml`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "niri" => Some(Self::Niri),
            "ghostty" => Some(Self::Ghostty),
            "alacritty" => Some(Self::Alacritty),
            "kitty" => Some(Self::Kitty),
            "btop" => Some(Self::Btop),
            "gtk3" => Some(Self::Gtk3),
            "gtk4" => Some(Self::Gtk4),
            "qt" => Some(Self::Qt),
            _ => None,
        }
    }

    /// Parses a list of target strings, ignoring unknown identifiers.
    #[must_use]
    pub fn parse_list(names: &[String]) -> Vec<Self> {
        names.iter().filter_map(|n| Self::parse(n)).collect()
    }
}

/// Errors raised while rendering or writing template outputs.
#[derive(Debug, Error)]
pub enum TemplateError {
    /// Underlying filesystem error while writing or renaming template files.
    #[error("failed to write template `{path}`: {source}")]
    Io {
        /// Target template file path.
        path: PathBuf,
        /// OS I/O error.
        source: std::io::Error,
    },
}

/// Renders and atomically writes all requested templates relative to `config_root`
/// (usually `~/.config`). Returns the list of written paths.
///
/// # Errors
///
/// Returns [`TemplateError::Io`] if parent directory creation, temporary write, or atomic rename
/// fails.
pub fn sync_templates_in(
    config_root: &Path,
    scheme: &PaletteScheme,
    mode: ThemeMode,
    targets: &[TemplateTarget],
) -> Result<Vec<PathBuf>, TemplateError> {
    let mut written = Vec::with_capacity(targets.len());
    for &target in targets {
        let (rel_path, content) = match target {
            TemplateTarget::Niri => ("niri/loom.kdl", render_niri_kdl(scheme)),
            TemplateTarget::Ghostty => ("ghostty/themes/loom", render_ghostty(scheme)),
            TemplateTarget::Alacritty => ("alacritty/loom.toml", render_alacritty(scheme)),
            TemplateTarget::Kitty => ("kitty/loom.conf", render_kitty(scheme)),
            TemplateTarget::Btop => ("btop/themes/loom.theme", render_btop(scheme)),
            TemplateTarget::Gtk3 => ("gtk-3.0/loom.css", render_gtk_css(scheme, mode)),
            TemplateTarget::Gtk4 => ("gtk-4.0/loom.css", render_gtk_css(scheme, mode)),
            TemplateTarget::Qt => ("qt6ct/colors/loom.conf", render_qt_conf(scheme)),
        };
        let path = config_root.join(rel_path);
        write_atomic(&path, &content)?;
        written.push(path);
    }
    Ok(written)
}

/// Renders and atomically writes templates under the active user config directory (`~/.config`).
///
/// # Errors
///
/// Returns [`TemplateError::Io`] on write failure.
pub fn sync_templates(
    scheme: &PaletteScheme,
    mode: ThemeMode,
    targets: &[TemplateTarget],
) -> Result<Vec<PathBuf>, TemplateError> {
    let root = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    sync_templates_in(&root, scheme, mode, targets)
}

/// Renders `~/.config/niri/loom.kdl` matching Niri's layout and recent-windows schema.
#[must_use]
pub fn render_niri_kdl(s: &PaletteScheme) -> String {
    format!(
        "// Generated automatically by Loom Shell\n\
layout {{\n\
    focus-ring {{\n\
        active-color   \"{primary}\"\n\
        inactive-color \"{surface}\"\n\
        urgent-color   \"{error}\"\n\
    }}\n\n\
    border {{\n\
        active-color   \"{primary}\"\n\
        inactive-color \"{outline_variant}\"\n\
        urgent-color   \"{error}\"\n\
    }}\n\n\
    tab-indicator {{\n\
        active-color   \"{secondary}\"\n\
        inactive-color \"{surface_container}\"\n\
        urgent-color   \"{error}\"\n\
    }}\n\n\
    insert-hint {{\n\
        color \"{primary}80\"\n\
    }}\n\
}}\n\n\
recent-windows {{\n\
    highlight {{\n\
        active-color \"{primary}\"\n\
        urgent-color \"{error}\"\n\
    }}\n\
}}\n",
        primary = s.primary,
        secondary = s.secondary,
        surface = s.surface,
        surface_container = s.surface_container,
        outline_variant = s.outline_variant,
        error = s.error,
    )
}

fn render_ghostty(s: &PaletteScheme) -> String {
    let t = &s.terminal;
    format!(
        "# Generated automatically by Loom Shell\n\
background = {bg}\n\
foreground = {fg}\n\
cursor-color = {cursor}\n\
cursor-text = {cursor_text}\n\
selection-background = {sel_bg}\n\
selection-foreground = {sel_fg}\n\
palette = 0={n0}\n\
palette = 1={n1}\n\
palette = 2={n2}\n\
palette = 3={n3}\n\
palette = 4={n4}\n\
palette = 5={n5}\n\
palette = 6={n6}\n\
palette = 7={n7}\n\
palette = 8={b0}\n\
palette = 9={b1}\n\
palette = 10={b2}\n\
palette = 11={b3}\n\
palette = 12={b4}\n\
palette = 13={b5}\n\
palette = 14={b6}\n\
palette = 15={b7}\n",
        bg = t.background,
        fg = t.foreground,
        cursor = t.cursor,
        cursor_text = t.cursor_text,
        sel_bg = t.selection_bg,
        sel_fg = t.selection_fg,
        n0 = t.normal.black,
        n1 = t.normal.red,
        n2 = t.normal.green,
        n3 = t.normal.yellow,
        n4 = t.normal.blue,
        n5 = t.normal.magenta,
        n6 = t.normal.cyan,
        n7 = t.normal.white,
        b0 = t.bright.black,
        b1 = t.bright.red,
        b2 = t.bright.green,
        b3 = t.bright.yellow,
        b4 = t.bright.blue,
        b5 = t.bright.magenta,
        b6 = t.bright.cyan,
        b7 = t.bright.white,
    )
}

fn render_alacritty(s: &PaletteScheme) -> String {
    let t = &s.terminal;
    format!(
        "# Generated automatically by Loom Shell\n\
[colors.primary]\n\
background = \"{bg}\"\n\
foreground = \"{fg}\"\n\n\
[colors.cursor]\n\
text = \"{cursor_text}\"\n\
cursor = \"{cursor}\"\n\n\
[colors.selection]\n\
text = \"{sel_fg}\"\n\
background = \"{sel_bg}\"\n\n\
[colors.normal]\n\
black = \"{n0}\"\n\
red = \"{n1}\"\n\
green = \"{n2}\"\n\
yellow = \"{n3}\"\n\
blue = \"{n4}\"\n\
magenta = \"{n5}\"\n\
cyan = \"{n6}\"\n\
white = \"{n7}\"\n\n\
[colors.bright]\n\
black = \"{b0}\"\n\
red = \"{b1}\"\n\
green = \"{b2}\"\n\
yellow = \"{b3}\"\n\
blue = \"{b4}\"\n\
magenta = \"{b5}\"\n\
cyan = \"{b6}\"\n\
white = \"{b7}\"\n",
        bg = t.background,
        fg = t.foreground,
        cursor_text = t.cursor_text,
        cursor = t.cursor,
        sel_fg = t.selection_fg,
        sel_bg = t.selection_bg,
        n0 = t.normal.black,
        n1 = t.normal.red,
        n2 = t.normal.green,
        n3 = t.normal.yellow,
        n4 = t.normal.blue,
        n5 = t.normal.magenta,
        n6 = t.normal.cyan,
        n7 = t.normal.white,
        b0 = t.bright.black,
        b1 = t.bright.red,
        b2 = t.bright.green,
        b3 = t.bright.yellow,
        b4 = t.bright.blue,
        b5 = t.bright.magenta,
        b6 = t.bright.cyan,
        b7 = t.bright.white,
    )
}

fn render_kitty(s: &PaletteScheme) -> String {
    let t = &s.terminal;
    format!(
        "# Generated automatically by Loom Shell\n\
foreground {fg}\n\
background {bg}\n\
selection_foreground {sel_fg}\n\
selection_background {sel_bg}\n\
cursor {cursor}\n\
cursor_text_color {cursor_text}\n\
color0 {n0}\ncolor1 {n1}\ncolor2 {n2}\ncolor3 {n3}\n\
color4 {n4}\ncolor5 {n5}\ncolor6 {n6}\ncolor7 {n7}\n\
color8 {b0}\ncolor9 {b1}\ncolor10 {b2}\ncolor11 {b3}\n\
color12 {b4}\ncolor13 {b5}\ncolor14 {b6}\ncolor15 {b7}\n",
        fg = t.foreground,
        bg = t.background,
        sel_fg = t.selection_fg,
        sel_bg = t.selection_bg,
        cursor = t.cursor,
        cursor_text = t.cursor_text,
        n0 = t.normal.black,
        n1 = t.normal.red,
        n2 = t.normal.green,
        n3 = t.normal.yellow,
        n4 = t.normal.blue,
        n5 = t.normal.magenta,
        n6 = t.normal.cyan,
        n7 = t.normal.white,
        b0 = t.bright.black,
        b1 = t.bright.red,
        b2 = t.bright.green,
        b3 = t.bright.yellow,
        b4 = t.bright.blue,
        b5 = t.bright.magenta,
        b6 = t.bright.cyan,
        b7 = t.bright.white,
    )
}

fn render_btop(s: &PaletteScheme) -> String {
    format!(
        "# Generated automatically by Loom Shell\n\
theme[main_bg]=\"{bg}\"\n\
theme[main_fg]=\"{fg}\"\n\
theme[title]=\"{fg}\"\n\
theme[hi_fg]=\"{primary}\"\n\
theme[selected_bg]=\"{primary_container}\"\n\
theme[selected_fg]=\"{on_primary_container}\"\n\
theme[inactive_fg]=\"{muted}\"\n\
theme[proc_misc]=\"{secondary}\"\n\
theme[cpu_box]=\"{outline}\"\n\
theme[mem_box]=\"{outline}\"\n\
theme[net_box]=\"{outline}\"\n\
theme[proc_box]=\"{outline}\"\n\
theme[div_line]=\"{outline_variant}\"\n\
theme[cpu_start]=\"{primary}\"\n\
theme[cpu_mid]=\"{tertiary}\"\n\
theme[cpu_end]=\"{secondary}\"\n",
        bg = s.background,
        fg = s.on_surface,
        primary = s.primary,
        primary_container = s.primary_container,
        on_primary_container = s.on_primary_container,
        muted = s.on_surface_variant,
        secondary = s.secondary,
        tertiary = s.tertiary,
        outline = s.outline,
        outline_variant = s.outline_variant,
    )
}

fn render_gtk_css(s: &PaletteScheme, mode: ThemeMode) -> String {
    format!(
        "/* Generated automatically by Loom Shell ({mode}) */\n\
@define-color accent_bg_color {primary};\n\
@define-color accent_fg_color {on_primary};\n\
@define-color accent_color {primary};\n\
@define-color window_bg_color {bg};\n\
@define-color window_fg_color {on_bg};\n\
@define-color view_bg_color {surface};\n\
@define-color view_fg_color {on_surface};\n\
@define-color headerbar_bg_color {container};\n\
@define-color headerbar_fg_color {on_surface};\n\
@define-color card_bg_color {container};\n\
@define-color card_fg_color {on_surface};\n\
@define-color popover_bg_color {container_high};\n\
@define-color popover_fg_color {on_surface};\n",
        primary = s.primary,
        on_primary = s.on_primary,
        bg = s.background,
        on_bg = s.on_background,
        surface = s.surface,
        on_surface = s.on_surface,
        container = s.surface_container,
        container_high = s.surface_container_high,
    )
}

fn render_qt_conf(s: &PaletteScheme) -> String {
    format!(
        "[ColorScheme]\n\
active_colors={fg}, {surf}, {hi}, {low}, {outline}, {mid}, {fg}, {fg}, {fg}, {bg}, {bg}, {shadow}, {primary}, {on_primary}, {primary}, {secondary}, {container}, {fg}, {container}, {fg}\n",
        fg = s.on_surface,
        surf = s.surface,
        hi = s.surface_container_high,
        low = s.surface_container_low,
        outline = s.outline,
        mid = s.surface_variant,
        bg = s.background,
        shadow = s.shadow,
        primary = s.primary,
        on_primary = s.on_primary,
        secondary = s.secondary,
        container = s.surface_container,
    )
}

fn write_atomic(path: &Path, content: &str) -> Result<(), TemplateError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| TemplateError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let tmp = path.with_extension("loom.tmp");
    fs::write(&tmp, content).map_err(|source| TemplateError::Io {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| TemplateError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::{render_niri_kdl, sync_templates_in, TemplateTarget};
    use crate::palette::Palette;
    use crate::ThemeMode;

    #[test]
    fn renders_and_syncs_all_templates_atomically() {
        let palette = Palette::anastasya();
        let scheme = palette.scheme(ThemeMode::Dark);
        let kdl = render_niri_kdl(scheme);
        assert!(kdl.contains("active-color   \"#93C9F5\""));

        let temp_root =
            std::env::temp_dir().join(format!("loom-template-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_root);
        let written = sync_templates_in(
            &temp_root,
            scheme,
            ThemeMode::Dark,
            &[
                TemplateTarget::Niri,
                TemplateTarget::Ghostty,
                TemplateTarget::Alacritty,
                TemplateTarget::Gtk4,
                TemplateTarget::Btop,
            ],
        )
        .expect("template sync should succeed");

        assert_eq!(written.len(), 5);
        for path in &written {
            assert!(path.exists(), "expected template output at {path:?}");
        }
        let _ = std::fs::remove_dir_all(&temp_root);
    }
}
