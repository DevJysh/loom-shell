//! Wallpaper directory discovery, busy-region variance sampling, `FreeDesktop` thumbnails,
//! comic-edition crafting, and OKLCH palette extraction.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fs;
use std::path::{Path, PathBuf};

use image::imageops::{crop_imm, resize, FilterType};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use loom_core::cache::ByteLruCache;
use loom_core::palette::{extract_palette_from_rgb, Palette};
use md5::{Digest, Md5};

/// Number of horizontal columns in the wallpaper busy-region complexity map.
pub const BUSY_GRID_COLS: usize = 16;
/// Number of vertical rows in the wallpaper busy-region complexity map.
pub const BUSY_GRID_ROWS: usize = 9;

/// Decoded RGBA wallpaper or thumbnail buffer ready for canvas blitting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

/// `16x9` luminance complexity map used by Desktop Canvas to suggest calm widget placement zones.
#[derive(Debug, Clone, PartialEq)]
pub struct BusyGrid {
    /// Complexity score (`0.0` = completely uniform/calm, `1.0` = high-detail/busy) per cell.
    pub cells: [[f32; BUSY_GRID_COLS]; BUSY_GRID_ROWS],
}

impl Default for BusyGrid {
    fn default() -> Self {
        Self {
            cells: [[0.0; BUSY_GRID_COLS]; BUSY_GRID_ROWS],
        }
    }
}

impl BusyGrid {
    /// Suggests the calmest `(grid_col, grid_row)` top-left coordinate for a widget spanning
    /// `span_cols × span_rows` cells.
    #[must_use]
    pub fn calmest_region(&self, span_cols: usize, span_rows: usize) -> (usize, usize) {
        let max_c = BUSY_GRID_COLS.saturating_sub(span_cols).max(1);
        let max_r = BUSY_GRID_ROWS.saturating_sub(span_rows).max(1);
        let mut best = (0_usize, 0_usize);
        let mut best_score = f32::MAX;

        for r in 0..max_r {
            for c in 0..max_c {
                let mut sum = 0.0_f32;
                for dr in 0..span_rows.min(BUSY_GRID_ROWS) {
                    for dc in 0..span_cols.min(BUSY_GRID_COLS) {
                        sum += self.cells[r + dr][c + dc];
                    }
                }
                if sum < best_score {
                    best_score = sum;
                    best = (c, r);
                }
            }
        }
        best
    }
}

fn collect_images_recursive(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && depth > 1 {
            collect_images_recursive(&path, depth - 1, out);
        } else if path.is_file() && is_supported_image(&path) && !out.contains(&path) {
            out.push(path);
        }
    }
}

