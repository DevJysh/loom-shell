//! Visual Settings Studio (`Mod+Shift+S`) — every option illustrated with a live miniature
//! preview of what it changes.

#![allow(clippy::cast_precision_loss)]

use loom_core::config::AutoHideMode;
use loom_core::palette::{Color, Palette};
use loom_core::spring::MotionPreset;
use loom_core::{BarEdge, ThemeMode, VisualStyle};
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSpec};

use crate::state::{SettingsTab, ShellAppState};

/// Layer-shell spec for Visual Settings Studio.
#[must_use]
pub fn settings_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-settings".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        width: 820,
        height: 540,
        exclusive_zone: -1,
        margin: (0, 0, 0, 0),
        keyboard: KeyboardInteractivity::OnDemand,
        output_name: None,
    }
}

/// Builds the Visual Settings Studio [`UiTree`].
#[must_use]
pub fn build_settings_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let surface = s.color(&s.surface);
    let card = s.color(&s.surface_container);
    let card_hi = s.color(&s.surface_container_high);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let outline_var = s.color(&s.outline_variant);
    let shadow = s.color(&s.shadow);

    let pw = (width as f32 - 8.0).max(580.0);
    let ph =
        ((height as f32 - 8.0) * state.springs.panel_reveal.value().clamp(0.6, 1.0)).max(380.0);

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
            padding_x: 16.0,
            padding_y: 14.0,
            gap: 12.0,
            bg: Some(surface),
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

    // Header row.
    let hdr = tree.add_node(
        NodeStyle {
            width: Some(pw - 32.0),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::SpaceBetween,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let title_grp = tree.add_node(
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
    let title = label(&mut tree, "LOOM SETTINGS STUDIO", 14.0, gold, true, true);
    tree.append_child(title_grp, crest);
    tree.append_child(title_grp, title);

    let hdr_actions = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            gap: 8.0,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let save_btn = pill(
        &mut tree,
        "Save TOML",
        s.color(&s.primary_container),
        primary,
        text_col,
        "settings:save",
    );
    let close_btn = pill(&mut tree, "Close", card, outline, muted, "panel:close");
    tree.append_child(hdr_actions, save_btn);
    tree.append_child(hdr_actions, close_btn);

    tree.append_child(hdr, title_grp);
    tree.append_child(hdr, hdr_actions);
    tree.append_child(panel, hdr);

    // Body: Left Tab Rail + Right Illustrated Content.
    let body = tree.add_node(
        NodeStyle {
            width: Some(pw - 32.0),
            flex_grow: 1.0,
            direction: Direction::Row,
            gap: 14.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(panel, body);

    let rail_w = 172.0_f32;
    let rail = tree.add_node(
        NodeStyle {
            width: Some(rail_w),
            direction: Direction::Column,
            padding_x: 8.0,
            padding_y: 8.0,
            gap: 6.0,
            bg: Some(card),
            border: Some(outline_var),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    for (tab, title_str, act) in [
        (SettingsTab::Bar, "Bar & Dock", "settings:tab:bar"),
        (
            SettingsTab::StyleTheme,
            "Style & Theme",
            "settings:tab:style",
        ),
        (
            SettingsTab::Desktop,
            "Desktop Canvas",
            "settings:tab:desktop",
        ),
        (SettingsTab::Lockscreen, "Lockscreen", "settings:tab:lock"),
        (
            SettingsTab::Plugins,
            "Loom Hub Plugins",
            "settings:tab:plugins",
        ),
    ] {
        let active = state.settings_tab == tab;
        let item = tree.add_node(
            NodeStyle {
                width: Some(rail_w - 18.0),
                padding_x: 10.0,
                padding_y: 8.0,
                bg: Some(if active { card_hi } else { card }),
                border: Some(if active { primary } else { outline_var }),
                border_width: if active { 1.75 } else { 1.0 },
                radius: 3.0,
                underline: active.then_some((2.5, gold)),
                ..NodeStyle::default()
            },
            WidgetContent::Text {
                text: title_str.to_owned(),
                size: 12.0,
                color: if active { text_col } else { muted },
                bold: active,
                mono: false,
                display: false,
                align_center: false,
            },
            Some(act.to_owned()),
        );
        tree.append_child(rail, item);
    }
    tree.append_child(body, rail);

    let content_w = (pw - 46.0 - rail_w).max(360.0);
    let content = tree.add_node(
        NodeStyle {
            width: Some(content_w),
            direction: Direction::Column,
            gap: 12.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(body, content);

    match state.settings_tab {
        SettingsTab::Bar => {
            let hdr_txt = label(
                &mut tree,
                "BAR ANCHOR EDGE (LIVE SCHEMATIC)",
                10.5,
                gold,
                true,
                true,
            );
            tree.append_child(content, hdr_txt);

            let edge_row = tree.add_node(
                NodeStyle {
                    width: Some(content_w),
                    direction: Direction::Row,
                    gap: 10.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let mini_w = ((content_w - 30.0) / 4.0).max(96.0);
            for edge in [BarEdge::Top, BarEdge::Bottom, BarEdge::Left, BarEdge::Right] {
                let active = state.config.bar.primary.position == edge;
                let card_node = mini_bar_schematic(
                    &mut tree,
                    mini_w,
                    edge,
                    active,
                    card,
                    card_hi,
                    primary,
                    gold,
                    outline_var,
                    text_col,
                    muted,
                );
                tree.append_child(edge_row, card_node);
            }
            tree.append_child(content, edge_row);

            let vis_hdr = label(&mut tree, "VISIBILITY & DOCK", 10.5, gold, true, true);
            tree.append_child(content, vis_hdr);
            let opt_row = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            for (mode, name, act) in [
                (
                    AutoHideMode::AlwaysVisible,
                    "Always Visible",
                    "settings:autohide:always",
                ),
                (
                    AutoHideMode::AutoHide,
                    "Auto-Hide",
                    "settings:autohide:auto",
                ),
                (
                    AutoHideMode::SmartAutoHide,
                    "Smart Hide",
                    "settings:autohide:smart",
                ),
            ] {
                let active = state.config.bar.primary.auto_hide == mode;
                let b = pill(
                    &mut tree,
                    name,
                    if active { card_hi } else { card },
                    if active { primary } else { outline_var },
                    if active { text_col } else { muted },
                    act,
                );
                tree.append_child(opt_row, b);
            }
            let dock_on = state.config.shell.dock.enabled;
            let dock_b = pill(
                &mut tree,
                if dock_on {
                    "Bottom Dock: ON"
                } else {
                    "Bottom Dock: OFF"
                },
                if dock_on {
                    s.color(&s.primary_container)
                } else {
                    card
                },
                if dock_on { gold } else { outline_var },
                text_col,
                "settings:dock:toggle",
            );
            tree.append_child(opt_row, dock_b);
            tree.append_child(content, opt_row);
        }
        SettingsTab::StyleTheme => {
            let hdr_txt = label(
                &mut tree,
                "GLOBAL MATERIAL STYLE (LIVE PREVIEW)",
                10.5,
                gold,
                true,
                true,
            );
            tree.append_child(content, hdr_txt);

            let styles_row = tree.add_node(
                NodeStyle {
                    width: Some(content_w),
                    direction: Direction::Row,
                    gap: 10.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let sw = ((content_w - 30.0) / 4.0).max(96.0);
            for (st, title_str, sbw, srad, sgrain) in [
                (VisualStyle::LigneClaire, "Ligne Claire", 2.2, 2.0, 0.04),
                (VisualStyle::NocturneInk, "Nocturne Ink", 2.8, 1.5, 0.02),
                (VisualStyle::WashiPaper, "Washi Paper", 1.8, 3.0, 0.06),
                (VisualStyle::QuietGlass, "Quiet Glass", 1.0, 8.0, 0.0),
            ] {
                let active = state.config.shell.shell.style == st;
                let preview = tree.add_node(
                    NodeStyle {
                        width: Some(sw),
                        height: Some(86.0),
                        direction: Direction::Column,
                        justify: Justify::SpaceBetween,
                        padding_x: 8.0,
                        padding_y: 8.0,
                        bg: Some(if active { card_hi } else { card }),
                        border: Some(if active { primary } else { outline }),
                        border_width: sbw,
                        radius: srad,
                        shadow: (st != VisualStyle::QuietGlass).then_some((3.0, 3.0, shadow)),
                        paper_grain: sgrain,
                        underline: active.then_some((2.5, gold)),
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    Some(format!("settings:style:{}", st.as_str())),
                );
                let l1 = label(&mut tree, title_str, 11.5, text_col, true, false);
                let l2 = label(
                    &mut tree,
                    &format!("{sbw}px / r{srad}"),
                    10.0,
                    muted,
                    false,
                    true,
                );
                tree.append_child(preview, l1);
                tree.append_child(preview, l2);
                tree.append_child(styles_row, preview);
            }
            tree.append_child(content, styles_row);

            let pal_hdr = label(&mut tree, "PALETTE & POLARITY", 10.5, gold, true, true);
            tree.append_child(content, pal_hdr);
            let pal_row = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            for p_name in Palette::discover_names().into_iter().take(4) {
                let active = state
                    .config
                    .theme
                    .theme
                    .palette
                    .eq_ignore_ascii_case(&p_name);
                let b = pill(
                    &mut tree,
                    &p_name,
                    if active { card_hi } else { card },
                    if active { primary } else { outline_var },
                    if active { text_col } else { muted },
                    &format!("settings:palette:{p_name}"),
                );
                tree.append_child(pal_row, b);
            }
            let dark_mode = state.config.theme.theme.mode == ThemeMode::Dark;
            let mode_b = pill(
                &mut tree,
                if dark_mode {
                    "Mode: Dark"
                } else {
                    "Mode: Light"
                },
                card_hi,
                gold,
                gold,
                "settings:mode:toggle",
            );
            tree.append_child(pal_row, mode_b);
            tree.append_child(content, pal_row);

            let mot_hdr = label(&mut tree, "MOTION CURVE", 10.5, gold, true, true);
            tree.append_child(content, mot_hdr);
            let mot_row = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            for (preset, name, act) in [
                (MotionPreset::Calm, "Calm Spring", "settings:motion:calm"),
                (MotionPreset::Snappy, "Snappy", "settings:motion:snappy"),
                (
                    MotionPreset::Instant,
                    "Reduced Motion",
                    "settings:motion:instant",
                ),
            ] {
                let active = state.config.shell.motion.preset == preset;
                let b = pill(
                    &mut tree,
                    name,
                    if active { card_hi } else { card },
                    if active { primary } else { outline_var },
                    if active { text_col } else { muted },
                    act,
                );
                tree.append_child(mot_row, b);
            }
            tree.append_child(content, mot_row);
        }
        SettingsTab::Desktop => {
            let hdr_txt = label(
                &mut tree,
                "DESKTOP CANVAS & BUSY-REGION PLACEMENT",
                10.5,
                gold,
                true,
                true,
            );
            tree.append_child(content, hdr_txt);
            let row = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let enabled_btn = pill(
                &mut tree,
                if state.config.desktop.enabled {
                    "Canvas: Enabled"
                } else {
                    "Canvas: Disabled"
                },
                card_hi,
                primary,
                text_col,
                "settings:desktop:toggle",
            );
            let edit_btn = pill(
                &mut tree,
                if state.desktop_edit_mode {
                    "Exit Edit Mode"
                } else {
                    "Enter Edit Mode"
                },
                card,
                gold,
                gold,
                "toggle:desktop-edit",
            );
            let calm_btn = pill(
                &mut tree,
                "Snap Widgets to Calmest Wallpaper Zone",
                card,
                outline,
                primary,
                "desktop:snap-calm",
            );
            tree.append_child(row, enabled_btn);
            tree.append_child(row, edit_btn);
            tree.append_child(row, calm_btn);
            tree.append_child(content, row);
        }
        SettingsTab::Lockscreen => {
            let hdr_txt = label(
                &mut tree,
                "CALM LOCKSCREEN (ext-session-lock-v1)",
                10.5,
                gold,
                true,
                true,
            );
            tree.append_child(content, hdr_txt);
            let row = tree.add_node(
                NodeStyle {
                    direction: Direction::Row,
                    gap: 8.0,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let suspend_b = pill(
                &mut tree,
                if state.config.lockscreen.lock_before_suspend {
                    "Lock Before Suspend: ON"
                } else {
                    "Lock Before Suspend: OFF"
                },
                card_hi,
                primary,
                text_col,
                "settings:lock:suspend-toggle",
            );
            let media_b = pill(
                &mut tree,
                if state.config.lockscreen.show_media {
                    "Lock Media Card: ON"
                } else {
                    "Lock Media Card: OFF"
                },
                card,
                outline,
                text_col,
                "settings:lock:media-toggle",
            );
            let test_lock = pill(
                &mut tree,
                "Test Lockscreen Now",
                s.color(&s.primary_container),
                gold,
                gold,
                "session:lock",
            );
            tree.append_child(row, suspend_b);
            tree.append_child(row, media_b);
            tree.append_child(row, test_lock);
            tree.append_child(content, row);
        }
        SettingsTab::Plugins => {
            let hdr_txt = label(
                &mut tree,
                "SANDBOXED LUAU PLUGINS (~/.config/loom/plugins)",
                10.5,
                gold,
                true,
                true,
            );
            tree.append_child(content, hdr_txt);
            let reload_btn = pill(
                &mut tree,
                "Hot-Reload All Plugins",
                card_hi,
                primary,
                primary,
                "settings:plugins:reload",
            );
            tree.append_child(content, reload_btn);

            if state.plugin_host.plugins.is_empty() {
                let empty = label(
                    &mut tree,
                    "No Hub plugins installed yet. Place plugin folders with plugin.toml + main.luau in ~/.config/loom/plugins/.",
                    11.5,
                    muted,
                    false,
                    false,
                );
                tree.append_child(content, empty);
            } else {
                for p in &state.plugin_host.plugins {
                    let row = tree.add_node(
                        NodeStyle {
                            width: Some(content_w),
                            padding_x: 10.0,
                            padding_y: 8.0,
                            direction: Direction::Row,
                            justify: Justify::SpaceBetween,
                            bg: Some(card),
                            border: Some(outline_var),
                            border_width: 1.5,
                            radius: 3.0,
                            ..NodeStyle::default()
                        },
                        WidgetContent::Container,
                        None,
                    );
                    let id_n = label(
                        &mut tree,
                        &format!("{} ({})", p.manifest.id, p.manifest.version),
                        12.0,
                        text_col,
                        true,
                        true,
                    );
                    let st_n = label(
                        &mut tree,
                        &format!("{:?}", p.status),
                        11.0,
                        gold,
                        false,
                        true,
                    );
                    tree.append_child(row, id_n);
                    tree.append_child(row, st_n);
                    tree.append_child(content, row);
                }
            }
        }
    }

    tree
}

#[allow(clippy::too_many_arguments)]
fn mini_bar_schematic(
    tree: &mut UiTree,
    width: f32,
    edge: BarEdge,
    active: bool,
    bg: Color,
    bg_hi: Color,
    primary: Color,
    gold: Color,
    outline: Color,
    text_col: Color,
    muted: Color,
) -> NodeId {
    let card = tree.add_node(
        NodeStyle {
            width: Some(width),
            height: Some(92.0),
            direction: Direction::Column,
            align_center: true,
            justify: Justify::SpaceBetween,
            padding_x: 8.0,
            padding_y: 8.0,
            bg: Some(if active { bg_hi } else { bg }),
            border: Some(if active { primary } else { outline }),
            border_width: if active { 2.0 } else { 1.25 },
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some(format!("settings:bar-edge:{}", edge.as_str())),
    );

    // Mini screen box showing bar positioned on that edge!
    let screen = tree.add_node(
        NodeStyle {
            width: Some((width - 20.0).max(60.0)),
            height: Some(48.0),
            direction: if edge.is_vertical() {
                Direction::Row
            } else {
                Direction::Column
            },
            justify: match edge {
                BarEdge::Top | BarEdge::Left => Justify::Start,
                BarEdge::Bottom | BarEdge::Right => Justify::End,
            },
            padding_x: 3.0,
            padding_y: 3.0,
            bg: Some(Color::rgb(8, 11, 18)),
            border: Some(outline),
            border_width: 1.25,
            radius: 2.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let mini_bar = tree.add_node(
        NodeStyle {
            width: Some(if edge.is_vertical() {
                8.0
            } else {
                (width - 28.0).max(52.0)
            }),
            height: Some(if edge.is_vertical() { 40.0 } else { 8.0 }),
            bg: Some(if active { gold } else { primary }),
            radius: 1.5,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(screen, mini_bar);

    let lbl = label(
        tree,
        &edge.as_str().to_ascii_uppercase(),
        11.0,
        if active { text_col } else { muted },
        active,
        true,
    );
    tree.append_child(card, screen);
    tree.append_child(card, lbl);
    card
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

fn label(tree: &mut UiTree, text: &str, size: f32, color: Color, bold: bool, mono: bool) -> NodeId {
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
