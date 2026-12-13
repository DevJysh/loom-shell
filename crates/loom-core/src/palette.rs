//! Color representation, OKLCH conversion, bundled palettes, and dynamic wallpaper extraction.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const ANASTASYA_JSON: &str = include_str!("../../../palettes/anastasya.json");

/// Errors produced when loading or parsing a palette.
#[derive(Debug, Error)]
pub enum PaletteError {
    /// Failed to parse palette JSON.
    #[error("invalid palette JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// Failed to read palette file from disk.
    #[error("failed to read palette file `{path}`: {source}")]
    Io {
        /// File path that failed to load.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// Invalid hexadecimal color string.
    #[error("invalid hex color `{0}`")]
    InvalidHex(String),
}

/// 8-bit sRGB + Alpha color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// Red channel (`0..=255`).
    pub r: u8,
    /// Green channel (`0..=255`).
    pub g: u8,
    /// Blue channel (`0..=255`).
    pub b: u8,
    /// Alpha channel (`0..=255`).
    pub a: u8,
}

impl Color {
    /// Constructs an opaque color from RGB channels.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Constructs a color with explicit RGBA channels.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` hex notation.
    ///
    /// # Errors
    ///
    /// Returns [`PaletteError::InvalidHex`] if the string is not valid 6- or 8-digit hex.
    pub fn from_hex(input: &str) -> Result<Self, PaletteError> {
        let hex = input.trim().strip_prefix('#').unwrap_or(input.trim());
        let parse_pair = |slice: &str| {
            u8::from_str_radix(slice, 16).map_err(|_| PaletteError::InvalidHex(input.to_owned()))
        };

        match hex.len() {
            6 => Ok(Self {
                r: parse_pair(&hex[0..2])?,
                g: parse_pair(&hex[2..4])?,
                b: parse_pair(&hex[4..6])?,
                a: 255,
            }),
            8 => Ok(Self {
                r: parse_pair(&hex[0..2])?,
                g: parse_pair(&hex[2..4])?,
                b: parse_pair(&hex[4..6])?,
                a: parse_pair(&hex[6..8])?,
            }),
            _ => Err(PaletteError::InvalidHex(input.to_owned())),
        }
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA`, falling back to `fallback` if invalid.
    #[must_use]
    pub fn from_hex_or(input: &str, fallback: Self) -> Self {
        Self::from_hex(input).unwrap_or(fallback)
    }

    /// Formats the color as `#RRGGBB` when opaque or `#RRGGBBAA` when translucent.
    #[must_use]
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    /// Formats the color strictly as `#RRGGBB` without alpha.
    #[must_use]
    pub fn to_hex_rgb(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Returns a copy of this color with a replaced alpha byte.
    #[must_use]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// Returns a copy with alpha scaled by `factor` in `0.0..=1.0`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn with_opacity(self, factor: f32) -> Self {
        let scaled = (f32::from(self.a) * factor.clamp(0.0, 1.0)).round() as u8;
        Self { a: scaled, ..self }
    }

    /// Linearly blends `self` toward `other` by `t` (`0.0..=1.0`).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (f32::from(self.r) * inv + f32::from(other.r) * t).round() as u8,
            g: (f32::from(self.g) * inv + f32::from(other.g) * t).round() as u8,
            b: (f32::from(self.b) * inv + f32::from(other.b) * t).round() as u8,
            a: (f32::from(self.a) * inv + f32::from(other.a) * t).round() as u8,
        }
    }

    /// Converts this color to perceptual OKLCH `(lightness 0..1, chroma 0..0.4, hue_deg 0..360)`.
    #[must_use]
    pub fn to_oklch(self) -> (f32, f32, f32) {
        let r = srgb_to_linear(f32::from(self.r) / 255.0);
        let g = srgb_to_linear(f32::from(self.g) / 255.0);
        let b = srgb_to_linear(f32::from(self.b) / 255.0);

        let l = (0.412_221_46_f32 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5_f32 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46_f32 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();

        let ok_l = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
        let ok_a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let ok_b = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;

        let chroma = ok_a.hypot(ok_b);
        let hue = ok_b.atan2(ok_a).to_degrees().rem_euclid(360.0);
        (ok_l.clamp(0.0, 1.0), chroma, hue)
    }

    /// Converts perceptual OKLCH `(l 0..1, c 0..0.37, hue_deg)` back into gamut-clamped sRGB.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn from_oklch(l: f32, c: f32, hue_deg: f32) -> Self {
        let rad = hue_deg.to_radians();
        let ok_a = c * rad.cos();
        let ok_b = c * rad.sin();

        let l_ = l + 0.396_337_78 * ok_a + 0.215_803_76 * ok_b;
        let m_ = l - 0.105_561_346 * ok_a - 0.063_854_17 * ok_b;
        let s_ = l - 0.089_484_18 * ok_a - 1.291_485_5 * ok_b;

        let lc = l_ * l_ * l_;
        let mc = m_ * m_ * m_;
        let sc = s_ * s_ * s_;

        let r_lin = 4.076_741_7 * lc - 3.307_711_6 * mc + 0.230_969_94 * sc;
        let g_lin = -1.268_438 * lc + 2.609_757_4 * mc - 0.341_319_38 * sc;
        let b_lin = -0.004_196_086 * lc - 0.703_418_6 * mc + 1.707_614_7 * sc;

        Self {
            r: (linear_to_srgb(r_lin.clamp(0.0, 1.0)) * 255.0).round() as u8,
            g: (linear_to_srgb(g_lin.clamp(0.0, 1.0)) * 255.0).round() as u8,
            b: (linear_to_srgb(b_lin.clamp(0.0, 1.0)) * 255.0).round() as u8,
            a: 255,
        }
    }

    /// Computes relative WCAG luminance in `0.0..=1.0`.
    #[must_use]
    pub fn relative_luminance(self) -> f32 {
        let r = srgb_to_linear(f32::from(self.r) / 255.0);
        let g = srgb_to_linear(f32::from(self.g) / 255.0);
        let b = srgb_to_linear(f32::from(self.b) / 255.0);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Computes WCAG contrast ratio against `other` (`1.0..=21.0`).
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// 8-color ANSI terminal group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnsiColors {
    /// ANSI black.
    pub black: String,
    /// ANSI red.
    pub red: String,
    /// ANSI green.
    pub green: String,
    /// ANSI yellow.
    pub yellow: String,
    /// ANSI blue.
    pub blue: String,
    /// ANSI magenta.
    pub magenta: String,
    /// ANSI cyan.
    pub cyan: String,
    /// ANSI white.
    pub white: String,
}