/// Scans standard user wallpaper folders recursively (`~/Pictures/Wallpapers`,
/// `~/.local/share/wallpapers`, `~/.config/loom/wallpapers`, plus `~/Pictures` depth 1).
#[must_use]
pub fn discover_wallpapers() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut recursive_dirs = Vec::new();

    if let Some(cfg) = dirs::config_dir() {
        recursive_dirs.push(cfg.join("loom/wallpapers"));
    }
    if let Some(pic) = dirs::picture_dir() {
        recursive_dirs.push(pic.join("Wallpapers"));
        collect_images_recursive(&pic, 1, &mut paths);
    }
    if let Some(data) = dirs::data_local_dir() {
        recursive_dirs.push(data.join("wallpapers"));
    }

    for dir in recursive_dirs {
        collect_images_recursive(&dir, 3, &mut paths);
    }

    paths.sort_by(|a, b| {
        let rank = |p: &Path| -> u8 {
            let s = p.to_string_lossy();
            if s.contains("Loom-Edition") {
                0
            } else if s.contains("Anastasya") {
                1
            } else {
                2
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
    paths
}

fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp"
    )
}

/// Computes the `FreeDesktop` thumbnail path (`~/.cache/thumbnails/normal/<md5>.png`) for a file.
#[must_use]
pub fn freedesktop_thumbnail_path(path: &Path) -> PathBuf {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let uri = format!("file://{}", abs.display());
    let digest = Md5::digest(uri.as_bytes());
    let hex = format!("{digest:x}");
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("thumbnails/normal")
        .join(format!("{hex}.png"))
}

/// Loads a bounded thumbnail (`max_dim` × `max_dim`) using the memory LRU cache and `FreeDesktop`
/// disk thumbnail cache.
pub fn load_thumbnail_cached(
    path: &Path,
    max_dim: u32,
    cache: &mut ByteLruCache<PathBuf, DecodedImage>,
) -> Option<DecodedImage> {
    if let Some(hit) = cache.get(&path.to_path_buf()) {
        return Some(hit.clone());
    }

    let thumb_path = freedesktop_thumbnail_path(path);
    let source = if thumb_path.exists() {
        &thumb_path
    } else {
        path
    };

    let img = image::open(source).ok()?;
    let resized = img.thumbnail(max_dim, max_dim).to_rgba8();
    let (w, h) = resized.dimensions();
    let rgba = resized.into_raw();

    // Persist generated FreeDesktop thumbnail when decoding from original source.
    if source == path {
        if let Some(parent) = thumb_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Some(buf) = RgbaImage::from_raw(w, h, rgba.clone()) {
            let _ = buf.save(&thumb_path);
        }
    }

    let decoded = DecodedImage {
        width: w,
        height: h,
        rgba,
    };
    let bytes = decoded.rgba.len();
    cache.insert(path.to_path_buf(), decoded.clone(), bytes);
    Some(decoded)
}

/// Decodes a wallpaper and scales/crops it (cover-fit) to `(target_w, target_h)` capped at
/// `1920x1080` to keep memory tightly bounded across multi-monitor setups.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn load_wallpaper_cover(path: &Path, target_w: u32, target_h: u32) -> Option<DecodedImage> {
    if target_w == 0 || target_h == 0 || !path.is_file() {
        return None;
    }
    let scale = (1920.0 / f64::from(target_w))
        .min(1080.0 / f64::from(target_h))
        .min(1.0);
    let out_w = ((f64::from(target_w) * scale).round() as u32).max(64);
    let out_h = ((f64::from(target_h) * scale).round() as u32).max(64);

    let img = image::open(path).ok()?;
    let rgba = cover_crop_resize(
        &img,
        (0.0, 0.0, 1.0, 1.0),
        out_w,
        out_h,
        FilterType::Triangle,
    );
    Some(DecodedImage {
        width: out_w,
        height: out_h,
        rgba: rgba.into_raw(),
    })
}

/// Analyzes an image file to extract both a dynamic OKLCH [`Palette`] and a [`BusyGrid`].
#[must_use]
pub fn analyze_wallpaper(path: &Path) -> Option<(Palette, BusyGrid)> {
    let img = image::open(path).ok()?;
    let small = img.thumbnail(160, 90).to_rgb8();
    let (w, h) = small.dimensions();
    let raw = small.into_raw();

    let palette = extract_palette_from_rgb(&raw, w, h);
    let busy = compute_busy_grid(&raw, w, h);
    Some((palette, busy))
}

/// Computes per-cell luminance standard deviation across a `16×9` grid.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn compute_busy_grid(rgb: &[u8], width: u32, height: u32) -> BusyGrid {
    let mut grid = BusyGrid::default();
    if width == 0 || height == 0 {
        return grid;
    }
    let w = width as usize;
    let h = height as usize;

    for (row, grid_row) in grid.cells.iter_mut().enumerate() {
        let y0 = (row * h) / BUSY_GRID_ROWS;
        let y1 = (((row + 1) * h) / BUSY_GRID_ROWS).max(y0 + 1).min(h);
        for (col, cell) in grid_row.iter_mut().enumerate() {
            let x0 = (col * w) / BUSY_GRID_COLS;
            let x1 = (((col + 1) * w) / BUSY_GRID_COLS).max(x0 + 1).min(w);

            let mut sum = 0.0_f32;
            let mut sum_sq = 0.0_f32;
            let mut count = 0.0_f32;

            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = (y * w + x) * 3;
                    if idx + 2 >= rgb.len() {
                        continue;
                    }
                    let luma = (0.2126 * f32::from(rgb[idx])
                        + 0.7152 * f32::from(rgb[idx + 1])
                        + 0.0722 * f32::from(rgb[idx + 2]))
                        / 255.0;
                    sum += luma;
                    sum_sq += luma * luma;
                    count += 1.0;
                }
            }

            if count > 0.0 {
                let mean = sum / count;
                let var = (sum_sq / count - mean * mean).max(0.0);
                *cell = (var.sqrt() * 3.5).clamp(0.0, 1.0);
            }
        }
    }

    grid
}

