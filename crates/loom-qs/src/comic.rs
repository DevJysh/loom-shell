//! `ComicCanvas` — Ligne Claire vector renderer (`tiny-skia`) and text shaper (`cosmic-text`).

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use std::collections::HashMap;
use std::f32::consts::TAU;

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use loom_core::config::TransitionKind;
use loom_core::palette::Color;
use tiny_skia::{
    Color as SkColor, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint,
    Rect as SkRect, Stroke, Transform,
};

use crate::arena::{NodeId, Rect, UiTree, VectorIcon, WidgetContent};

/// Reusable rendering engine owning the `cosmic-text` font system and glyph cache.
pub struct ComicCanvas {
    font_system: FontSystem,
    swash_cache: SwashCache,
    default_font: String,
    display_font: String,
    mono_font: String,
}

impl Default for ComicCanvas {
    fn default() -> Self {
        Self::new("Space Grotesk", "Bebas Neue", "JetBrains Mono")
    }
}

impl ComicCanvas {
    /// Initializes a canvas with preferred UI, display, and monospace font families.
    #[must_use]
    pub fn new(default_font: &str, display_font: &str, mono_font: &str) -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            default_font: default_font.to_owned(),
            display_font: display_font.to_owned(),
            mono_font: mono_font.to_owned(),
        }
    }

    /// Updates configured font family preferences.
    pub fn set_fonts(&mut self, default_font: &str, display_font: &str, mono_font: &str) {
        default_font.clone_into(&mut self.default_font);
        display_font.clone_into(&mut self.display_font);
        mono_font.clone_into(&mut self.mono_font);
    }

    /// Rasterizes a laid-out [`UiTree`] into an RGBA [`Pixmap`] at integer/fractional scale.
    #[must_use]
    #[allow(clippy::missing_panics_doc)]
    pub fn render_tree(
        &mut self,
        tree: &UiTree,
        rects: &HashMap<NodeId, Rect>,
        logical_w: u32,
        logical_h: u32,
        scale: f32,
    ) -> Pixmap {
        let phys_w = ((logical_w as f32) * scale).round().max(1.0) as u32;
        let phys_h = ((logical_h as f32) * scale).round().max(1.0) as u32;
        let mut pixmap = Pixmap::new(phys_w, phys_h).unwrap_or_else(|| {
            Pixmap::new(1, 1).expect("1x1 fallback pixmap allocation cannot fail")
        });

        if let Some(root) = tree.root() {
            let tx = Transform::from_scale(scale, scale);
            self.render_node(&mut pixmap, tree, rects, root, tx, scale);
        }
        pixmap
    }

    fn render_node(
        &mut self,
        pixmap: &mut Pixmap,
        tree: &UiTree,
        rects: &HashMap<NodeId, Rect>,
        id: NodeId,
        tx: Transform,
        scale: f32,
    ) {
        let Some(node) = tree.get(id) else {
            return;
        };
        let Some(&rect) = rects.get(&id) else {
            return;
        };
        if rect.width <= 0.5 || rect.height <= 0.5 {
            return;
        }

        // 1. Offset comic contact shadow.
        if let Some((dx, dy, shadow_col)) = node.style.shadow {
            let shadow_rect = Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                ..rect
            };
            fill_rounded_rect(pixmap, shadow_rect, node.style.radius, shadow_col, tx);
        }

        // 2. Background fill + optional full-bleed wallpaper & scrim.
        if let Some(bg) = node.style.bg {
            fill_rounded_rect(pixmap, rect, node.style.radius, bg, tx);
        }
        if let Some((iw, ih, ref rgba)) = node.style.bg_image {
            draw_rgba_image(pixmap, rect, iw, ih, rgba, scale);
        }
        if let Some(scrim) = node.style.bg_scrim {
            fill_rounded_rect(pixmap, rect, node.style.radius, scrim, tx);
        }

        // 3. Subtle procedural paper grain & halftone dots inside containers.
        if node.style.paper_grain > 0.001 {
            draw_paper_grain(pixmap, rect, node.style.paper_grain, scale);
        }
        if node.style.halftone > 0.001 {
            draw_halftone(pixmap, rect, node.style.halftone, scale);
        }

        // 4. Widget content.
        match &node.content {
            WidgetContent::Container => {}
            WidgetContent::Text {
                text,
                size,
                color,
                bold,
                mono,
                display,
                align_center,
            } => {
                self.draw_text(
                    pixmap,
                    text,
                    rect,
                    *size,
                    *color,
                    *bold,
                    *mono,
                    *display,
                    *align_center,
                    scale,
                );
            }
            WidgetContent::Icon { icon, size, color } => {
                let cx = rect.x + rect.width * 0.5;
                let cy = rect.y + rect.height * 0.5;
                draw_vector_icon(pixmap, *icon, cx, cy, *size, *color, tx);
            }
            WidgetContent::Progress {
                fraction,
                fill,
                track,
                radius,
            } => {
                fill_rounded_rect(pixmap, rect, *radius, *track, tx);
                let frac = fraction.clamp(0.0, 1.0);
                if frac > 0.01 {
                    let bar_rect = Rect {
                        width: (rect.width * frac).max(rect.height.min(rect.width)),
                        ..rect
                    };
                    fill_rounded_rect(pixmap, bar_rect, *radius, *fill, tx);
                }
            }
            WidgetContent::Spectrum { bars, color } => {
                draw_spectrum(pixmap, rect, bars, *color, tx);
            }
            WidgetContent::Sparkline { samples, stroke } => {
                draw_sparkline(pixmap, rect, samples, *stroke, tx);
            }
            WidgetContent::RgbaImage {
                width,
                height,
                rgba,
            } => {
                draw_rgba_image(pixmap, rect, *width, *height, rgba, scale);
            }
        }

        // 5. Render child nodes inside this container.
        for &child in &node.children {
            self.render_node(pixmap, tree, rects, child, tx, scale);
        }

        // 6. Active underline accent (drawn above background/content along bottom edge).
        if let Some((thickness, col)) = node.style.underline {
            let line_rect = Rect {
                x: rect.x + 2.0,
                y: rect.y + rect.height - thickness,
                width: (rect.width - 4.0).max(2.0),
                height: thickness,
            };
            fill_rounded_rect(pixmap, line_rect, 1.0, col, tx);
        }

        // 7. Crisp ink border stroke.
        if let Some(border_col) = node.style.border {
            if node.style.border_width > 0.05 {
                stroke_rounded_rect(
                    pixmap,
                    rect,
                    node.style.radius,
                    node.style.border_width,
                    border_col,
                    tx,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        rect: Rect,
        size: f32,
        color: Color,
        bold: bool,
        mono: bool,
        display: bool,
        align_center: bool,
        scale: f32,
    ) {
        if text.is_empty() {
            return;
        }
        let phys_size = (size * scale).max(6.0);
        let metrics = Metrics::new(phys_size, phys_size * 1.28);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);

        let max_w = (rect.width * scale).max(4.0);
        let max_h = (rect.height * scale).max(phys_size * 1.4);
        buffer.set_size(&mut self.font_system, Some(max_w), Some(max_h));

        let family = if mono {
            Family::Name(&self.mono_font)
        } else if display {
            Family::Name(&self.display_font)
        } else {
            Family::Name(&self.default_font)
        };
        let mut attrs = Attrs::new().family(family);
        if bold || display {
            attrs = attrs.weight(Weight::BOLD);
        }

        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        // Compute horizontal centering offset if requested.
        let mut content_w = 0.0_f32;
        for run in buffer.layout_runs() {
            content_w = content_w.max(run.line_w);
        }
        let offset_x = if align_center && content_w < max_w {
            ((max_w - content_w) * 0.5).round() as i32
        } else {
            0
        };

        let base_x = (rect.x * scale).round() as i32 + offset_x;
        let base_y = (rect.y * scale).round() as i32;
        let clip_x0 = (rect.x * scale).floor() as i32;
        let clip_y0 = (rect.y * scale).floor() as i32;
        let clip_x1 = ((rect.x + rect.width) * scale).ceil() as i32;
        let clip_y1 = ((rect.y + rect.height) * scale).ceil() as i32;

        let ct_color = cosmic_text::Color::rgba(color.r, color.g, color.b, color.a);
        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let pixels = pixmap.pixels_mut();

        buffer.draw(
            &mut self.font_system,
            &mut self.swash_cache,
            ct_color,
            |gx, gy, gw, gh, c| {
                let ca = c.a();
                if ca == 0 {
                    return;
                }
                let px0 = base_x + gx;
                let py0 = base_y + gy;
                let px1 = px0 + gw as i32;
                let py1 = py0 + gh as i32;

                let sx0 = px0.max(clip_x0).max(0);
                let sy0 = py0.max(clip_y0).max(0);
                let sx1 = px1.min(clip_x1).min(pw);
                let sy1 = py1.min(clip_y1).min(ph);

                for py in sy0..sy1 {
                    for px in sx0..sx1 {
                        let idx = (py as usize) * (pw as usize) + (px as usize);
                        if let Some(dst) = pixels.get_mut(idx) {
                            *dst = blend_premul(*dst, c.r(), c.g(), c.b(), ca);
                        }
                    }
                }
            },
        );
    }
}