/// Terminal palette synchronized with shell templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalColors {
    /// Default terminal text foreground.
    pub foreground: String,
    /// Default terminal canvas background.
    pub background: String,
    /// Selected text foreground.
    pub selection_fg: String,
    /// Selected text background.
    pub selection_bg: String,
    /// Text under cursor.
    pub cursor_text: String,
    /// Cursor fill color.
    pub cursor: String,
    /// Normal ANSI palette (`0..=7`).
    pub normal: AnsiColors,
    /// Bright ANSI palette (`8..=15`).
    pub bright: AnsiColors,
}

/// Complete set of semantic color roles for one polarity (dark or light).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteScheme {
    /// Primary brand/focus color.
    pub primary: String,
    /// Text/icon color placed over primary.
    pub on_primary: String,
    /// Soft primary container fill.
    pub primary_container: String,
    /// Text/icon color over primary container.
    pub on_primary_container: String,
    /// Secondary highlight / filigree color.
    pub secondary: String,
    /// Text/icon color over secondary.
    pub on_secondary: String,
    /// Secondary container fill.
    pub secondary_container: String,
    /// Text/icon color over secondary container.
    pub on_secondary_container: String,
    /// Tertiary supporting accent.
    pub tertiary: String,
    /// Text/icon color over tertiary.
    pub on_tertiary: String,
    /// Tertiary container fill.
    pub tertiary_container: String,
    /// Text/icon color over tertiary container.
    pub on_tertiary_container: String,
    /// Error/urgent indicator color.
    pub error: String,
    /// Text/icon color over error.
    pub on_error: String,
    /// Error container fill.
    pub error_container: String,
    /// Text/icon color over error container.
    pub on_error_container: String,
    /// Root background canvas color.
    pub background: String,
    /// Primary text over background.
    pub on_background: String,
    /// Primary panel/bar fill color.
    pub surface: String,
    /// Primary text over surface.
    pub on_surface: String,
    /// Muted variant surface fill.
    pub surface_variant: String,
    /// Muted text/secondary icons over surface.
    pub on_surface_variant: String,
    /// Deepest container shade.
    pub surface_container_lowest: String,
    /// Low container shade.
    pub surface_container_low: String,
    /// Default capsule/card fill.
    pub surface_container: String,
    /// Elevated card fill.
    pub surface_container_high: String,
    /// Highest elevation card fill.
    pub surface_container_highest: String,
    /// Crisp ink border stroke.
    pub outline: String,
    /// Subtle divider/secondary border stroke.
    pub outline_variant: String,
    /// Hover accent fill.
    pub hover: String,
    /// Text/icon color over hover fill.
    pub on_hover: String,
    /// Hard comic contact shadow color.
    pub shadow: String,
    /// Modal backdrop scrim color.
    pub scrim: String,
    /// Synchronized terminal ANSI palette.
    pub terminal: TerminalColors,
}

