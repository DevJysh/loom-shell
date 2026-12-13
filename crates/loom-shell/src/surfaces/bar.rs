//! Segmented Ligne Claire comic bar (matching `assets/bar-preview.svg`) and optional dock.

#![allow(clippy::cast_precision_loss)]

use chrono::Local;
use loom_core::config::AutoHideMode;
use loom_core::palette::Color;
use loom_core::BarEdge;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSpec};

use crate::state::ShellAppState;

/// Computes the `zwlr_layer_shell_v1` geometry spec for an output's primary bar.
#[must_use]
pub fn bar_layer_spec(state: &ShellAppState, output_name: &str, visible: bool) -> LayerSpec {
    let cfg = state.config.bar_for_output(output_name);
    let thickness = if visible { cfg.thickness } else { 4 };
    let (anchor, width, height, margin) = match cfg.position {
        BarEdge::Top => (
            Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
            0,
            thickness + 6,
            (cfg.margin_edge, cfg.margin_ends, 0, cfg.margin_ends),
        ),
        BarEdge::Bottom => (
            Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            0,
            thickness + 6,
            (0, cfg.margin_ends, cfg.margin_edge, cfg.margin_ends),
        ),
        BarEdge::Left => (
            Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM,
            thickness + 6,
            0,
            (cfg.margin_ends, 0, cfg.margin_ends, cfg.margin_edge),
        ),
        BarEdge::Right => (
            Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM,
            thickness + 6,
            0,
            (cfg.margin_ends, cfg.margin_edge, cfg.margin_ends, 0),
        ),
    };

    #[allow(clippy::cast_possible_wrap)]
    let exclusive = if cfg.reserve_space && cfg.auto_hide == AutoHideMode::AlwaysVisible {
        (thickness as i32) + cfg.margin_edge
    } else {
        0
    };

    LayerSpec {
        namespace: "loom-bar".to_owned(),
        layer: Layer::Top,
        anchor,
        width,
        height,
        exclusive_zone: exclusive,
        margin,
        keyboard: KeyboardInteractivity::None,
        output_name: Some(output_name.to_owned()),
    }
}

/// Computes the `zwlr_layer_shell_v1` spec for the optional auto-hiding bottom/edge app dock.
#[must_use]
pub fn dock_layer_spec(state: &ShellAppState, output_name: &str) -> LayerSpec {
    let pos = state.config.shell.dock.position;
    let anchor = match pos {
        BarEdge::Bottom => Anchor::BOTTOM,
        BarEdge::Top => Anchor::TOP,
        BarEdge::Left => Anchor::LEFT,
        BarEdge::Right => Anchor::RIGHT,
    };
    let count = u32::try_from(state.config.shell.dock.pinned_apps.len().max(3)).unwrap_or(8);
    let (w, h) = if pos.is_vertical() {
        (52, count * 42 + 16)
    } else {
        (count * 44 + 20, 50)
    };
    LayerSpec {
        namespace: "loom-dock".to_owned(),
        layer: Layer::Top,
        anchor,
        width: w,
        height: h,
        exclusive_zone: 0,
        margin: (8, 8, 8, 8),
        keyboard: KeyboardInteractivity::None,
        output_name: Some(output_name.to_owned()),
    }
}