/// Converts a `tiny_skia::Pixmap` (premultiplied RGBA) into Wayland `wl_shm::Format::Argb8888`
/// (`[B, G, R, A]` bytes in memory on little-endian Linux).
pub fn write_pixmap_to_argb8888(pixmap: &Pixmap, dst: &mut [u8]) {
    let src = pixmap.data();
    let len = src.len().min(dst.len()) / 4 * 4;
    for (s, d) in src[..len]
        .chunks_exact(4)
        .zip(dst[..len].chunks_exact_mut(4))
    {
        d[0] = s[2]; // B
        d[1] = s[1]; // G
        d[2] = s[0]; // R
        d[3] = s[3]; // A
    }
}

/// Applies a crisp transition wipe blending `prev_rgba` into `next_pixmap` (`progress: 0.0..=1.0`).
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn apply_transition_wipe(
    next: &mut Pixmap,
    prev_rgba: &[u8],
    kind: TransitionKind,
    progress: f32,
) {
    let p = progress.clamp(0.0, 1.0);
    if p >= 0.999 || prev_rgba.len() != next.data().len() {
        return;
    }

    let w = next.width() as usize;
    let h = next.height() as usize;
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let data = next.data_mut();

    for y in 0..h {
        let ny = (y as f32) / hf;
        for x in 0..w {
            let nx = (x as f32) / wf;
            let reveal = match kind {
                TransitionKind::InkWash => {
                    let dist = nx * 0.65 + ny * 0.35;
                    dist <= p * 1.12
                }
                TransitionKind::PageWipe => nx <= p,
                TransitionKind::Diamond => {
                    let dx = (nx - 0.5).abs() * 2.0;
                    let dy = (ny - 0.5).abs() * 2.0;
                    (dx + dy) * 0.5 <= p
                }
                TransitionKind::Melt => {
                    let col_phase = ((nx * 14.0).sin() * 0.14 + 0.14).max(0.0);
                    ny <= (p * 1.25 - col_phase)
                }
            };

            if !reveal {
                let off = (y * w + x) * 4;
                data[off] = prev_rgba[off];
                data[off + 1] = prev_rgba[off + 1];
                data[off + 2] = prev_rgba[off + 2];
                data[off + 3] = prev_rgba[off + 3];
            }
        }
    }
}