/// Generates curated `2560x1440` Ligne Claire Loom-Edition wallpapers inside `out_dir` without
/// modifying any source file in `src_dir`.
///
/// Recognizes the Anastasya wallpaper set (`wallhaven-lygrkq.jpg`, `wallhaven-7jemgy.jpg`,
/// `wallhaven-6l78wq.jpg`, `wallhaven-gwv9ee.jpg`) to remove cinema black bars, watermarks, and
/// artist footer labels while composing a dedicated calm-zone comic spread, and falls back to
/// crafting a framed edition for any landscape images in general directories.
///
/// # Errors
/// Returns I/O errors encountered creating `out_dir` or encoding PNG outputs.
pub fn craft_comic_editions(src_dir: &Path, out_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    const W: u32 = 2560;
    const H: u32 = 1440;
    fs::create_dir_all(out_dir)?;
    let mut created = Vec::new();

    let throne_path = src_dir.join("wallhaven-lygrkq.jpg");
    let meadow_path = src_dir.join("wallhaven-7jemgy.jpg");
    let chess_path = src_dir.join("wallhaven-6l78wq.jpg");
    let cathedral_path = src_dir.join("wallhaven-gwv9ee.jpg");

    let throne = throne_path
        .is_file()
        .then(|| image::open(&throne_path).ok())
        .flatten();
    let meadow = meadow_path
        .is_file()
        .then(|| image::open(&meadow_path).ok())
        .flatten();
    let chess = chess_path
        .is_file()
        .then(|| image::open(&chess_path).ok())
        .flatten();
    let cathedral = cathedral_path
        .is_file()
        .then(|| image::open(&cathedral_path).ok())
        .flatten();

    // 1. Multi-panel Ligne Claire Comic Spread with dedicated calm widget zone on the left.
    if let (Some(t), Some(c), Some(m)) = (throne.as_ref(), cathedral.as_ref(), meadow.as_ref()) {
        let mut canvas = build_calm_slate_backdrop(W, H);

        // Top wide hero panel (throne cropped to upper 75%, excludes bottom credit text).
        let hero = cover_crop_resize(t, (0.04, 0.0, 0.96, 0.76), 1640, 684, FilterType::Lanczos3);
        place_comic_panel(&mut canvas, &hero, 876, 76, 3, Rgba([147, 201, 245, 255]));

        // Bottom-left cathedral glass panel.
        let p_left = cover_crop_resize(c, (0.02, 0.02, 0.98, 0.96), 811, 618, FilterType::Lanczos3);
        place_comic_panel(&mut canvas, &p_left, 876, 778, 3, Rgba([75, 100, 136, 255]));

        // Bottom-right winter meadow panel (centered on Anastasya + bouquet, excludes logo).
        let p_right = cover_crop_resize(m, (0.20, 0.0, 0.73, 1.0), 811, 618, FilterType::Lanczos3);
        place_comic_panel(
            &mut canvas,
            &p_right,
            1705,
            778,
            3,
            Rgba([223, 193, 128, 255]),
        );

        let dest = out_dir.join("anastasya-comic-spread.png");
        canvas.save(&dest).map_err(std::io::Error::other)?;
        created.push(dest);
    }

    // 2. Winter Meadow (cleanly crops out top-right game logo).
    if let Some(m) = meadow.as_ref() {
        let mut img = cover_crop_resize(m, (0.04, 0.0, 0.74, 1.0), W, H, FilterType::Lanczos3);
        apply_top_bar_scrim(&mut img, 88, 120);
        apply_subtle_vignette(&mut img, 0.14);
        draw_frame_border(&mut img, 2, Rgba([75, 100, 136, 210]));
        let dest = out_dir.join("anastasya-winter-meadow.png");
        img.save(&dest).map_err(std::io::Error::other)?;
        created.push(dest);
    }

    // 3. Frost Throne (cleanly crops out bottom artist credit bar).
    if let Some(t) = throne.as_ref() {
        let mut img = cover_crop_resize(t, (0.03, 0.0, 0.97, 0.92), W, H, FilterType::Lanczos3);
        apply_top_bar_scrim(&mut img, 84, 108);
        apply_subtle_vignette(&mut img, 0.18);
        draw_frame_border(&mut img, 2, Rgba([147, 201, 245, 180]));
        let dest = out_dir.join("anastasya-frost-throne.png");
        img.save(&dest).map_err(std::io::Error::other)?;
        created.push(dest);
    }

    // 4. Winter Chess (removes top/bottom black letterbox bars & side seal stamp).
    if let Some(ch) = chess.as_ref() {
        let mut img = cover_crop_resize(ch, (0.0, 0.14, 0.725, 0.865), W, H, FilterType::Lanczos3);
        apply_top_bar_scrim(&mut img, 84, 110);
        apply_subtle_vignette(&mut img, 0.14);
        draw_frame_border(&mut img, 2, Rgba([223, 193, 128, 190]));
        let dest = out_dir.join("anastasya-winter-chess.png");
        img.save(&dest).map_err(std::io::Error::other)?;
        created.push(dest);
    }

    // 5. Cathedral Snow (crisp porcelain-lifted edition tailored for Light / Anastasya Snow mode).
    if let Some(c) = cathedral.as_ref() {
        let mut img = cover_crop_resize(c, (0.0, 0.04, 1.0, 0.82), W, H, FilterType::Lanczos3);
        lift_porcelain_highlights(&mut img);
        draw_frame_border(&mut img, 3, Rgba([56, 78, 110, 220]));
        let dest = out_dir.join("anastasya-cathedral-snow.png");
        img.save(&dest).map_err(std::io::Error::other)?;
        created.push(dest);
    }

    // Fallback for generic user wallpaper directories: craft top landscape image into comic edition.
    if created.is_empty() {
        let mut candidates = Vec::new();
        collect_images_recursive(src_dir, 1, &mut candidates);
        candidates.sort();
        for src in candidates.into_iter().take(3) {
            if let Ok(img) = image::open(&src) {
                if img.width() >= img.height() {
                    let mut edition =
                        cover_crop_resize(&img, (0.0, 0.0, 1.0, 1.0), W, H, FilterType::Lanczos3);
                    apply_top_bar_scrim(&mut edition, 84, 110);
                    draw_frame_border(&mut edition, 3, Rgba([147, 201, 245, 220]));
                    let stem = src
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("wallpaper");
                    let dest = out_dir.join(format!("{stem}-loom-edition.png"));
                    edition.save(&dest).map_err(std::io::Error::other)?;
                    created.push(dest);
                }
            }
        }
    }

    Ok(created)
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn cover_crop_resize(
    img: &DynamicImage,
    region: (f32, f32, f32, f32),
    out_w: u32,
    out_h: u32,
    filter: FilterType,
) -> RgbaImage {
    let (iw, ih) = img.dimensions();
    let rx = ((region.0.clamp(0.0, 0.95) * (iw as f32)).round() as u32).min(iw.saturating_sub(1));
    let ry = ((region.1.clamp(0.0, 0.95) * (ih as f32)).round() as u32).min(ih.saturating_sub(1));
    let rw = (((region.2.clamp(region.0 + 0.05, 1.0) - region.0) * (iw as f32)).round() as u32)
        .max(1)
        .min(iw - rx);
    let rh = (((region.3.clamp(region.1 + 0.05, 1.0) - region.1) * (ih as f32)).round() as u32)
        .max(1)
        .min(ih - ry);

    let sub = crop_imm(img, rx, ry, rw, rh);
    let src_aspect = f64::from(rw) / f64::from(rh);
    let dst_aspect = f64::from(out_w) / f64::from(out_h);

    let (cw, ch, cx, cy) = if src_aspect > dst_aspect {
        let target_w = ((f64::from(rh) * dst_aspect).round() as u32).clamp(1, rw);
        (target_w, rh, (rw - target_w) / 2, 0)
    } else {
        let target_h = ((f64::from(rw) / dst_aspect).round() as u32).clamp(1, rh);
        (rw, target_h, 0, (rh - target_h) / 2)
    };

    let cropped = sub.view(cx, cy, cw, ch).to_image();
    resize(&cropped, out_w, out_h, filter)
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn build_calm_slate_backdrop(width: u32, height: u32) -> RgbaImage {
    let mut canvas = RgbaImage::new(width, height);
    for (y, row) in canvas.enumerate_rows_mut() {
        let t = (y as f32) / (height.max(1) as f32);
        let r = (12.0 + t * 7.0).round() as u8;
        let g = (16.0 + t * 10.0).round() as u8;
        let b = (24.0 + t * 14.0).round() as u8;
        for (x, _, pixel) in row {
            let dot =
                if x < 840 && x > 32 && y > 88 && y < height - 64 && x % 16 == 0 && y % 16 == 0 {
                    7_u8
                } else {
                    0_u8
                };
            *pixel = Rgba([
                r.saturating_add(dot),
                g.saturating_add(dot),
                b.saturating_add(dot * 2),
                255,
            ]);
        }
    }

    // Editorial filigree gold + frost blue divider rule separating calm widget margin from panels.
    fill_solid_rect(
        &mut canvas,
        844,
        76,
        2,
        height - 120,
        Rgba([223, 193, 128, 175]),
    );
    fill_solid_rect(
        &mut canvas,
        850,
        76,
        1,
        height - 120,
        Rgba([147, 201, 245, 95]),
    );

    // Subtle procedural 6-point Snowflake crest near bottom-left calm footer.
    draw_snowflake_emblem(&mut canvas, 112.0, (height - 118) as f32, 42.0);
    canvas
}

fn place_comic_panel(
    canvas: &mut RgbaImage,
    panel: &RgbaImage,
    x: u32,
    y: u32,
    border_w: u32,
    border_col: Rgba<u8>,
) {
    let (pw, ph) = panel.dimensions();
    // Crisp hard offset comic drop shadow.
    fill_solid_rect(canvas, x + 7, y + 7, pw, ph, Rgba([4, 6, 10, 235]));

    for py in 0..ph {
        let dy = y + py;
        if dy >= canvas.height() {
            break;
        }
        for px in 0..pw {
            let dx = x + px;
            if dx >= canvas.width() {
                break;
            }
            let on_border = px < border_w
                || px >= pw.saturating_sub(border_w)
                || py < border_w
                || py >= ph.saturating_sub(border_w);
            let p = if on_border {
                border_col
            } else {
                *panel.get_pixel(px, py)
            };
            canvas.put_pixel(dx, dy, p);
        }
    }
}

fn fill_solid_rect(canvas: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: Rgba<u8>) {
    let max_x = (x + w).min(canvas.width());
    let max_y = (y + h).min(canvas.height());
    let alpha = u16::from(color[3]);
    let inv = 255 - alpha;
    for py in y..max_y {
        for px in x..max_x {
            let dst = canvas.get_pixel_mut(px, py);
            dst[0] = ((u16::from(color[0]) * alpha + u16::from(dst[0]) * inv) / 255) as u8;
            dst[1] = ((u16::from(color[1]) * alpha + u16::from(dst[1]) * inv) / 255) as u8;
            dst[2] = ((u16::from(color[2]) * alpha + u16::from(dst[2]) * inv) / 255) as u8;
            dst[3] = 255;
        }
    }
}

fn draw_frame_border(canvas: &mut RgbaImage, width: u32, color: Rgba<u8>) {
    let (cw, ch) = canvas.dimensions();
    fill_solid_rect(canvas, 0, 0, cw, width, color);
    fill_solid_rect(canvas, 0, ch.saturating_sub(width), cw, width, color);
    fill_solid_rect(canvas, 0, 0, width, ch, color);
    fill_solid_rect(canvas, cw.saturating_sub(width), 0, width, ch, color);
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn apply_top_bar_scrim(canvas: &mut RgbaImage, height: u32, max_alpha: u8) {
    let h = height.min(canvas.height());
    for y in 0..h {
        let t = 1.0 - (y as f32) / (h.max(1) as f32);
        let alpha = (f32::from(max_alpha) * t * t).round() as u16;
        let inv = 255 - alpha;
        for x in 0..canvas.width() {
            let px = canvas.get_pixel_mut(x, y);
            px[0] = ((12 * alpha + u16::from(px[0]) * inv) / 255) as u8;
            px[1] = ((16 * alpha + u16::from(px[1]) * inv) / 255) as u8;
            px[2] = ((24 * alpha + u16::from(px[2]) * inv) / 255) as u8;
        }
    }
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn apply_subtle_vignette(canvas: &mut RgbaImage, strength: f32) {
    let (w, h) = canvas.dimensions();
    let cx = (w as f32) * 0.5;
    let cy = (h as f32) * 0.5;
    for (y, row) in canvas.enumerate_rows_mut() {
        let dy = ((y as f32) - cy) / cy.max(1.0);
        for (x, _, px) in row {
            let dx = ((x as f32) - cx) / cx.max(1.0);
            let dist = ((dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2).clamp(0.0, 1.0);
            let factor = (1.0 - strength * dist * dist).clamp(0.0, 1.0);
            px[0] = (f32::from(px[0]) * factor).round() as u8;
            px[1] = (f32::from(px[1]) * factor).round() as u8;
            px[2] = (f32::from(px[2]) * factor).round() as u8;
        }
    }
}

fn lift_porcelain_highlights(canvas: &mut RgbaImage) {
    for px in canvas.pixels_mut() {
        px[0] = px[0].saturating_add(7);
        px[1] = px[1].saturating_add(8);
        px[2] = px[2].saturating_add(10);
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn draw_snowflake_emblem(canvas: &mut RgbaImage, cx: f32, cy: f32, radius: f32) {
    let primary = Rgba([147, 201, 245, 76]);
    let gold = Rgba([223, 193, 128, 92]);
    for arm in 0..6 {
        let angle = (arm as f32) * (std::f32::consts::TAU / 6.0) - std::f32::consts::FRAC_PI_2;
        let cos = angle.cos();
        let sin = angle.sin();
        draw_line(
            canvas,
            cx,
            cy,
            cx + radius * cos,
            cy + radius * sin,
            primary,
        );

        let mid_x = cx + radius * 0.62 * cos;
        let mid_y = cy + radius * 0.62 * sin;
        for &offset in &[-0.55_f32, 0.55_f32] {
            let ba = angle + offset;
            draw_line(
                canvas,
                mid_x,
                mid_y,
                mid_x + radius * 0.28 * ba.cos(),
                mid_y + radius * 0.28 * ba.sin(),
                primary,
            );
        }
    }
    // Filigree gold center diamond.
    for d in -3_i32..=3 {
        let max_x = 3 - d.abs();
        for dx in -max_x..=max_x {
            let px = (cx as i32 + dx).clamp(0, (canvas.width() as i32) - 1) as u32;
            let py = (cy as i32 + d).clamp(0, (canvas.height() as i32) - 1) as u32;
            blend_pixel(canvas, px, py, gold);
        }
    }
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn draw_line(canvas: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, color: Rgba<u8>) {
    let steps = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as i32).max(1);
    for step in 0..=steps {
        let t = (step as f32) / (steps as f32);
        let px = (x0 + (x1 - x0) * t).round() as i32;
        let py = (y0 + (y1 - y0) * t).round() as i32;
        for ox in 0..=1 {
            let x = px + ox;
            if x >= 0 && py >= 0 && (x as u32) < canvas.width() && (py as u32) < canvas.height() {
                blend_pixel(canvas, x as u32, py as u32, color);
            }
        }
    }
}

fn blend_pixel(canvas: &mut RgbaImage, x: u32, y: u32, color: Rgba<u8>) {
    let dst = canvas.get_pixel_mut(x, y);
    let alpha = u16::from(color[3]);
    let inv = 255 - alpha;
    dst[0] = ((u16::from(color[0]) * alpha + u16::from(dst[0]) * inv) / 255) as u8;
    dst[1] = ((u16::from(color[1]) * alpha + u16::from(dst[1]) * inv) / 255) as u8;
    dst[2] = ((u16::from(color[2]) * alpha + u16::from(dst[2]) * inv) / 255) as u8;
    dst[3] = 255;
}

#[cfg(test)]
mod tests {
    use super::{compute_busy_grid, freedesktop_thumbnail_path};
    use std::path::Path;

    #[test]
    fn busy_grid_identifies_calm_versus_noisy_zones() {
        let w = 64_u32;
        let h = 36_u32;
        let mut rgb = vec![24_u8; (w * h * 3) as usize];
        // Inject sharp high-contrast checkerboard into top-left cell only.
        for y in 0..4 {
            for x in 0..4 {
                let idx = ((y * w + x) * 3) as usize;
                let v = if (x + y) % 2 == 0 { 245 } else { 10 };
                rgb[idx] = v;
                rgb[idx + 1] = v;
                rgb[idx + 2] = v;
            }
        }
        let grid = compute_busy_grid(&rgb, w, h);
        assert!(grid.cells[0][0] > 0.8);
        assert!(grid.cells[8][15] < 0.05);
        let (col, row) = grid.calmest_region(3, 2);
        assert!(col > 0 || row > 0);
    }

    #[test]
    fn generates_standard_md5_thumbnail_filename() {
        let p = freedesktop_thumbnail_path(Path::new("/tmp/example.png"));
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        assert!(std::path::Path::new(name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png")));
        assert_eq!(name.len(), 36);
    }
}
