//! Background Desktop Canvas (`Layer::Background`) with 16px grid, built-in comic widgets,
//! wallpaper busy-region calm-zone analysis, and sandboxed Luau plugins.

#![allow(clippy::cast_precision_loss)]

use chrono::Local;
use loom_accel::media::MediaPlaybackStatus;
use loom_core::palette::Color;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::sandbox::PluginContext;
use loom_qs::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSpec};

use crate::state::ShellAppState;

/// Layer-shell spec for the per-output background Desktop Canvas.
#[must_use]
pub fn desktop_canvas_spec(output_name: &str) -> LayerSpec {
    LayerSpec {
        namespace: "loom-desktop".to_owned(),
        layer: Layer::Background,
        anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
        width: 0,
        height: 0,
        exclusive_zone: -1,
        margin: (0, 0, 0, 0),
        keyboard: KeyboardInteractivity::None,
        output_name: Some(output_name.to_owned()),
    }
}

/// Builds the background Desktop Canvas [`UiTree`], including Chronicle Clock, Telemetry Strip,
/// Media Deck, Edit Mode grid/calm-zone indicators, and any loaded sandboxed Luau widgets.
#[must_use]
pub fn build_desktop_tree(state: &mut ShellAppState, width: u32, height: u32) -> UiTree {
    let wall_frame = state.ensure_wallpaper_frame(width, height);
    let wall_scrim = wall_frame
        .as_ref()
        .map(|_| match state.config.theme.theme.mode {
            loom_core::ThemeMode::Dark => Color::rgba(12, 16, 24, 38),
            loom_core::ThemeMode::Light => Color::rgba(244, 248, 252, 42),
        });

    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.background);
    let surface = s.color(&s.surface);
    let card = s.color(&s.surface_container);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let outline_var = s.color(&s.outline_variant);
    let shadow = s.color(&s.shadow);

    let root = tree.add_node(
        NodeStyle {
            width: Some(width as f32),
            height: Some(height as f32),
            direction: Direction::Column,
            padding_x: 42.0,
            padding_y: 66.0,
            gap: 14.0,
            bg: Some(bg),
            bg_image: wall_frame,
            bg_scrim: wall_scrim,
            paper_grain: grain * 0.65,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let snap = state.accel.snapshot.read().ok();
    let sys = snap.as_ref().map(|g| g.sysmon.clone()).unwrap_or_default();
    let media = snap.as_ref().map(|g| g.media.clone()).unwrap_or_default();
    let audio = snap.as_ref().map(|g| g.audio.clone()).unwrap_or_default();
    let busy_grid = snap
        .as_ref()
        .map(|g| g.busy_grid.clone())
        .unwrap_or_default();
    let (calm_c, calm_r) = busy_grid.calmest_region(3, 3);
    drop(snap);

    if state.desktop_edit_mode {
        let edit_banner = tree.add_node(
            NodeStyle {
                width: Some(400.0),
                padding_x: 12.0,
                padding_y: 8.0,
                direction: Direction::Row,
                justify: Justify::SpaceBetween,
                align_center: true,
                bg: Some(s.color(&s.primary_container)),
                border: Some(gold),
                border_width: 2.0,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let msg = txt(
            &mut tree,
            &format!("EDIT GRID 16px  ·  CALM ZONE ({calm_c}, {calm_r})"),
            11.0,
            gold,
            true,
            true,
        );
        let done_b = tree.add_node(
            NodeStyle {
                padding_x: 8.0,
                padding_y: 4.0,
                bg: Some(surface),
                border: Some(primary),
                border_width: 1.5,
                radius: 2.0,
                ..NodeStyle::default()
            },
            WidgetContent::Text {
                text: "Done".to_owned(),
                size: 10.5,
                color: primary,
                bold: true,
                mono: false,
                display: false,
                align_center: true,
            },
            Some("toggle:desktop-edit".to_owned()),
        );
        tree.append_child(edit_banner, msg);
        tree.append_child(edit_banner, done_b);
        tree.append_child(root, edit_banner);
    }

    let widget_w = 396.0_f32;
    let card_shadow =
        (shadow_scale > 0.1).then_some((4.0 * shadow_scale, 4.0 * shadow_scale, shadow));

    for placement in &state.config.desktop.widgets {
        if !placement.enabled {
            continue;
        }
        match placement.kind.as_str() {
            "chronicle-clock" => {
                let now = Local::now();
                let hhmm = now.format("%H:%M").to_string();
                let date_line = now
                    .format("%A  ·  %d %b %Y")
                    .to_string()
                    .to_ascii_uppercase();

                let box_node = tree.add_node(
                    NodeStyle {
                        width: Some(widget_w),
                        direction: Direction::Column,
                        padding_x: 16.0,
                        padding_y: 14.0,
                        gap: 8.0,
                        bg: Some(surface),
                        border: Some(primary),
                        border_width: bw,
                        radius,
                        shadow: card_shadow,
                        paper_grain: grain,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                let masthead = tree.add_node(
                    NodeStyle {
                        width: Some(widget_w - 32.0),
                        direction: Direction::Row,
                        align_center: true,
                        gap: 10.0,
                        padding_x: 10.0,
                        padding_y: 6.0,
                        bg: Some(card),
                        border: Some(outline_var),
                        border_width: 1.5,
                        radius: 2.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                let crest = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Snowflake,
                        size: 26.0,
                        color: primary,
                    },
                    None,
                );
                let mast_text = tree.add_node(
                    NodeStyle {
                        direction: Direction::Column,
                        gap: 1.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                let m1 = txt(
                    &mut tree,
                    "LOOM CHRONICLE  ·  WINTER PALACE",
                    10.0,
                    gold,
                    true,
                    true,
                );
                let m2 = txt(&mut tree, &date_line, 11.0, muted, true, false);
                tree.append_child(mast_text, m1);
                tree.append_child(mast_text, m2);
                tree.append_child(masthead, crest);
                tree.append_child(masthead, mast_text);

                let big_clock = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Text {
                        text: hhmm,
                        size: 56.0,
                        color: text_col,
                        bold: true,
                        mono: false,
                        display: true,
                        align_center: false,
                    },
                    None,
                );
                let motto = txt(
                    &mut tree,
                    "\"Stillness before motion — winter leaves only clarity.\"",
                    11.0,
                    muted,
                    false,
                    false,
                );
                tree.append_child(box_node, masthead);
                tree.append_child(box_node, big_clock);
                tree.append_child(box_node, motto);
                tree.append_child(root, box_node);
            }
            "telemetry" => {
                let box_node = tree.add_node(
                    NodeStyle {
                        width: Some(widget_w),
                        direction: Direction::Column,
                        padding_x: 16.0,
                        padding_y: 12.0,
                        gap: 8.0,
                        bg: Some(surface),
                        border: Some(outline),
                        border_width: bw,
                        radius,
                        shadow: card_shadow,
                        halftone: 0.03,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    None,
                );
                let hdr = txt(&mut tree, "SYSTEM TELEMETRY", 10.5, gold, true, true);
                let spark = tree.add_node(
                    NodeStyle {
                        width: Some(widget_w - 32.0),
                        height: Some(38.0),
                        ..NodeStyle::default()
                    },
                    WidgetContent::Sparkline {
                        samples: state.cpu_history.iter().copied().collect(),
                        stroke: primary,
                    },
                    None,
                );
                let temp = sys
                    .cpu_temp_celsius
                    .map_or_else(|| "-".to_owned(), |t| format!("{t:.0}°C"));
                let stats_line = txt(
                    &mut tree,
                    &format!(
                        "CPU {:.0}% ({temp})   ·   RAM {}/{} MiB",
                        sys.cpu_percent, sys.memory_used_mib, sys.memory_total_mib
                    ),
                    11.5,
                    text_col,
                    true,
                    true,
                );
                tree.append_child(box_node, hdr);
                tree.append_child(box_node, spark);
                tree.append_child(box_node, stats_line);
                tree.append_child(root, box_node);
            }
            "media-deck" => {
                let box_node = tree.add_node(
                    NodeStyle {
                        width: Some(widget_w),
                        direction: Direction::Column,
                        padding_x: 16.0,
                        padding_y: 12.0,
                        gap: 8.0,
                        bg: Some(surface),
                        border: Some(outline),
                        border_width: bw,
                        radius,
                        shadow: card_shadow,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    Some("media:play-pause".to_owned()),
                );
                let status_str = match media.status {
                    MediaPlaybackStatus::Playing => "PLAYING",
                    MediaPlaybackStatus::Paused => "PAUSED",
                    MediaPlaybackStatus::Stopped => "STANDBY",
                };
                let hdr = txt(
                    &mut tree,
                    &format!("MEDIA DECK  //  {status_str}"),
                    10.5,
                    gold,
                    true,
                    true,
                );
                let track = if media.title.is_empty() {
                    "Quiet standby — start a player to visualize".to_owned()
                } else {
                    media.title.clone()
                };
                let trk_node = txt(&mut tree, &track, 12.5, text_col, true, false);
                let spec = tree.add_node(
                    NodeStyle {
                        width: Some(widget_w - 32.0),
                        height: Some(22.0),
                        ..NodeStyle::default()
                    },
                    WidgetContent::Spectrum {
                        bars: audio.spectrum,
                        color: primary,
                    },
                    None,
                );
                tree.append_child(box_node, hdr);
                tree.append_child(box_node, trk_node);
                tree.append_child(box_node, spec);
                tree.append_child(root, box_node);
            }
            _ => {}
        }
    }

    // Evaluate any sandboxed Luau Desktop/Bar plugins cleanly.
    let p_ctx = PluginContext {
        time: Local::now().format("%H:%M").to_string(),
        date: Local::now().format("%A, %d %b").to_string(),
        workspace: "1".to_owned(),
        cpu_percent: sys.cpu_percent,
        memory_percent: if sys.memory_total_mib > 0 {
            (sys.memory_used_mib as f32 / sys.memory_total_mib as f32) * 100.0
        } else {
            0.0
        },
        media_title: media.title,
        media_artist: media.artists.join(", "),
        primary_hex: state.scheme.primary.clone(),
        secondary_hex: state.scheme.secondary.clone(),
        on_surface_hex: state.scheme.on_surface.clone(),
    };
    for plugin in &mut state.plugin_host.plugins {
        if let Some(p_node) = plugin.render_into(&p_ctx, &state.scheme, &mut tree, widget_w, 120.0)
        {
            tree.append_child(root, p_node);
        }
    }

    tree
}

fn txt(tree: &mut UiTree, text: &str, size: f32, color: Color, bold: bool, mono: bool) -> NodeId {
    tree.add_node(
        NodeStyle::default(),
        WidgetContent::Text {
            text: text.to_owned(),
            size,
            color,
            bold,
            mono,
            display: false,
            align_center: false,
        },
        None,
    )
}
