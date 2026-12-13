//! Wallpaper browser, transition selector, and OKLCH dynamic palette extractor (`Mod+Shift+Return`).

#![allow(clippy::cast_precision_loss)]

use std::sync::Arc;

use loom_core::config::TransitionKind;
use loom_core::palette::Color;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSpec};

use crate::state::ShellAppState;

/// Layer-shell spec for the Wallpaper Selector overlay.
#[must_use]
pub fn wallpaper_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-wallpaper".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP,
        width: 740,
        height: 460,
        exclusive_zone: -1,
        margin: (58, 12, 12, 12),
        keyboard: KeyboardInteractivity::OnDemand,
        output_name: None,
    }
}

/// Builds the comic Wallpaper Selector [`UiTree`].
#[must_use]
pub fn build_wallpaper_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.surface);
    let card = s.color(&s.surface_container);
    let card_hi = s.color(&s.surface_container_high);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let outline_var = s.color(&s.outline_variant);
    let shadow = s.color(&s.shadow);

    let pw = (width as f32 - 8.0).max(520.0);
    let ph =
        ((height as f32 - 8.0) * state.springs.panel_reveal.value().clamp(0.6, 1.0)).max(320.0);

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
            width: Some(pw),
            height: Some(ph),
            direction: Direction::Column,
            padding_x: 14.0,
            padding_y: 12.0,
            gap: 10.0,
            bg: Some(bg),
            border: Some(primary),
            border_width: bw,
            radius: radius.max(3.0),
            shadow: (shadow_scale > 0.1).then_some((
                4.0 * shadow_scale,
                4.0 * shadow_scale,
                shadow,
            )),
            paper_grain: grain,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(outer, panel);

    // Header + Transition Picker.
    let hdr = tree.add_node(
        NodeStyle {
            width: Some(pw - 28.0),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::SpaceBetween,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let hdr_lbl = tree.add_node(
        NodeStyle::default(),
        WidgetContent::Text {
            text: "WALLPAPERS & OKLCH PALETTE".to_owned(),
            size: 12.5,
            color: gold,
            bold: true,
            mono: true,
            display: false,
            align_center: false,
        },
        None,
    );
    let trans_row = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            gap: 6.0,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    for (tr, name, act) in [
        (TransitionKind::InkWash, "InkWash", "wall:tr:ink-wash"),
        (TransitionKind::PageWipe, "Wipe", "wall:tr:page-wipe"),
        (TransitionKind::Diamond, "Diamond", "wall:tr:diamond"),
        (TransitionKind::Melt, "Melt", "wall:tr:melt"),
    ] {
        let active = state.config.theme.theme.wallpaper_transition == tr;
        let b = pill(
            &mut tree,
            name,
            if active { card_hi } else { card },
            if active { primary } else { outline_var },
            if active { text_col } else { muted },
            act,
        );
        tree.append_child(trans_row, b);
    }
    tree.append_child(hdr, hdr_lbl);
    tree.append_child(hdr, trans_row);
    tree.append_child(panel, hdr);

    // Thumbnail grid.
    let grid = tree.add_node(
        NodeStyle {
            width: Some(pw - 28.0),
            flex_grow: 1.0,
            direction: Direction::Column,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(panel, grid);

    if state.wallpaper_thumbs.is_empty() {
        let empty = tree.add_node(
            NodeStyle {
                padding_x: 12.0,
                padding_y: 16.0,
                bg: Some(card),
                border: Some(outline_var),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Text {
                text: "No wallpapers found in ~/Pictures/Wallpapers or ~/Pictures.".to_owned(),
                size: 12.5,
                color: muted,
                bold: false,
                mono: false,
                display: false,
                align_center: false,
            },
            None,
        );
        tree.append_child(grid, empty);
    } else {
        let card_w = ((pw - 52.0) / 4.0).max(120.0);
        for (chunk_idx, chunk) in state.wallpaper_thumbs.chunks(4).take(2).enumerate() {
            let row = tree.add_node(
                NodeStyle {
                    width: Some(pw - 28.0),
                    direction: Direction::Row,
                    gap: 8.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            for (local_i, (path, thumb)) in chunk.iter().enumerate() {
                let idx = chunk_idx * 4 + local_i;
                let sel = idx == state.wallpaper_cursor;
                let cell = tree.add_node(
                    NodeStyle {
                        width: Some(card_w),
                        height: Some(138.0),
                        direction: Direction::Column,
                        align_center: true,
                        justify: Justify::SpaceBetween,
                        padding_x: 6.0,
                        padding_y: 6.0,
                        gap: 6.0,
                        bg: Some(if sel { card_hi } else { card }),
                        border: Some(if sel { gold } else { outline }),
                        border_width: if sel { 2.0 } else { 1.25 },
                        radius: 3.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    Some(format!("wall:pick:{idx}")),
                );
                if let Some(img) = thumb {
                    let pic = tree.add_node(
                        NodeStyle {
                            width: Some(card_w - 14.0),
                            height: Some(92.0),
                            ..NodeStyle::default()
                        },
                        WidgetContent::RgbaImage {
                            width: img.width,
                            height: img.height,
                            rgba: Arc::new(img.rgba.clone()),
                        },
                        None,
                    );
                    tree.append_child(cell, pic);
                } else {
                    let ic = tree.add_node(
                        NodeStyle::default(),
                        WidgetContent::Icon {
                            icon: VectorIcon::Image,
                            size: 36.0,
                            color: primary,
                        },
                        None,
                    );
                    tree.append_child(cell, ic);
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("wallpaper");
                let nm = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Text {
                        text: name.chars().take(16).collect(),
                        size: 10.5,
                        color: if sel { text_col } else { muted },
                        bold: sel,
                        mono: false,
                        display: false,
                        align_center: true,
                    },
                    None,
                );
                tree.append_child(cell, nm);
                tree.append_child(row, cell);
            }
            tree.append_child(grid, row);
        }
    }

    // Footer Actions.
    let footer = tree.add_node(
        NodeStyle {
            width: Some(pw - 28.0),
            direction: Direction::Row,
            justify: Justify::SpaceBetween,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let hint = tree.add_node(
        NodeStyle::default(),
        WidgetContent::Text {
            text: "Click thumbnail to preview  ·  Syncs Niri, Ghostty & GTK".to_owned(),
            size: 11.0,
            color: muted,
            bold: false,
            mono: true,
            display: false,
            align_center: false,
        },
        None,
    );
    let btns = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            gap: 8.0,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let extract_b = pill(
        &mut tree,
        "Apply + Extract OKLCH Theme",
        s.color(&s.primary_container),
        gold,
        gold,
        "wall:apply-oklch",
    );
    let apply_b = pill(
        &mut tree,
        "Apply Wallpaper",
        card_hi,
        primary,
        text_col,
        "wall:apply",
    );
    let close_b = pill(&mut tree, "Close", card, outline, muted, "panel:close");
    tree.append_child(btns, extract_b);
    tree.append_child(btns, apply_b);
    tree.append_child(btns, close_b);
    tree.append_child(footer, hint);
    tree.append_child(footer, btns);
    tree.append_child(panel, footer);

    tree
}

fn pill(
    tree: &mut UiTree,
    text: &str,
    bg: Color,
    border: Color,
    fg: Color,
    action: &str,
) -> NodeId {
    tree.add_node(
        NodeStyle {
            padding_x: 10.0,
            padding_y: 6.0,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Text {
            text: text.to_owned(),
            size: 11.5,
            color: fg,
            bold: true,
            mono: false,
            display: false,
            align_center: true,
        },
        Some(action.to_owned()),
    )
}