impl PaletteScheme {
    /// Resolves a semantic hex field into a parsed [`Color`] with safe fallback.
    #[must_use]
    pub fn color(&self, field: &str) -> Color {
        Color::from_hex_or(field, Color::rgb(238, 244, 250))
    }
}

/// Complete dual-polarity palette definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    /// Schema version.
    pub version: u32,
    /// Human-readable palette name.
    #[serde(alias = "base")]
    pub name: String,
    /// Short editorial summary.
    #[serde(default)]
    pub description: String,
    /// Dark polarity scheme.
    pub dark: PaletteScheme,
    /// Light polarity scheme.
    pub light: PaletteScheme,
}

impl Palette {
    /// Loads the bundled default **Anastasya** palette.
    #[must_use]
    #[allow(clippy::missing_panics_doc)]
    pub fn anastasya() -> Self {
        serde_json::from_str(ANASTASYA_JSON).expect("bundled Anastasya palette must be valid JSON")
    }

    /// Loads a palette JSON file from disk.
    ///
    /// # Errors
    ///
    /// Returns [`PaletteError`] on I/O failure or malformed JSON.
    pub fn from_file(path: &Path) -> Result<Self, PaletteError> {
        let raw = fs::read_to_string(path).map_err(|source| PaletteError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Searches user palette directories (`~/.config/loom/palettes` and `~/.config/noctalia/palettes`)
    /// before falling back to the bundled **Anastasya** palette.
    #[must_use]
    pub fn load_by_name(name: &str) -> Self {
        if name.eq_ignore_ascii_case("Anastasya") {
            return Self::anastasya();
        }

        if let Some(cfg_dir) = dirs::config_dir() {
            let candidates = [
                cfg_dir
                    .join("loom/palettes")
                    .join(format!("{}.json", name.to_ascii_lowercase())),
                cfg_dir.join("loom/palettes").join(format!("{name}.json")),
                cfg_dir
                    .join("noctalia/palettes")
                    .join(format!("{name}.json")),
            ];
            for path in candidates {
                if path.exists() {
                    if let Ok(palette) = Self::from_file(&path) {
                        return palette;
                    }
                }
            }
        }

        Self::anastasya()
    }

    /// Lists all discovered palette names including built-in **Anastasya**.
    #[must_use]
    pub fn discover_names() -> Vec<String> {
        let mut names = vec!["Anastasya".to_owned()];
        if let Some(cfg_dir) = dirs::config_dir() {
            for dir in [
                cfg_dir.join("loom/palettes"),
                cfg_dir.join("noctalia/palettes"),
            ] {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|e| e.to_str()) == Some("json") {
                            if let Ok(p) = Self::from_file(&path) {
                                if !names.iter().any(|n| n.eq_ignore_ascii_case(&p.name)) {
                                    names.push(p.name);
                                }
                            }
                        }
                    }
                }
            }
        }
        names
    }

    /// Returns the scheme matching the selected theme polarity.
    #[must_use]
    pub const fn scheme(&self, mode: crate::ThemeMode) -> &PaletteScheme {
        match mode {
            crate::ThemeMode::Dark => &self.dark,
            crate::ThemeMode::Light => &self.light,
        }
    }
}