/// Builds the segmented comic bar `UiTree` for logical `(width, height)`.
#[must_use]
pub fn build_bar_tree(state: &ShellAppState, width: u32, height: u32, visible: bool) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let bar_cfg = &state.config.bar.primary;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();

    let bg = s.color(&s.background);
    let cap_bg = s.color(&s.surface_container);
    let cap_hi = s.color(&s.primary_container);
    let outline = s.color(&s.outline);
    let outline_var = s.color(&s.outline_variant);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let tertiary = s.color(&s.tertiary);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let error = s.color(&s.error);
    let shadow = s.color(&s.shadow);

    if !visible {
        // Subtle 4px edge reveal strip for auto-hide hover detection.
        let _strip = tree.add_node(
            NodeStyle {
                width: Some(width as f32),
                height: Some(height as f32),
                bg: Some(primary.with_alpha(95)),
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some("bar:reveal".to_owned()),
        );
        return tree;
    }

    let is_vert = bar_cfg.position.is_vertical();
    let frame_w = (width as f32 - 4.0).max(40.0);
    let frame_h = (height as f32 - 4.0).max(34.0);

    let outer = tree.add_node(
        NodeStyle {
            width: Some(width as f32),
            height: Some(height as f32),
            padding_x: 2.0,
            padding_y: 2.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let frame = tree.add_node(
        NodeStyle {
            width: Some(frame_w),
            height: Some(frame_h),
            direction: if is_vert {
                Direction::Column
            } else {
                Direction::Row
            },
            align_center: true,
            justify: Justify::SpaceBetween,
            padding_x: bar_cfg.padding as f32,
            padding_y: 4.0,
            gap: bar_cfg.widget_spacing as f32,
            bg: Some(bg),
            border: Some(outline),
            border_width: bw,
            radius: radius.max(bar_cfg.radius),
            shadow: (bar_cfg.contact_shadow && shadow_scale > 0.1).then_some((
                bar_cfg.shadow_offset_x * shadow_scale,
                bar_cfg.shadow_offset_y * shadow_scale,
                shadow,
            )),
            paper_grain: grain,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(outer, frame);

    let snap = state.accel.snapshot.read().ok();
    let active_win = snap
        .as_ref()
        .and_then(|g| g.niri.focused_window())
        .and_then(|w| w.app_id.clone().or_else(|| w.title.clone()))
        .unwrap_or_else(|| "Desktop".to_owned());
    let media_title = snap
        .as_ref()
        .map(|g| g.media.title.clone())
        .filter(|t| !t.is_empty());
    let updates_count = snap.as_ref().map_or(0, |g| g.sysmon.updates_available);
    let vol_pct = snap.as_ref().map_or(60, |g| g.audio.volume_percent);
    let muted_flag = snap.as_ref().is_some_and(|g| g.audio.muted);
    let wifi_ssid = snap.as_ref().and_then(|g| g.sysmon.wifi_ssid.clone());
    let net_ok = snap.as_ref().is_some_and(|g| g.sysmon.network_connected);
    let bat_pct = snap.as_ref().and_then(|g| g.sysmon.battery_percent);
    let bat_chg = snap.as_ref().is_some_and(|g| g.sysmon.battery_charging);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cpu_pct = snap.as_ref().map_or(0_u8, |g| {
        g.sysmon.cpu_percent.round().clamp(0.0, 100.0) as u8
    });
    let night_light = snap.as_ref().is_some_and(|g| g.night_light);
    let notif_count = state.accel.notifications.read().map_or(0, |n| n.len());

    let cap_bw = bar_cfg.capsule_border_width;
    let cap_shadow = bar_cfg.contact_shadow.then_some((1.5, 1.5, shadow));

    // ══════════ START CLUSTER ══════════
    let start_cluster = tree.add_node(
        NodeStyle {
            direction: if is_vert {
                Direction::Column
            } else {
                Direction::Row
            },
            align_center: true,
            gap: bar_cfg.widget_spacing as f32,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(frame, start_cluster);

    for widget_id in &bar_cfg.start {
        match widget_id.as_str() {
            "crest" => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    primary,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:launcher"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Snowflake,
                        size: 20.0,
                        color: primary,
                    },
                    None,
                );
                tree.append_child(cap, ic);
                tree.append_child(start_cluster, cap);
            }
            "active_window" if !is_vert => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    outline,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:window-switcher"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Window,
                        size: 13.0,
                        color: primary,
                    },
                    None,
                );
                let lbl = label_node(
                    &mut tree,
                    &short_app_name(&active_win, 14),
                    12.0,
                    text_col,
                    true,
                    false,
                );
                tree.append_child(cap, ic);
                tree.append_child(cap, lbl);
                tree.append_child(start_cluster, cap);
            }
            "media" if !is_vert => {
                if let Some(ref title) = media_title {
                    let cap = make_capsule(
                        &mut tree,
                        cap_bg,
                        outline,
                        cap_bw,
                        radius,
                        cap_shadow,
                        Some("media:play-pause"),
                    );
                    let ic = tree.add_node(
                        NodeStyle::default(),
                        WidgetContent::Icon {
                            icon: VectorIcon::Music,
                            size: 13.0,
                            color: primary,
                        },
                        None,
                    );
                    let lbl = label_node(
                        &mut tree,
                        &short_app_name(title, 18),
                        11.5,
                        s.color(&s.on_primary_container),
                        false,
                        false,
                    );
                    tree.append_child(cap, ic);
                    tree.append_child(cap, lbl);
                    tree.append_child(start_cluster, cap);
                }
            }
            "tray" => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    outline_var,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:control-center"),
                );
                let dot = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Tray,
                        size: 11.0,
                        color: tertiary,
                    },
                    None,
                );
                let chev = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::ChevronDown,
                        size: 11.0,
                        color: muted,
                    },
                    None,
                );
                tree.append_child(cap, dot);
                if !is_vert {
                    tree.append_child(cap, chev);
                }
                tree.append_child(start_cluster, cap);
            }
            "updates" if !is_vert && updates_count > 0 => {
                let cap = make_capsule(
                    &mut tree,
                    cap_hi,
                    primary,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:control-center"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Updates,
                        size: 13.0,
                        color: gold,
                    },
                    None,
                );
                let lbl = label_node(
                    &mut tree,
                    &format!("{updates_count} Updates"),
                    11.5,
                    text_col,
                    true,
                    false,
                );
                tree.append_child(cap, ic);
                tree.append_child(cap, lbl);
                tree.append_child(start_cluster, cap);
            }
            _ => {}
        }
    }

    // ══════════ CENTER WORKSPACE & RUNNING-APP DOCK CAPSULE ══════════
    let center_dock = tree.add_node(
        NodeStyle {
            direction: if is_vert {
                Direction::Column
            } else {
                Direction::Row
            },
            align_center: true,
            padding_x: if is_vert { 4.0 } else { 8.0 },
            padding_y: if is_vert { 8.0 } else { 4.0 },
            gap: 8.0,
            bg: Some(cap_bg),
            border: Some(primary),
            border_width: bw,
            radius,
            shadow: cap_shadow,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(frame, center_dock);

    if let Some(ref g) = snap {
        if g.niri.workspaces.is_empty() {
            for idx in 1..=3 {
                let pill = dock_ws_pill(
                    &mut tree,
                    VectorIcon::Window,
                    idx == 1,
                    primary,
                    gold,
                    muted,
                    format!("niri:ws:{idx}"),
                );
                tree.append_child(center_dock, pill);
            }
        } else {
            for ws in g.niri.workspaces.iter().take(7) {
                let win_for_ws = g
                    .niri
                    .windows
                    .iter()
                    .find(|w| w.workspace_id == Some(ws.id));
                let icon = win_for_ws.map_or(VectorIcon::Window, |w| {
                    app_icon_for(w.app_id.as_deref().unwrap_or_default())
                });
                let pill = dock_ws_pill(
                    &mut tree,
                    icon,
                    ws.is_focused || ws.is_active,
                    if ws.is_urgent { error } else { primary },
                    gold,
                    muted,
                    format!("niri:ws:{}", ws.id),
                );
                tree.append_child(center_dock, pill);
            }
        }
    }

    // ══════════ END STATUS CLUSTER ══════════
    let end_cluster = tree.add_node(
        NodeStyle {
            direction: if is_vert {
                Direction::Column
            } else {
                Direction::Row
            },
            align_center: true,
            gap: bar_cfg.widget_spacing as f32,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(frame, end_cluster);

    for widget_id in &bar_cfg.end {
        match widget_id.as_str() {
            "audio" => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    outline,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("audio:mute"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: if muted_flag {
                            VectorIcon::VolumeMute
                        } else {
                            VectorIcon::Volume
                        },
                        size: 13.0,
                        color: if muted_flag { error } else { primary },
                    },
                    None,
                );
                tree.append_child(cap, ic);
                if !is_vert {
                    let lbl = label_node(
                        &mut tree,
                        &format!("{vol_pct}%"),
                        11.5,
                        text_col,
                        true,
                        true,
                    );
                    tree.append_child(cap, lbl);
                }
                tree.append_child(end_cluster, cap);
            }
            "network" if !is_vert => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    outline,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:control-center"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: if net_ok {
                            VectorIcon::Wifi
                        } else {
                            VectorIcon::WifiOff
                        },
                        size: 13.0,
                        color: if net_ok { primary } else { error },
                    },
                    None,
                );
                let ssid = wifi_ssid.as_deref().map_or_else(
                    || if net_ok { "Online" } else { "Offline" }.to_owned(),
                    |s| short_app_name(s, 10),
                );
                let lbl = label_node(&mut tree, &ssid, 11.5, text_col, false, false);
                tree.append_child(cap, ic);
                tree.append_child(cap, lbl);
                tree.append_child(end_cluster, cap);
            }
            "battery" => {
                if let Some(pct) = bat_pct {
                    let cap = make_capsule(
                        &mut tree,
                        cap_bg,
                        outline,
                        cap_bw,
                        radius,
                        cap_shadow,
                        Some("panel:control-center"),
                    );
                    let ic = tree.add_node(
                        NodeStyle::default(),
                        WidgetContent::Icon {
                            icon: VectorIcon::Battery,
                            size: 13.0,
                            color: if bat_chg {
                                gold
                            } else if pct <= 15 {
                                error
                            } else {
                                primary
                            },
                        },
                        None,
                    );
                    tree.append_child(cap, ic);
                    if !is_vert {
                        let lbl =
                            label_node(&mut tree, &format!("{pct}%"), 11.5, text_col, true, true);
                        tree.append_child(cap, lbl);
                    }
                    tree.append_child(end_cluster, cap);
                }
            }
            "sysmon" => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    outline,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:control-center"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Cpu,
                        size: 12.0,
                        color: error,
                    },
                    None,
                );
                tree.append_child(cap, ic);
                if !is_vert {
                    let lbl = label_node(
                        &mut tree,
                        &format!("{cpu_pct}%"),
                        11.5,
                        text_col,
                        true,
                        true,
                    );
                    tree.append_child(cap, lbl);
                }
                tree.append_child(end_cluster, cap);
            }
            "clock" => {
                let now_str = Local::now()
                    .format(if is_vert {
                        "%H\n%M"
                    } else {
                        &state.config.shell.shell.time_format
                    })
                    .to_string();
                let cap = make_capsule(
                    &mut tree,
                    cap_hi,
                    primary,
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:control-center"),
                );
                let lbl = label_node(&mut tree, &now_str, 12.0, text_col, true, true);
                tree.append_child(cap, lbl);
                tree.append_child(end_cluster, cap);
            }
            "night_light" => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    if night_light { gold } else { outline },
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("toggle:night-light"),
                );
                let ic = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Eye,
                        size: 13.0,
                        color: if night_light { gold } else { muted },
                    },
                    None,
                );
                tree.append_child(cap, ic);
                tree.append_child(end_cluster, cap);
            }
            "notifications" => {
                let cap = make_capsule(
                    &mut tree,
                    cap_bg,
                    if notif_count > 0 { primary } else { outline },
                    cap_bw,
                    radius,
                    cap_shadow,
                    Some("panel:notifications"),
                );
                let lbl = label_node(
                    &mut tree,
                    &notif_count.to_string(),
                    11.5,
                    if notif_count > 0 { primary } else { muted },
                    true,
                    true,
                );
                tree.append_child(cap, lbl);
                tree.append_child(end_cluster, cap);
            }
            _ => {}
        }
    }

    tree
}