/// Renders Loom Shell's 6-point crystalline Snowflake logo directly onto a `Pixmap`.
#[allow(clippy::too_many_arguments)]
pub fn draw_snowflake(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    primary: Color,
    snow: Color,
    gold: Color,
    ink: Color,
    tx: Transform,
) {
    let cobalt = primary.lerp(ink, 0.35);
    let arm_stroke = Stroke {
        width: (radius * 0.12).max(1.2),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let thin_stroke = Stroke {
        width: (radius * 0.085).max(1.0),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    // 6 crystal axes.
    for k in 0..6 {
        #[allow(clippy::cast_precision_loss)]
        let angle = (k as f32) * (TAU / 6.0) - std::f32::consts::FRAC_PI_2;
        let cos = angle.cos();
        let sin = angle.sin();
        let perp_x = -sin;
        let perp_y = cos;

        let p = |r_len: f32, side: f32| -> (f32, f32) {
            (
                cx + cos * r_len + perp_x * side,
                cy + sin * r_len + perp_y * side,
            )
        };

        // Main spine.
        let mut pb = PathBuilder::new();
        let (x0, y0) = p(radius * 0.24, 0.0);
        let (x1, y1) = p(radius * 0.88, 0.0);
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        if let Some(path) = pb.finish() {
            pixmap.stroke_path(&path, &color_paint(snow), &arm_stroke, tx, None);
        }

        // Outer chevron.
        let mut chev1 = PathBuilder::new();
        let (c1l_x, c1l_y) = p(radius * 0.78, -radius * 0.23);
        let (c1m_x, c1m_y) = p(radius * 0.62, 0.0);
        let (c1r_x, c1r_y) = p(radius * 0.78, radius * 0.23);
        chev1.move_to(c1l_x, c1l_y);
        chev1.line_to(c1m_x, c1m_y);
        chev1.line_to(c1r_x, c1r_y);
        if let Some(path) = chev1.finish() {
            pixmap.stroke_path(&path, &color_paint(primary), &thin_stroke, tx, None);
        }

        // Inner chevron.
        let mut chev2 = PathBuilder::new();
        let (c2l_x, c2l_y) = p(radius * 0.52, -radius * 0.19);
        let (c2m_x, c2m_y) = p(radius * 0.39, 0.0);
        let (c2r_x, c2r_y) = p(radius * 0.52, radius * 0.19);
        chev2.move_to(c2l_x, c2l_y);
        chev2.line_to(c2m_x, c2m_y);
        chev2.line_to(c2r_x, c2r_y);
        if let Some(path) = chev2.finish() {
            pixmap.stroke_path(&path, &color_paint(primary), &thin_stroke, tx, None);
        }

        // Diamond crystal tip.
        let mut tip = PathBuilder::new();
        let (tx0, ty0) = p(radius * 1.02, 0.0);
        let (tx1, ty1) = p(radius * 0.90, radius * 0.095);
        let (tx2, ty2) = p(radius * 0.79, 0.0);
        let (tx3, ty3) = p(radius * 0.90, -radius * 0.095);
        tip.move_to(tx0, ty0);
        tip.line_to(tx1, ty1);
        tip.line_to(tx2, ty2);
        tip.line_to(tx3, ty3);
        tip.close();
        if let Some(path) = tip.finish() {
            pixmap.fill_path(&path, &color_paint(snow), FillRule::Winding, tx, None);
            pixmap.stroke_path(
                &path,
                &color_paint(cobalt),
                &Stroke {
                    width: 1.0,
                    ..Stroke::default()
                },
                tx,
                None,
            );
        }
    }

    // Center hexagonal ink hub.
    let mut hex = PathBuilder::new();
    let hub_r = radius * 0.25;
    for k in 0..6 {
        #[allow(clippy::cast_precision_loss)]
        let angle = (k as f32) * (TAU / 6.0) - std::f32::consts::FRAC_PI_2;
        let x = cx + angle.cos() * hub_r;
        let y = cy + angle.sin() * hub_r;
        if k == 0 {
            hex.move_to(x, y);
        } else {
            hex.line_to(x, y);
        }
    }
    hex.close();
    if let Some(path) = hex.finish() {
        pixmap.fill_path(&path, &color_paint(ink), FillRule::Winding, tx, None);
        pixmap.stroke_path(
            &path,
            &color_paint(primary),
            &Stroke {
                width: (radius * 0.09).max(1.1),
                ..Stroke::default()
            },
            tx,
            None,
        );
    }

    // Filigree gold 6-point center star.
    let mut star = PathBuilder::new();
    let outer = radius * 0.16;
    let inner = radius * 0.075;
    for i in 0..12 {
        #[allow(clippy::cast_precision_loss)]
        let angle = (i as f32) * (TAU / 12.0) - std::f32::consts::FRAC_PI_2;
        let r_pt = if i % 2 == 0 { outer } else { inner };
        let x = cx + angle.cos() * r_pt;
        let y = cy + angle.sin() * r_pt;
        if i == 0 {
            star.move_to(x, y);
        } else {
            star.line_to(x, y);
        }
    }
    star.close();
    if let Some(path) = star.finish() {
        pixmap.fill_path(&path, &color_paint(gold), FillRule::Winding, tx, None);
    }
}

fn draw_vector_icon(
    pixmap: &mut Pixmap,
    icon: VectorIcon,
    cx: f32,
    cy: f32,
    size: f32,
    color: Color,
    tx: Transform,
) {
    if icon == VectorIcon::Snowflake {
        draw_snowflake(
            pixmap,
            cx,
            cy,
            size * 0.46,
            color,
            Color::rgb(238, 244, 250),
            Color::rgb(223, 193, 128),
            Color::rgb(12, 16, 24),
            tx,
        );
        return;
    }

    let r = size * 0.38;
    let stroke = Stroke {
        width: (size * 0.1).clamp(1.3, 2.4),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let paint = color_paint(color);

    let mut pb = PathBuilder::new();
    match icon {
        VectorIcon::Snowflake => {}
        VectorIcon::Window | VectorIcon::Terminal => {
            if let Some(rect) = SkRect::from_xywh(cx - r, cy - r * 0.85, r * 2.0, r * 1.7) {
                pb.push_rect(rect);
                if icon == VectorIcon::Window {
                    pb.move_to(cx - r, cy - r * 0.25);
                    pb.line_to(cx + r, cy - r * 0.25);
                } else {
                    pb.move_to(cx - r * 0.45, cy - r * 0.2);
                    pb.line_to(cx - r * 0.1, cy + r * 0.1);
                    pb.line_to(cx - r * 0.45, cy + r * 0.4);
                    pb.move_to(cx + r * 0.05, cy + r * 0.4);
                    pb.line_to(cx + r * 0.55, cy + r * 0.4);
                }
            }
        }
        VectorIcon::Folder | VectorIcon::Archive => {
            pb.move_to(cx - r, cy - r * 0.65);
            pb.line_to(cx - r * 0.15, cy - r * 0.65);
            pb.line_to(cx + r * 0.08, cy - r * 0.35);
            pb.line_to(cx + r, cy - r * 0.35);
            pb.line_to(cx + r, cy + r * 0.72);
            pb.line_to(cx - r, cy + r * 0.72);
            pb.close();
        }
        VectorIcon::Browser | VectorIcon::Chat => {
            pb.push_circle(cx, cy, r);
            if icon == VectorIcon::Browser {
                pb.push_circle(cx, cy, r * 0.34);
            }
        }
        VectorIcon::Music => {
            pb.push_circle(cx - r * 0.42, cy + r * 0.42, r * 0.28);
            pb.push_circle(cx + r * 0.42, cy + r * 0.26, r * 0.28);
            pb.move_to(cx - r * 0.14, cy + r * 0.42);
            pb.line_to(cx - r * 0.14, cy - r * 0.62);
            pb.line_to(cx + r * 0.70, cy - r * 0.80);
            pb.line_to(cx + r * 0.70, cy + r * 0.26);
        }
        VectorIcon::Volume | VectorIcon::VolumeMute => {
            pb.move_to(cx - r * 0.8, cy - r * 0.35);
            pb.line_to(cx - r * 0.35, cy - r * 0.35);
            pb.line_to(cx + r * 0.2, cy - r * 0.78);
            pb.line_to(cx + r * 0.2, cy + r * 0.78);
            pb.line_to(cx - r * 0.35, cy + r * 0.35);
            pb.line_to(cx - r * 0.8, cy + r * 0.35);
            pb.close();
            if icon == VectorIcon::Volume {
                pb.move_to(cx + r * 0.55, cy - r * 0.4);
                pb.line_to(cx + r * 0.8, cy);
                pb.line_to(cx + r * 0.55, cy + r * 0.4);
            } else {
                pb.move_to(cx + r * 0.48, cy - r * 0.35);
                pb.line_to(cx + r * 0.95, cy + r * 0.35);
                pb.move_to(cx + r * 0.95, cy - r * 0.35);
                pb.line_to(cx + r * 0.48, cy + r * 0.35);
            }
        }
        VectorIcon::Wifi | VectorIcon::WifiOff => {
            pb.move_to(cx - r * 0.85, cy - r * 0.25);
            pb.quad_to(cx, cy - r * 0.95, cx + r * 0.85, cy - r * 0.25);
            pb.move_to(cx - r * 0.50, cy + r * 0.15);
            pb.quad_to(cx, cy - r * 0.30, cx + r * 0.50, cy + r * 0.15);
            pb.push_circle(cx, cy + r * 0.60, r * 0.16);
        }
        VectorIcon::Battery => {
            if let Some(rect) = SkRect::from_xywh(cx - r * 0.95, cy - r * 0.55, r * 1.65, r * 1.1) {
                pb.push_rect(rect);
                if let Some(nub) =
                    SkRect::from_xywh(cx + r * 0.72, cy - r * 0.25, r * 0.24, r * 0.5)
                {
                    pb.push_rect(nub);
                }
            }
        }
        VectorIcon::Cpu => {
            if let Some(rect) = SkRect::from_xywh(cx - r * 0.72, cy - r * 0.72, r * 1.44, r * 1.44)
            {
                pb.push_rect(rect);
                if let Some(inner) =
                    SkRect::from_xywh(cx - r * 0.30, cy - r * 0.30, r * 0.60, r * 0.60)
                {
                    pb.push_rect(inner);
                }
            }
        }
        VectorIcon::Eye => {
            pb.move_to(cx - r, cy);
            pb.quad_to(cx, cy - r * 0.8, cx + r, cy);
            pb.quad_to(cx, cy + r * 0.8, cx - r, cy);
            pb.push_circle(cx, cy, r * 0.28);
        }
        VectorIcon::Bell => {
            pb.move_to(cx - r * 0.75, cy + r * 0.45);
            pb.line_to(cx + r * 0.75, cy + r * 0.45);
            pb.line_to(cx + r * 0.55, cy - r * 0.25);
            pb.quad_to(cx, cy - r * 0.95, cx - r * 0.55, cy - r * 0.25);
            pb.close();
            pb.push_circle(cx, cy + r * 0.75, r * 0.16);
        }
        VectorIcon::Search => {
            pb.push_circle(cx - r * 0.18, cy - r * 0.18, r * 0.62);
            pb.move_to(cx + r * 0.26, cy + r * 0.26);
            pb.line_to(cx + r * 0.86, cy + r * 0.86);
        }
        VectorIcon::Updates => {
            pb.push_circle(cx, cy, r * 0.85);
            pb.move_to(cx, cy + r * 0.42);
            pb.line_to(cx, cy - r * 0.42);
            pb.move_to(cx - r * 0.35, cy - r * 0.08);
            pb.line_to(cx, cy - r * 0.42);
            pb.line_to(cx + r * 0.35, cy - r * 0.08);
        }
        VectorIcon::Tray => {
            pb.push_circle(cx, cy, r * 0.48);
        }
        VectorIcon::Lock | VectorIcon::Unlock => {
            if let Some(body) = SkRect::from_xywh(cx - r * 0.72, cy - r * 0.1, r * 1.44, r * 0.95) {
                pb.push_rect(body);
            }
            pb.move_to(cx - r * 0.42, cy - r * 0.1);
            pb.line_to(cx - r * 0.42, cy - r * 0.62);
            pb.quad_to(cx, cy - r * 1.0, cx + r * 0.42, cy - r * 0.62);
            if icon == VectorIcon::Lock {
                pb.line_to(cx + r * 0.42, cy - r * 0.1);
            }
        }
        VectorIcon::Power | VectorIcon::Restart => {
            pb.push_circle(cx, cy + r * 0.1, r * 0.75);
            pb.move_to(cx, cy - r * 0.88);
            pb.line_to(cx, cy - r * 0.05);
        }
        VectorIcon::Sleep | VectorIcon::Moon => {
            pb.move_to(cx + r * 0.25, cy - r * 0.8);
            pb.quad_to(cx - r * 0.8, cy, cx + r * 0.25, cy + r * 0.8);
            pb.quad_to(cx - r * 0.15, cy, cx + r * 0.25, cy - r * 0.8);
        }
        VectorIcon::Logout | VectorIcon::Back => {
            pb.move_to(cx + r * 0.8, cy);
            pb.line_to(cx - r * 0.7, cy);
            pb.move_to(cx - r * 0.2, cy - r * 0.5);
            pb.line_to(cx - r * 0.7, cy);
            pb.line_to(cx - r * 0.2, cy + r * 0.5);
        }
        VectorIcon::Sliders | VectorIcon::Settings => {
            pb.move_to(cx - r * 0.8, cy - r * 0.45);
            pb.line_to(cx + r * 0.8, cy - r * 0.45);
            pb.move_to(cx - r * 0.8, cy + r * 0.45);
            pb.line_to(cx + r * 0.8, cy + r * 0.45);
            pb.push_circle(cx - r * 0.25, cy - r * 0.45, r * 0.22);
            pb.push_circle(cx + r * 0.25, cy + r * 0.45, r * 0.22);
        }
        VectorIcon::Play => {
            pb.move_to(cx - r * 0.45, cy - r * 0.72);
            pb.line_to(cx + r * 0.72, cy);
            pb.line_to(cx - r * 0.45, cy + r * 0.72);
            pb.close();
        }
        VectorIcon::Pause => {
            pb.move_to(cx - r * 0.35, cy - r * 0.65);
            pb.line_to(cx - r * 0.35, cy + r * 0.65);
            pb.move_to(cx + r * 0.35, cy - r * 0.65);
            pb.line_to(cx + r * 0.35, cy + r * 0.65);
        }
        VectorIcon::Next => {
            pb.move_to(cx - r * 0.65, cy - r * 0.6);
            pb.line_to(cx + r * 0.25, cy);
            pb.line_to(cx - r * 0.65, cy + r * 0.6);
            pb.close();
            pb.move_to(cx + r * 0.55, cy - r * 0.6);
            pb.line_to(cx + r * 0.55, cy + r * 0.6);
        }
        VectorIcon::Prev => {
            pb.move_to(cx + r * 0.65, cy - r * 0.6);
            pb.line_to(cx - r * 0.25, cy);
            pb.line_to(cx + r * 0.65, cy + r * 0.6);
            pb.close();
            pb.move_to(cx - r * 0.55, cy - r * 0.6);
            pb.line_to(cx - r * 0.55, cy + r * 0.6);
        }
        VectorIcon::Check => {
            pb.move_to(cx - r * 0.75, cy + r * 0.05);
            pb.line_to(cx - r * 0.15, cy + r * 0.65);
            pb.line_to(cx + r * 0.8, cy - r * 0.6);
        }
        VectorIcon::Close => {
            pb.move_to(cx - r * 0.65, cy - r * 0.65);
            pb.line_to(cx + r * 0.65, cy + r * 0.65);
            pb.move_to(cx + r * 0.65, cy - r * 0.65);
            pb.line_to(cx - r * 0.65, cy + r * 0.65);
        }
        VectorIcon::Plus => {
            pb.move_to(cx - r * 0.72, cy);
            pb.line_to(cx + r * 0.72, cy);
            pb.move_to(cx, cy - r * 0.72);
            pb.line_to(cx, cy + r * 0.72);
        }
        VectorIcon::Trash | VectorIcon::File | VectorIcon::Image | VectorIcon::Copy => {
            if let Some(doc) = SkRect::from_xywh(cx - r * 0.65, cy - r * 0.8, r * 1.3, r * 1.6) {
                pb.push_rect(doc);
            }
        }
        VectorIcon::ChevronLeft => {
            pb.move_to(cx + r * 0.35, cy - r * 0.65);
            pb.line_to(cx - r * 0.35, cy);
            pb.line_to(cx + r * 0.35, cy + r * 0.65);
        }
        VectorIcon::ChevronRight => {
            pb.move_to(cx - r * 0.35, cy - r * 0.65);
            pb.line_to(cx + r * 0.35, cy);
            pb.line_to(cx - r * 0.35, cy + r * 0.65);
        }
        VectorIcon::ChevronDown => {
            pb.move_to(cx - r * 0.65, cy - r * 0.35);
            pb.line_to(cx, cy + r * 0.35);
            pb.line_to(cx + r * 0.65, cy - r * 0.35);
        }
        VectorIcon::ChevronUp => {
            pb.move_to(cx - r * 0.65, cy + r * 0.35);
            pb.line_to(cx, cy - r * 0.35);
            pb.line_to(cx + r * 0.65, cy + r * 0.35);
        }
        VectorIcon::Sun => {
            pb.push_circle(cx, cy, r * 0.45);
            for k in 0..8 {
                #[allow(clippy::cast_precision_loss)]
                let a = (k as f32) * (TAU / 8.0);
                pb.move_to(cx + a.cos() * r * 0.65, cy + a.sin() * r * 0.65);
                pb.line_to(cx + a.cos() * r * 0.95, cy + a.sin() * r * 0.95);
            }
        }
        VectorIcon::Grid => {
            let s = r * 0.62;
            for &(ox, oy) in &[
                (-r * 0.72, -r * 0.72),
                (r * 0.1, -r * 0.72),
                (-r * 0.72, r * 0.1),
                (r * 0.1, r * 0.1),
            ] {
                if let Some(cell) = SkRect::from_xywh(cx + ox, cy + oy, s, s) {
                    pb.push_rect(cell);
                }
            }
        }
        VectorIcon::List => {
            for &oy in &[-r * 0.55, 0.0, r * 0.55] {
                pb.move_to(cx - r * 0.75, cy + oy);
                pb.line_to(cx + r * 0.75, cy + oy);
            }
        }
        VectorIcon::Columns | VectorIcon::Split => {
            for &ox in &[-r * 0.6, 0.0, r * 0.6] {
                pb.move_to(cx + ox, cy - r * 0.75);
                pb.line_to(cx + ox, cy + r * 0.75);
            }
        }
    }

    if let Some(path) = pb.finish() {
        pixmap.stroke_path(&path, &paint, &stroke, tx, None);
    }
}

fn draw_spectrum(pixmap: &mut Pixmap, rect: Rect, bars: &[f32; 12], color: Color, tx: Transform) {
    let count = bars.len() as f32;
    let gap = 2.0_f32;
    let bar_w = ((rect.width - gap * (count - 1.0)) / count).max(2.0);
    for (i, &level) in bars.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = rect.x + (i as f32) * (bar_w + gap);
        let h = (rect.height * level.clamp(0.08, 1.0)).max(2.0);
        let r = Rect {
            x,
            y: rect.y + rect.height - h,
            width: bar_w,
            height: h,
        };
        fill_rounded_rect(pixmap, r, 1.0, color, tx);
    }
}

fn draw_sparkline(
    pixmap: &mut Pixmap,
    rect: Rect,
    samples: &[f32],
    stroke_col: Color,
    tx: Transform,
) {
    if samples.len() < 2 {
        return;
    }
    let mut pb = PathBuilder::new();
    #[allow(clippy::cast_precision_loss)]
    let denom = (samples.len() - 1) as f32;
    for (i, &val) in samples.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = rect.x + (i as f32 / denom) * rect.width;
        let y = rect.y + rect.height - val.clamp(0.0, 1.0) * (rect.height - 4.0) - 2.0;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    if let Some(path) = pb.finish() {
        let stroke = Stroke {
            width: 2.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &color_paint(stroke_col), &stroke, tx, None);
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn draw_rgba_image(
    pixmap: &mut Pixmap,
    rect: Rect,
    img_w: u32,
    img_h: u32,
    rgba: &[u8],
    scale: f32,
) {
    if img_w == 0 || img_h == 0 || rgba.len() < (img_w as usize) * (img_h as usize) * 4 {
        return;
    }
    let Some(mut src_pix) = Pixmap::new(img_w, img_h) else {
        return;
    };
    let dst = src_pix.data_mut();
    for (s, d) in rgba.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = u16::from(s[3]);
        d[0] = ((u16::from(s[0]) * a) / 255) as u8;
        d[1] = ((u16::from(s[1]) * a) / 255) as u8;
        d[2] = ((u16::from(s[2]) * a) / 255) as u8;
        d[3] = s[3];
    }

    #[allow(clippy::cast_precision_loss)]
    let sx = (rect.width * scale) / (img_w as f32);
    #[allow(clippy::cast_precision_loss)]
    let sy = (rect.height * scale) / (img_h as f32);
    let img_tx = Transform::from_scale(sx, sy).post_translate(rect.x * scale, rect.y * scale);
    let paint = PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(0, 0, src_pix.as_ref(), &paint, img_tx, None);
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn draw_paper_grain(pixmap: &mut Pixmap, rect: Rect, opacity: f32, scale: f32) {
    let alpha = (opacity.clamp(0.0, 0.2) * 255.0).round() as u8;
    if alpha == 0 {
        return;
    }
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = ((rect.x * scale).floor() as i32).max(0);
    let y0 = ((rect.y * scale).floor() as i32).max(0);
    let x1 = (((rect.x + rect.width) * scale).ceil() as i32).min(pw);
    let y1 = (((rect.y + rect.height) * scale).ceil() as i32).min(ph);
    let pixels = pixmap.pixels_mut();

    for py in (y0..y1).step_by(2) {
        for px in (x0..x1).step_by(2) {
            let hash =
                ((px as u32).wrapping_mul(374_761_393)) ^ ((py as u32).wrapping_mul(668_265_263));
            if hash % 5 == 0 {
                let idx = (py as usize) * (pw as usize) + (px as usize);
                if let Some(dst) = pixels.get_mut(idx) {
                    *dst = blend_premul(*dst, 220, 234, 248, alpha);
                }
            }
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn draw_halftone(pixmap: &mut Pixmap, rect: Rect, opacity: f32, scale: f32) {
    let alpha = (opacity.clamp(0.0, 0.2) * 255.0).round() as u8;
    if alpha == 0 {
        return;
    }
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let x0 = ((rect.x * scale).floor() as i32).max(0);
    let y0 = ((rect.y * scale).floor() as i32).max(0);
    let x1 = (((rect.x + rect.width) * scale).ceil() as i32).min(pw);
    let y1 = (((rect.y + rect.height) * scale).ceil() as i32).min(ph);
    let step = ((8.0 * scale).round() as i32).max(4);
    let pixels = pixmap.pixels_mut();

    for py in (y0..y1).step_by(step as usize) {
        for px in (x0..x1).step_by(step as usize) {
            let idx = (py as usize) * (pw as usize) + (px as usize);
            if let Some(dst) = pixels.get_mut(idx) {
                *dst = blend_premul(*dst, 147, 201, 245, alpha);
            }
        }
    }
}

fn fill_rounded_rect(pixmap: &mut Pixmap, rect: Rect, radius: f32, color: Color, tx: Transform) {
    if let Some(path) = rounded_rect_path(rect, radius) {
        pixmap.fill_path(&path, &color_paint(color), FillRule::Winding, tx, None);
    }
}

fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    rect: Rect,
    radius: f32,
    width: f32,
    color: Color,
    tx: Transform,
) {
    let inset = width * 0.5;
    let r = Rect {
        x: rect.x + inset,
        y: rect.y + inset,
        width: (rect.width - width).max(0.0),
        height: (rect.height - width).max(0.0),
    };
    if let Some(path) = rounded_rect_path(r, (radius - inset).max(0.0)) {
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &color_paint(color), &stroke, tx, None);
    }
}

fn rounded_rect_path(rect: Rect, radius: f32) -> Option<tiny_skia::Path> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return None;
    }
    let r = radius.clamp(0.0, rect.width.min(rect.height) * 0.5);
    if r <= 0.25 {
        return PathBuilder::from_rect(SkRect::from_xywh(rect.x, rect.y, rect.width, rect.height)?)
            .into();
    }
    let mut pb = PathBuilder::new();
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;

    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    pb.quad_to(x1, y0, x1, y0 + r);
    pb.line_to(x1, y1 - r);
    pb.quad_to(x1, y1, x1 - r, y1);
    pb.line_to(x0 + r, y1);
    pb.quad_to(x0, y1, x0, y1 - r);
    pb.line_to(x0, y0 + r);
    pb.quad_to(x0, y0, x0 + r, y0);
    pb.close();
    pb.finish()
}

fn color_paint(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(SkColor::from_rgba8(color.r, color.g, color.b, color.a));
    paint.anti_alias = true;
    paint
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
fn blend_premul(
    dst: tiny_skia::PremultipliedColorU8,
    sr: u8,
    sg: u8,
    sb: u8,
    sa: u8,
) -> tiny_skia::PremultipliedColorU8 {
    let a = u16::from(sa);
    let inv_a = 255 - a;
    let sr_p = (u16::from(sr) * a) / 255;
    let sg_p = (u16::from(sg) * a) / 255;
    let sb_p = (u16::from(sb) * a) / 255;

    let r = (sr_p + (u16::from(dst.red()) * inv_a) / 255).min(255) as u8;
    let g = (sg_p + (u16::from(dst.green()) * inv_a) / 255).min(255) as u8;
    let b = (sb_p + (u16::from(dst.blue()) * inv_a) / 255).min(255) as u8;
    let out_a = (a + (u16::from(dst.alpha()) * inv_a) / 255).min(255) as u8;
    tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, out_a)
        .unwrap_or(tiny_skia::PremultipliedColorU8::TRANSPARENT)
}

#[cfg(test)]
mod tests {
    use super::{apply_transition_wipe, draw_snowflake, ComicCanvas};
    use crate::arena::{NodeStyle, UiTree, VectorIcon, WidgetContent};
    use crate::layout::compute_layout;
    use loom_core::config::TransitionKind;
    use loom_core::palette::Color;
    use tiny_skia::{Pixmap, Transform};

    #[test]
    fn renders_snowflake_and_panel_tree_to_non_empty_pixmap() {
        let mut tree = UiTree::new();
        let root = tree.add_node(
            NodeStyle {
                width: Some(160.0),
                height: Some(48.0),
                bg: Some(Color::rgb(12, 16, 24)),
                border: Some(Color::rgb(147, 201, 245)),
                border_width: 2.0,
                radius: 4.0,
                padding_x: 8.0,
                padding_y: 8.0,
                gap: 8.0,
                align_center: true,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let icon = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Icon {
                icon: VectorIcon::Snowflake,
                size: 28.0,
                color: Color::rgb(147, 201, 245),
            },
            None,
        );
        let label = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Text {
                text: "Loom".to_owned(),
                size: 14.0,
                color: Color::rgb(238, 244, 250),
                bold: true,
                mono: false,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(root, icon);
        tree.append_child(root, label);

        let layout = compute_layout(&tree, 160.0, 48.0);
        let mut canvas = ComicCanvas::default();
        let pixmap = canvas.render_tree(&tree, &layout.rects, 160, 48, 1.0);
        assert_eq!(pixmap.width(), 160);
        assert!(pixmap.data().iter().any(|&b| b != 0));

        let mut isolated = Pixmap::new(64, 64).expect("pixmap");
        draw_snowflake(
            &mut isolated,
            32.0,
            32.0,
            24.0,
            Color::rgb(147, 201, 245),
            Color::rgb(238, 244, 250),
            Color::rgb(223, 193, 128),
            Color::rgb(12, 16, 24),
            Transform::identity(),
        );
        assert!(isolated.data().iter().any(|&b| b != 0));
    }

    #[test]
    fn transition_wipe_blends_cleanly_at_midpoint() {
        let prev = vec![10_u8; 32 * 32 * 4];
        let mut next = Pixmap::new(32, 32).expect("pix");
        next.data_mut().fill(220);
        apply_transition_wipe(&mut next, &prev, TransitionKind::Diamond, 0.5);
        assert_eq!(next.data()[0], 10);
        let mid = (16 * 32 + 16) * 4;
        assert_eq!(next.data()[mid], 220);
    }
}