/// Extracts a balanced dark & light comic palette from raw `RGB` (`3` bytes/pixel) image data
/// using perceptual OKLCH chroma-weighted hue scoring.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn extract_palette_from_rgb(pixels: &[u8], width: u32, height: u32) -> Palette {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let step = (pixel_count / 2048).max(1);

    // 24 hue bins (15 deg each) weighted by chroma and perceptual visibility.
    let mut hue_weights = [0.0_f32; 24];
    let mut hue_chroma = [0.0_f32; 24];

    for idx in (0..pixel_count).step_by(step) {
        let off = idx * 3;
        if off + 2 >= pixels.len() {
            break;
        }
        let color = Color::rgb(pixels[off], pixels[off + 1], pixels[off + 2]);
        let (l, c, h) = color.to_oklch();
        if c < 0.025 || !(0.12..=0.92).contains(&l) {
            continue;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bin = ((h / 15.0).floor() as usize).min(23);
        let weight = c * (1.0 - (l - 0.55).abs());
        hue_weights[bin] += weight;
        hue_chroma[bin] += c * weight;
    }

    let (best_bin, _) = hue_weights
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap_or((14, &0.0));

    let dominant_hue = if hue_weights[best_bin] > 0.0 {
        (best_bin as f32) * 15.0 + 7.5
    } else {
        // Default Anastasya ice-blue hue when image is monochrome.
        228.0
    };
    let secondary_hue = (dominant_hue + 48.0).rem_euclid(360.0);
    let tertiary_hue = (dominant_hue + 320.0).rem_euclid(360.0);
    let accent_chroma = if hue_weights[best_bin] > 0.0 {
        (hue_chroma[best_bin] / hue_weights[best_bin]).clamp(0.08, 0.16)
    } else {
        0.10
    };

    Palette {
        version: 1,
        name: "Dynamic Wallpaper".to_owned(),
        description: "OKLCH palette extracted automatically from the active wallpaper.".to_owned(),
        dark: build_scheme_from_hues(
            dominant_hue,
            secondary_hue,
            tertiary_hue,
            accent_chroma,
            true,
        ),
        light: build_scheme_from_hues(
            dominant_hue,
            secondary_hue,
            tertiary_hue,
            accent_chroma,
            false,
        ),
    }
}

