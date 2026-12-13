//! Control Center surface (`Mod+S`) — quick toggles, audio, brightness, MPRIS, notifications,
//! and session strip.

#![allow(clippy::cast_precision_loss)]

use loom_accel::media::MediaPlaybackStatus;
use loom_core::palette::Color;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSpec};

use crate::state::ShellAppState;

/// Layer-shell spec for the Control Center panel.
#[must_use]
pub fn control_center_spec(state: &ShellAppState) -> LayerSpec {
    LayerSpec {
        namespace: "loom-control-center".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::RIGHT,
        width: state
            .config
            .shell
            .panel
            .control_center_width
            .clamp(560, 840),
        height: 540,
        exclusive_zone: -1,
        margin: (58, 12, 12, 12),
        keyboard: KeyboardInteractivity::OnDemand,
        output_name: None,
    }
}

/// Builds the Control Center comic panel [`UiTree`].
#[must_use]
pub fn build_control_center_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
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
    let error = s.color(&s.error);
    let shadow = s.color(&s.shadow);

    let panel_w = (width as f32 - 8.0).max(520.0);
    let panel_h =
        ((height as f32 - 8.0) * state.springs.panel_reveal.value().clamp(0.6, 1.0)).max(360.0);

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
            width: Some(panel_w),
            height: Some(panel_h),
            direction: Direction::Row,
            padding_x: 14.0,
            padding_y: 14.0,
            gap: 12.0,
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

    let snap = state.accel.snapshot.read().ok();
    let sys = snap.as_ref().map(|g| g.sysmon.clone()).unwrap_or_default();
    let audio = snap.as_ref().map(|g| g.audio.clone()).unwrap_or_default();
    let bright = snap.as_ref().map_or(100, |g| g.brightness.percent);
    let media = snap.as_ref().map(|g| g.media.clone()).unwrap_or_default();
    let night_light = snap.as_ref().is_some_and(|g| g.night_light);
    let dnd = state.accel.notifications.read().is_ok_and(|n| n.dnd);

    // 1. Compact Left Sidebar Rail.
    let sidebar = tree.add_node(
        NodeStyle {
            width: Some(54.0),
            direction: Direction::Column,
            align_center: true,
            justify: Justify::SpaceBetween,
            padding_y: 8.0,
            gap: 8.0,
            bg: Some(card),
            border: Some(outline_var),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let top_rail = tree.add_node(
        NodeStyle {
            direction: Direction::Column,
            align_center: true,
            gap: 10.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    for (ic, act) in [
        (VectorIcon::Snowflake, "panel:close"),
        (VectorIcon::Settings, "panel:settings"),
        (VectorIcon::Image, "panel:wallpaper"),
        (VectorIcon::Folder, "panel:files"),
    ] {
        let btn = icon_tile(&mut tree, ic, card_hi, outline, primary, act);
        tree.append_child(top_rail, btn);
    }
    let bot_rail = tree.add_node(
        NodeStyle {
            direction: Direction::Column,
            align_center: true,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let lock_btn = icon_tile(
        &mut tree,
        VectorIcon::Lock,
        card_hi,
        primary,
        gold,
        "session:lock",
    );
    let power_btn = icon_tile(
        &mut tree,
        VectorIcon::Power,
        card_hi,
        error,
        error,
        "panel:session",
    );
    tree.append_child(bot_rail, lock_btn);
    tree.append_child(bot_rail, power_btn);
    tree.append_child(sidebar, top_rail);
    tree.append_child(sidebar, bot_rail);
    tree.append_child(panel, sidebar);

    // 2. Main Right Area.
    let main_w = (panel_w - 94.0).max(400.0);
    let main_col = tree.add_node(
        NodeStyle {
            width: Some(main_w),
            direction: Direction::Column,
            gap: 10.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    tree.append_child(panel, main_col);

    // Identity + Telemetry Summary Card.
    let header_card = tree.add_node(
        NodeStyle {
            width: Some(main_w),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::SpaceBetween,
            padding_x: 12.0,
            padding_y: 10.0,
            bg: Some(card),
            border: Some(outline),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let user_lbl = txt(
        &mut tree,
        &format!("{} @ {}", sys.username, sys.hostname),
        14.0,
        text_col,
        true,
        false,
    );
    let uptime_lbl = txt(
        &mut tree,
        &format!(
            "Up {}m  ·  Screen {}m  ·  RAM {}/{} MiB",
            sys.uptime_secs / 60,
            sys.screen_time_secs / 60,
            sys.memory_used_mib,
            sys.memory_total_mib
        ),
        11.0,
        muted,
        false,
        true,
    );
    tree.append_child(header_card, user_lbl);
    tree.append_child(header_card, uptime_lbl);
    tree.append_child(main_col, header_card);

    // Quick Toggles Row (4 crisp comic tiles).
    let toggles_row = tree.add_node(
        NodeStyle {
            width: Some(main_w),
            direction: Direction::Row,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let tile_w = ((main_w - 24.0) / 4.0).max(90.0);
    for (title, sub, icon, active, act) in [
        (
            "Wi-Fi",
            sys.wifi_ssid
                .as_deref()
                .unwrap_or(if sys.network_connected {
                    "Connected"
                } else {
                    "Offline"
                }),
            if sys.network_connected {
                VectorIcon::Wifi
            } else {
                VectorIcon::WifiOff
            },
            sys.network_connected,
            "panel:close",
        ),
        (
            "Night Light",
            if night_light { "Warm" } else { "Neutral" },
            VectorIcon::Eye,
            night_light,
            "toggle:night-light",
        ),
        (
            "Quiet DND",
            if dnd { "Silenced" } else { "Active" },
            VectorIcon::Bell,
            dnd,
            "toggle:dnd",
        ),
        (
            "Desktop Edit",
            if state.desktop_edit_mode {
                "Editing"
            } else {
                "Locked"
            },
            VectorIcon::Grid,
            state.desktop_edit_mode,
            "toggle:desktop-edit",
        ),
    ] {
        let tile = tree.add_node(
            NodeStyle {
                width: Some(tile_w),
                height: Some(58.0),
                direction: Direction::Row,
                align_center: true,
                padding_x: 10.0,
                gap: 8.0,
                bg: Some(if active {
                    s.color(&s.primary_container)
                } else {
                    card
                }),
                border: Some(if active { primary } else { outline_var }),
                border_width: 1.75,
                radius: 3.0,
                underline: active.then_some((2.5, gold)),
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some(act.to_owned()),
        );
        let ic = tree.add_node(
            NodeStyle::default(),
            WidgetContent::Icon {
                icon,
                size: 16.0,
                color: if active { gold } else { muted },
            },
            None,
        );
        let txt_col = tree.add_node(
            NodeStyle {
                direction: Direction::Column,
                gap: 2.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let t1 = txt(&mut tree, title, 11.5, text_col, true, false);
        let t2 = txt(&mut tree, sub, 10.0, muted, false, false);
        tree.append_child(txt_col, t1);
        tree.append_child(txt_col, t2);
        tree.append_child(tile, ic);
        tree.append_child(tile, txt_col);
        tree.append_child(toggles_row, tile);
    }
    tree.append_child(main_col, toggles_row);

    // Volume & Brightness Sliders Card.
    let sliders_card = tree.add_node(
        NodeStyle {
            width: Some(main_w),
            direction: Direction::Column,
            padding_x: 12.0,
            padding_y: 10.0,
            gap: 8.0,
            bg: Some(card),
            border: Some(outline),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let vol_row = slider_row(
        &mut tree,
        main_w - 24.0,
        if audio.muted {
            VectorIcon::VolumeMute
        } else {
            VectorIcon::Volume
        },
        if audio.muted { "Muted" } else { "Volume" },
        audio.volume_percent,
        if audio.muted { error } else { primary },
        s.color(&s.surface_container_highest),
        text_col,
        outline_var,
        "audio:down",
        "audio:mute",
        "audio:up",
    );
    let br_row = slider_row(
        &mut tree,
        main_w - 24.0,
        VectorIcon::Sun,
        "Brightness",
        bright,
        gold,
        s.color(&s.surface_container_highest),
        text_col,
        outline_var,
        "brightness:down",
        "toggle:night-light",
        "brightness:up",
    );
    tree.append_child(sliders_card, vol_row);
    tree.append_child(sliders_card, br_row);
    tree.append_child(main_col, sliders_card);

    // MPRIS Media Player + Spectrum Visualizer Card.
    let media_card = tree.add_node(
        NodeStyle {
            width: Some(main_w),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::SpaceBetween,
            padding_x: 12.0,
            padding_y: 10.0,
            gap: 10.0,
            bg: Some(card),
            border: Some(outline),
            border_width: 1.5,
            radius: 3.0,
            halftone: 0.03,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let media_info = tree.add_node(
        NodeStyle {
            direction: Direction::Column,
            flex_grow: 1.0,
            gap: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let track_title = if media.title.is_empty() {
        "No active player".to_owned()
    } else {
        media.title.clone()
    };
    let artist = if media.artists.is_empty() {
        "MPRIS2 Standby".to_owned()
    } else {
        media.artists.join(", ")
    };
    let mt = txt(&mut tree, &track_title, 12.5, text_col, true, false);
    let ma = txt(&mut tree, &artist, 10.5, muted, false, false);
    tree.append_child(media_info, mt);
    tree.append_child(media_info, ma);

    let spec = tree.add_node(
        NodeStyle {
            width: Some(72.0),
            height: Some(24.0),
            ..NodeStyle::default()
        },
        WidgetContent::Spectrum {
            bars: audio.spectrum,
            color: primary,
        },
        None,
    );
    let media_ctrls = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            gap: 6.0,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let prev_b = icon_tile(
        &mut tree,
        VectorIcon::Prev,
        card_hi,
        outline_var,
        text_col,
        "media:prev",
    );
    let play_b = icon_tile(
        &mut tree,
        if media.status == MediaPlaybackStatus::Playing {
            VectorIcon::Pause
        } else {
            VectorIcon::Play
        },
        s.color(&s.primary_container),
        primary,
        gold,
        "media:play-pause",
    );
    let next_b = icon_tile(
        &mut tree,
        VectorIcon::Next,
        card_hi,
        outline_var,
        text_col,
        "media:next",
    );
    tree.append_child(media_ctrls, prev_b);
    tree.append_child(media_ctrls, play_b);
    tree.append_child(media_ctrls, next_b);

    tree.append_child(media_card, media_info);
    tree.append_child(media_card, spec);
    tree.append_child(media_card, media_ctrls);
    tree.append_child(main_col, media_card);

    // Recent Notifications History Section.
    let notif_box = tree.add_node(
        NodeStyle {
            width: Some(main_w),
            flex_grow: 1.0,
            direction: Direction::Column,
            padding_x: 12.0,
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
    let notif_hdr = tree.add_node(
        NodeStyle {
            width: Some(main_w - 24.0),
            direction: Direction::Row,
            justify: Justify::SpaceBetween,
            align_center: true,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let nh_title = txt(&mut tree, "NOTIFICATIONS", 10.5, gold, true, true);
    let clear_btn = tree.add_node(
        NodeStyle {
            padding_x: 8.0,
            padding_y: 2.0,
            bg: Some(card_hi),
            border: Some(outline_var),
            border_width: 1.0,
            radius: 2.0,
            ..NodeStyle::default()
        },
        WidgetContent::Text {
            text: "Clear All".to_owned(),
            size: 10.0,
            color: muted,
            bold: true,
            mono: false,
            display: false,
            align_center: true,
        },
        Some("notify:clear".to_owned()),
    );
    tree.append_child(notif_hdr, nh_title);
    tree.append_child(notif_hdr, clear_btn);
    tree.append_child(notif_box, notif_hdr);

    if let Ok(store) = state.accel.notifications.read() {
        let items = store.all();
        if items.is_empty() {
            let empty = txt(
                &mut tree,
                "All clear — calm inbox.",
                11.5,
                muted,
                false,
                false,
            );
            tree.append_child(notif_box, empty);
        } else {
            for entry in items.into_iter().take(4) {
                let row = tree.add_node(
                    NodeStyle {
                        width: Some(main_w - 24.0),
                        padding_x: 8.0,
                        padding_y: 5.0,
                        direction: Direction::Row,
                        align_center: true,
                        justify: Justify::SpaceBetween,
                        bg: Some(s.color(&s.surface_container_lowest)),
                        border: Some(outline_var),
                        border_width: 1.0,
                        radius: 2.0,
                        ..NodeStyle::default()
                    },
                    WidgetContent::Container,
                    Some(format!("notify:remove:{}", entry.id)),
                );
                let msg = txt(
                    &mut tree,
                    &format!("{} — {}", entry.app_name, entry.summary),
                    11.0,
                    text_col,
                    false,
                    false,
                );
                let x = tree.add_node(
                    NodeStyle::default(),
                    WidgetContent::Icon {
                        icon: VectorIcon::Close,
                        size: 11.0,
                        color: muted,
                    },
                    None,
                );
                tree.append_child(row, msg);
                tree.append_child(row, x);
                tree.append_child(notif_box, row);
            }
        }
    }
    tree.append_child(main_col, notif_box);

    tree
}

#[allow(clippy::too_many_arguments)]
fn slider_row(
    tree: &mut UiTree,
    width: f32,
    icon: VectorIcon,
    label: &str,
    pct: u8,
    fill: Color,
    track: Color,
    text_col: Color,
    border: Color,
    dec_act: &str,
    icon_act: &str,
    inc_act: &str,
) -> NodeId {
    let row = tree.add_node(
        NodeStyle {
            width: Some(width),
            direction: Direction::Row,
            align_center: true,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let ic = icon_tile(tree, icon, track, border, fill, icon_act);
    let dec = txt_btn(tree, "-", track, border, text_col, dec_act);
    let bar = tree.add_node(
        NodeStyle {
            flex_grow: 1.0,
            height: Some(10.0),
            ..NodeStyle::default()
        },
        WidgetContent::Progress {
            fraction: f32::from(pct.min(100)) / 100.0,
            fill,
            track,
            radius: 2.0,
        },
        None,
    );
    let inc = txt_btn(tree, "+", track, border, text_col, inc_act);
    let val = txt(tree, &format!("{label} {pct}%"), 11.0, text_col, true, true);
    tree.append_child(row, ic);
    tree.append_child(row, dec);
    tree.append_child(row, bar);
    tree.append_child(row, inc);
    tree.append_child(row, val);
    row
}

fn icon_tile(
    tree: &mut UiTree,
    icon: VectorIcon,
    bg: Color,
    border: Color,
    fg: Color,
    action: &str,
) -> NodeId {
    let btn = tree.add_node(
        NodeStyle {
            width: Some(30.0),
            height: Some(30.0),
            align_center: true,
            justify: Justify::Center,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some(action.to_owned()),
    );
    let ic = tree.add_node(
        NodeStyle::default(),
        WidgetContent::Icon {
            icon,
            size: 14.0,
            color: fg,
        },
        None,
    );
    tree.append_child(btn, ic);
    btn
}

fn txt_btn(
    tree: &mut UiTree,
    label: &str,
    bg: Color,
    border: Color,
    fg: Color,
    action: &str,
) -> NodeId {
    tree.add_node(
        NodeStyle {
            width: Some(24.0),
            height: Some(24.0),
            align_center: true,
            justify: Justify::Center,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.25,
            radius: 2.0,
            ..NodeStyle::default()
        },
        WidgetContent::Text {
            text: label.to_owned(),
            size: 13.0,
            color: fg,
            bold: true,
            mono: true,
            display: false,
            align_center: true,
        },
        Some(action.to_owned()),
    )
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