/// Builds the optional standalone auto-hiding application dock tree.
#[must_use]
pub fn build_dock_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let is_vert = state.config.shell.dock.position.is_vertical();
    let (bw, radius, _, _) = state.style_metrics();

    let panel = tree.add_node(
        NodeStyle {
            width: Some(width as f32 - 4.0),
            height: Some(height as f32 - 4.0),
            direction: if is_vert {
                Direction::Column
            } else {
                Direction::Row
            },
            align_center: true,
            justify: Justify::Center,
            padding_x: 8.0,
            padding_y: 6.0,
            gap: 10.0,
            bg: Some(s.color(&s.surface)),
            border: Some(s.color(&s.primary)),
            border_width: bw,
            radius,
            shadow: Some((3.0, 3.0, s.color(&s.shadow))),
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    for app in &state.config.shell.dock.pinned_apps {
        let btn = tree.add_node(
            NodeStyle {
                width: Some(32.0),
                height: Some(32.0),
                align_center: true,
                justify: Justify::Center,
                bg: Some(s.color(&s.surface_container)),
                border: Some(s.color(&s.outline)),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some(format!("dock:launch:{app}")),
        );
        let ic = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Icon {
                icon: app_icon_for(app),
                size: 18.0,
                color: s.color(&s.primary),
            },
            None,
        );
        tree.append_child(btn, ic);
        tree.append_child(panel, btn);
    }

    tree
}

fn make_capsule(
    tree: &mut UiTree,
    bg: Color,
    border: Color,
    border_width: f32,
    radius: f32,
    shadow: Option<(f32, f32, Color)>,
    action: Option<&str>,
) -> NodeId {
    tree.add_node(
        NodeStyle {
            height: Some(28.0),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::Center,
            padding_x: 8.0,
            padding_y: 3.0,
            gap: 6.0,
            bg: Some(bg),
            border: Some(border),
            border_width,
            radius,
            shadow,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        action.map(str::to_owned),
    )
}

fn dock_ws_pill(
    tree: &mut UiTree,
    icon: VectorIcon,
    active: bool,
    primary: Color,
    gold: Color,
    muted: Color,
    action: String,
) -> NodeId {
    let pill = tree.add_node(
        NodeStyle {
            width: Some(24.0),
            height: Some(24.0),
            align_center: true,
            justify: Justify::Center,
            underline: active.then_some((2.5, gold)),
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some(action),
    );
    let ic = tree.add_node(
        NodeStyle::default(),
        WidgetContent::Icon {
            icon,
            size: 15.0,
            color: if active { primary } else { muted },
        },
        None,
    );
    tree.append_child(pill, ic);
    pill
}

fn label_node(
    tree: &mut UiTree,
    text: &str,
    size: f32,
    color: Color,
    bold: bool,
    mono: bool,
) -> NodeId {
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

fn short_app_name(raw: &str, max: usize) -> String {
    let clean = raw.rsplit('.').next().unwrap_or(raw);
    let mut chars = clean.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn app_icon_for(app_id: &str) -> VectorIcon {
    let lower = app_id.to_ascii_lowercase();
    if lower.contains("ghostty") || lower.contains("alacritty") || lower.contains("kitty") {
        VectorIcon::Terminal
    } else if lower.contains("librewolf") || lower.contains("firefox") || lower.contains("chrom") {
        VectorIcon::Browser
    } else if lower.contains("files") || lower.contains("nautilus") || lower.contains("loom-files")
    {
        VectorIcon::Folder
    } else if lower.contains("spotify") || lower.contains("music") {
        VectorIcon::Music
    } else if lower.contains("discord") || lower.contains("chat") || lower.contains("telegram") {
        VectorIcon::Chat
    } else {
        VectorIcon::Window
    }
}