fn build_scheme_from_hues(h1: f32, h2: f32, h3: f32, chroma: f32, dark: bool) -> PaletteScheme {
    if dark {
        let primary = Color::from_oklch(0.80, chroma, h1);
        let secondary = Color::from_oklch(0.82, chroma * 0.85, h2);
        let tertiary = Color::from_oklch(0.65, chroma * 0.9, h3);
        let bg = Color::from_oklch(0.16, 0.022, h1);
        let surf = Color::from_oklch(0.20, 0.026, h1);
        let on_surf = Color::from_oklch(0.95, 0.015, h1);

        PaletteScheme {
            primary: primary.to_hex_rgb(),
            on_primary: Color::from_oklch(0.18, 0.03, h1).to_hex_rgb(),
            primary_container: Color::from_oklch(0.32, chroma * 0.65, h1).to_hex_rgb(),
            on_primary_container: Color::from_oklch(0.93, 0.04, h1).to_hex_rgb(),
            secondary: secondary.to_hex_rgb(),
            on_secondary: Color::from_oklch(0.19, 0.03, h2).to_hex_rgb(),
            secondary_container: Color::from_oklch(0.31, chroma * 0.5, h2).to_hex_rgb(),
            on_secondary_container: Color::from_oklch(0.93, 0.04, h2).to_hex_rgb(),
            tertiary: tertiary.to_hex_rgb(),
            on_tertiary: Color::from_oklch(0.18, 0.03, h3).to_hex_rgb(),
            tertiary_container: Color::from_oklch(0.28, chroma * 0.55, h3).to_hex_rgb(),
            on_tertiary_container: Color::from_oklch(0.91, 0.04, h3).to_hex_rgb(),
            error: "#F0768B".to_owned(),
            on_error: "#24080E".to_owned(),
            error_container: "#471923".to_owned(),
            on_error_container: "#FFD8DF".to_owned(),
            background: bg.to_hex_rgb(),
            on_background: on_surf.to_hex_rgb(),
            surface: surf.to_hex_rgb(),
            on_surface: on_surf.to_hex_rgb(),
            surface_variant: Color::from_oklch(0.26, 0.03, h1).to_hex_rgb(),
            on_surface_variant: Color::from_oklch(0.76, 0.025, h1).to_hex_rgb(),
            surface_container_lowest: Color::from_oklch(0.13, 0.018, h1).to_hex_rgb(),
            surface_container_low: Color::from_oklch(0.18, 0.022, h1).to_hex_rgb(),
            surface_container: Color::from_oklch(0.23, 0.028, h1).to_hex_rgb(),
            surface_container_high: Color::from_oklch(0.28, 0.032, h1).to_hex_rgb(),
            surface_container_highest: Color::from_oklch(0.34, 0.035, h1).to_hex_rgb(),
            outline: Color::from_oklch(0.49, 0.055, h1).to_hex_rgb(),
            outline_variant: Color::from_oklch(0.35, 0.04, h1).to_hex_rgb(),
            hover: secondary.to_hex_rgb(),
            on_hover: "#151006".to_owned(),
            shadow: "#04060A".to_owned(),
            scrim: "#060910".to_owned(),
            terminal: TerminalColors {
                foreground: on_surf.to_hex_rgb(),
                background: bg.to_hex_rgb(),
                selection_fg: Color::from_oklch(0.18, 0.03, h1).to_hex_rgb(),
                selection_bg: primary.to_hex_rgb(),
                cursor_text: bg.to_hex_rgb(),
                cursor: secondary.to_hex_rgb(),
                normal: AnsiColors {
                    black: Color::from_oklch(0.22, 0.025, h1).to_hex_rgb(),
                    red: "#E36B81".to_owned(),
                    green: "#84C5B4".to_owned(),
                    yellow: secondary.to_hex_rgb(),
                    blue: tertiary.to_hex_rgb(),
                    magenta: "#B29AE0".to_owned(),
                    cyan: primary.to_hex_rgb(),
                    white: Color::from_oklch(0.90, 0.02, h1).to_hex_rgb(),
                },
                bright: AnsiColors {
                    black: Color::from_oklch(0.50, 0.035, h1).to_hex_rgb(),
                    red: "#F58DA0".to_owned(),
                    green: "#A3DBCC".to_owned(),
                    yellow: Color::from_oklch(0.88, chroma * 0.75, h2).to_hex_rgb(),
                    blue: Color::from_oklch(0.80, chroma * 0.85, h3).to_hex_rgb(),
                    magenta: "#CBB8F2".to_owned(),
                    cyan: Color::from_oklch(0.89, chroma * 0.7, h1).to_hex_rgb(),
                    white: "#F7FBFF".to_owned(),
                },
            },
        }
    } else {
        let primary = Color::from_oklch(0.49, chroma, h1);
        let secondary = Color::from_oklch(0.54, chroma * 0.85, h2);
        let tertiary = Color::from_oklch(0.51, chroma * 0.85, h3);
        let bg = Color::from_oklch(0.97, 0.01, h1);
        let surf = Color::from_oklch(0.94, 0.014, h1);
        let on_surf = Color::from_oklch(0.18, 0.024, h1);

        PaletteScheme {
            primary: primary.to_hex_rgb(),
            on_primary: "#F7FBFF".to_owned(),
            primary_container: Color::from_oklch(0.90, 0.04, h1).to_hex_rgb(),
            on_primary_container: Color::from_oklch(0.24, 0.05, h1).to_hex_rgb(),
            secondary: secondary.to_hex_rgb(),
            on_secondary: "#FFFDF7".to_owned(),
            secondary_container: Color::from_oklch(0.91, 0.04, h2).to_hex_rgb(),
            on_secondary_container: Color::from_oklch(0.24, 0.05, h2).to_hex_rgb(),
            tertiary: tertiary.to_hex_rgb(),
            on_tertiary: "#F7FBFF".to_owned(),
            tertiary_container: Color::from_oklch(0.90, 0.04, h3).to_hex_rgb(),
            on_tertiary_container: Color::from_oklch(0.24, 0.05, h3).to_hex_rgb(),
            error: "#BA3B52".to_owned(),
            on_error: "#FFF7F8".to_owned(),
            error_container: "#FAD7DE".to_owned(),
            on_error_container: "#3D0B15".to_owned(),
            background: bg.to_hex_rgb(),
            on_background: on_surf.to_hex_rgb(),
            surface: surf.to_hex_rgb(),
            on_surface: on_surf.to_hex_rgb(),
            surface_variant: Color::from_oklch(0.90, 0.018, h1).to_hex_rgb(),
            on_surface_variant: Color::from_oklch(0.45, 0.03, h1).to_hex_rgb(),
            surface_container_lowest: "#FAFCFF".to_owned(),
            surface_container_low: Color::from_oklch(0.95, 0.012, h1).to_hex_rgb(),
            surface_container: Color::from_oklch(0.92, 0.016, h1).to_hex_rgb(),
            surface_container_high: Color::from_oklch(0.89, 0.02, h1).to_hex_rgb(),
            surface_container_highest: Color::from_oklch(0.85, 0.024, h1).to_hex_rgb(),
            outline: Color::from_oklch(0.40, 0.04, h1).to_hex_rgb(),
            outline_variant: Color::from_oklch(0.71, 0.03, h1).to_hex_rgb(),
            hover: primary.to_hex_rgb(),
            on_hover: "#F7FBFF".to_owned(),
            shadow: "#090F1A".to_owned(),
            scrim: "#090F1A".to_owned(),
            terminal: TerminalColors {
                foreground: on_surf.to_hex_rgb(),
                background: bg.to_hex_rgb(),
                selection_fg: "#F7FBFF".to_owned(),
                selection_bg: primary.to_hex_rgb(),
                cursor_text: bg.to_hex_rgb(),
                cursor: secondary.to_hex_rgb(),
                normal: AnsiColors {
                    black: Color::from_oklch(0.24, 0.025, h1).to_hex_rgb(),
                    red: "#BA3B52".to_owned(),
                    green: "#2E7D6B".to_owned(),
                    yellow: secondary.to_hex_rgb(),
                    blue: primary.to_hex_rgb(),
                    magenta: "#6B529E".to_owned(),
                    cyan: tertiary.to_hex_rgb(),
                    white: Color::from_oklch(0.89, 0.02, h1).to_hex_rgb(),
                },
                bright: AnsiColors {
                    black: Color::from_oklch(0.52, 0.03, h1).to_hex_rgb(),
                    red: "#D65169".to_owned(),
                    green: "#3F9984".to_owned(),
                    yellow: Color::from_oklch(0.64, chroma * 0.85, h2).to_hex_rgb(),
                    blue: Color::from_oklch(0.58, chroma * 0.9, h1).to_hex_rgb(),
                    magenta: "#8468BA".to_owned(),
                    cyan: Color::from_oklch(0.60, chroma * 0.85, h3).to_hex_rgb(),
                    white: "#FAFCFF".to_owned(),
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_palette_from_rgb, Color, Palette};
    use crate::ThemeMode;

    #[test]
    fn loads_bundled_anastasya_palette() {
        let palette = Palette::anastasya();
        assert_eq!(palette.name, "Anastasya");
        assert_eq!(palette.scheme(ThemeMode::Dark).primary, "#93C9F5");
        assert_eq!(palette.scheme(ThemeMode::Light).primary, "#2B659C");
    }

    #[test]
    fn oklch_roundtrip_and_hex_parsing() {
        let ice = Color::from_hex("#93C9F5").expect("valid hex");
        let (l, c, h) = ice.to_oklch();
        let back = Color::from_oklch(l, c, h);
        assert!(ice.r.abs_diff(back.r) <= 2);
        assert!(ice.g.abs_diff(back.g) <= 2);
        assert!(ice.b.abs_diff(back.b) <= 2);
    }

    #[test]
    fn extracts_dynamic_palette_from_sample_image() {
        let mut pixels = Vec::with_capacity(64 * 64 * 3);
        for _ in 0..(64 * 64) {
            pixels.extend_from_slice(&[72, 138, 224]);
        }
        let palette = extract_palette_from_rgb(&pixels, 64, 64);
        assert_eq!(palette.name, "Dynamic Wallpaper");
        assert!(Color::from_hex(&palette.dark.primary).is_ok());
        assert!(Color::from_hex(&palette.light.primary).is_ok());
    }
}
