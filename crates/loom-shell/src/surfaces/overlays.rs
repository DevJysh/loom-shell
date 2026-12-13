//! Overlay surfaces: integrated Launcher, Notification Toasts, OSD, Session Menu, Niri Column
//! Carousel Window Switcher, and Polkit Dialog.

#![allow(clippy::cast_precision_loss)]

use loom_accel::notifications::Urgency;
use loom_core::palette::Color;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::wayland::{Anchor, KeyboardInteractivity, Layer, LayerSpec};

use crate::state::ShellAppState;

/// Layer-shell spec for the integrated multi-mode comic Launcher (`Mod+Space`).
#[must_use]
pub fn launcher_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-launcher".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        width: 760,
        height: 440,
        exclusive_zone: -1,
        margin: (0, 0, 0, 0),
        keyboard: KeyboardInteractivity::Exclusive,
        output_name: None,
    }
}

/// Builds the integrated Launcher comic [`UiTree`].
#[must_use]
pub fn build_integrated_launcher_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    state.launcher.build_ui_tree(
        &state.scheme,
        width,
        height,
        state.springs.panel_reveal.value(),
    )
}

/// Layer-shell spec for stacked top-right Notification Toasts.
#[must_use]
pub fn toasts_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-notifications".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::RIGHT,
        width: 360,
        height: 320,
        exclusive_zone: -1,
        margin: (58, 12, 0, 0),
        keyboard: KeyboardInteractivity::None,
        output_name: None,
    }
}

/// Builds up to 3 active comic notification toast cards.
#[must_use]
pub fn build_toasts_tree(state: &ShellAppState, width: u32, _height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let card = s.color(&s.surface);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let error = s.color(&s.error);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let shadow = s.color(&s.shadow);

    let toasts = state
        .accel
        .notifications
        .read()
        .map(|n| n.active_toasts(state.config.shell.notifications.timeout_ms))
        .unwrap_or_default();

    let stack = tree.add_node(
        NodeStyle {
            width: Some(width as f32),
            direction: Direction::Column,
            gap: 8.0,
            padding_x: 4.0,
            padding_y: 4.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let card_w = (width as f32 - 8.0).max(260.0);
    for toast in toasts.into_iter().take(3) {
        let accent = match toast.urgency {
            Urgency::Critical => error,
            Urgency::Normal => primary,
            Urgency::Low => outline,
        };
        let box_node = tree.add_node(
            NodeStyle {
                width: Some(card_w),
                direction: Direction::Column,
                padding_x: 12.0,
                padding_y: 10.0,
                gap: 4.0,
                bg: Some(card),
                border: Some(accent),
                border_width: bw,
                radius: radius.max(3.0),
                shadow: (shadow_scale > 0.1).then_some((
                    3.0 * shadow_scale,
                    3.0 * shadow_scale,
                    shadow,
                )),
                paper_grain: grain,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some(format!("notify:remove:{}", toast.id)),
        );

        let hdr = tree.add_node(
            NodeStyle {
                width: Some(card_w - 24.0),
                direction: Direction::Row,
                align_center: true,
                justify: Justify::SpaceBetween,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let app_lbl = txt(
            &mut tree,
            &truncate_text(&toast.app_name, 20),
            10.5,
            gold,
            true,
            true,
            false,
        );
        let dismiss_ic = icon_node(&mut tree, VectorIcon::Close, 12.0, muted);
        tree.append_child(hdr, app_lbl);
        tree.append_child(hdr, dismiss_ic);

        let sum_lbl = txt(
            &mut tree,
            &truncate_text(&toast.summary, 36),
            12.5,
            text_col,
            true,
            false,
            false,
        );
        tree.append_child(box_node, hdr);
        tree.append_child(box_node, sum_lbl);

        if !toast.body.is_empty() {
            let body_lbl = txt(
                &mut tree,
                &truncate_text(&toast.body, 48),
                11.0,
                muted,
                false,
                false,
                false,
            );
            tree.append_child(box_node, body_lbl);
        }

        if let Some(pct) = toast.progress {
            let prog = tree.add_node(
                NodeStyle {
                    width: Some(card_w - 24.0),
                    height: Some(6.0),
                    ..NodeStyle::default()
                },
                WidgetContent::Progress {
                    fraction: f32::from(pct.min(100)) / 100.0,
                    fill: accent,
                    track: s.color(&s.surface_container_highest),
                    radius: 2.0,
                },
                None,
            );
            tree.append_child(box_node, prog);
        }

        tree.append_child(stack, box_node);
    }

    tree.set_root(stack);
    tree
}

/// Layer-shell spec for the compact top-center OSD pill.
#[must_use]
pub fn osd_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-osd".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP,
        width: 280,
        height: 54,
        exclusive_zone: -1,
        margin: (64, 0, 0, 0),
        keyboard: KeyboardInteractivity::None,
        output_name: None,
    }
}

/// Builds the transient OSD pill [`UiTree`].
#[must_use]
pub fn build_osd_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.surface);
    let primary = s.color(&s.primary);
    let error = s.color(&s.error);
    let text_col = s.color(&s.on_surface);
    let track = s.color(&s.surface_container_highest);
    let shadow = s.color(&s.shadow);

    let Some(osd) = state.osd.as_ref() else {
        return tree;
    };

    let fill_col = if osd.muted { error } else { primary };
    let pill_w = (width as f32 - 8.0).max(200.0);
    let pill_h = (height as f32 - 8.0).max(40.0);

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

    let pill = tree.add_node(
        NodeStyle {
            width: Some(pill_w),
            height: Some(pill_h),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::SpaceBetween,
            padding_x: 12.0,
            gap: 10.0,
            bg: Some(bg),
            border: Some(fill_col),
            border_width: bw,
            radius: radius.max(3.0),
            shadow: (shadow_scale > 0.1).then_some((
                3.0 * shadow_scale,
                3.0 * shadow_scale,
                shadow,
            )),
            paper_grain: grain,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let ic = icon_node(
        &mut tree,
        if osd.muted {
            VectorIcon::VolumeMute
        } else if osd.label.contains("BRIGHT") {
            VectorIcon::Sun
        } else if osd.label.contains("TRACK")
            || osd.label.contains("PLAY")
            || osd.label.contains("STOP")
        {
            VectorIcon::Music
        } else {
            VectorIcon::Volume
        },
        15.0,
        fill_col,
    );
    let lbl = txt(
        &mut tree,
        &truncate_text(&osd.label, 12),
        11.0,
        text_col,
        true,
        true,
        false,
    );
    let bar = tree.add_node(
        NodeStyle {
            width: Some(86.0),
            height: Some(8.0),
            ..NodeStyle::default()
        },
        WidgetContent::Progress {
            fraction: f32::from(osd.percent.min(100)) / 100.0,
            fill: fill_col,
            track,
            radius: 2.0,
        },
        None,
    );
    let pct_lbl = txt(
        &mut tree,
        &format!("{}%", osd.percent),
        11.5,
        text_col,
        true,
        true,
        false,
    );

    tree.append_child(pill, ic);
    tree.append_child(pill, lbl);
    tree.append_child(pill, bar);
    tree.append_child(pill, pct_lbl);
    tree.append_child(outer, pill);
    tree.set_root(outer);
    tree
}

/// Layer-shell spec for the Session / Power Action Drawer (`Mod+Shift+Q`).
#[must_use]
pub fn session_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-session".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        width: 540,
        height: 210,
        exclusive_zone: -1,
        margin: (0, 0, 0, 0),
        keyboard: KeyboardInteractivity::Exclusive,
        output_name: None,
    }
}

/// Builds the comic Session Menu [`UiTree`].
#[must_use]
pub fn build_session_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.surface);
    let card = s.color(&s.surface_container);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let error = s.color(&s.error);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let shadow = s.color(&s.shadow);

    let pw = (width as f32 - 8.0).max(480.0);
    let ph =
        ((height as f32 - 8.0) * state.springs.panel_reveal.value().clamp(0.7, 1.0)).max(150.0);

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
    let title = txt(
        &mut tree,
        "SESSION ACTIONS",
        20.0,
        text_col,
        true,
        false,
        true,
    );
    let close_btn = tree.add_node(
        NodeStyle {
            width: Some(28.0),
            height: Some(28.0),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::Center,
            bg: Some(card),
            border: Some(outline),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some("panel:close".to_owned()),
    );
    let close_ic = icon_node(&mut tree, VectorIcon::Close, 13.0, muted);
    tree.append_child(close_btn, close_ic);
    tree.append_child(hdr, title);
    tree.append_child(hdr, close_btn);
    tree.append_child(panel, hdr);

    let actions_row = tree.add_node(
        NodeStyle {
            width: Some(pw - 32.0),
            direction: Direction::Row,
            justify: Justify::SpaceBetween,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let buttons = [
        (VectorIcon::Lock, "Lock", "L", primary, "session:lock"),
        (VectorIcon::Logout, "Logout", "E", gold, "session:logout"),
        (
            VectorIcon::Sleep,
            "Suspend",
            "S",
            primary,
            "session:suspend",
        ),
        (VectorIcon::Restart, "Reboot", "R", gold, "session:reboot"),
        (
            VectorIcon::Power,
            "Poweroff",
            "P",
            error,
            "session:shutdown",
        ),
    ];

    for (icon, label, key_hint, accent, action) in buttons {
        let btn = tree.add_node(
            NodeStyle {
                width: Some(92.0),
                height: Some(112.0),
                direction: Direction::Column,
                align_center: true,
                justify: Justify::Center,
                gap: 8.0,
                bg: Some(card),
                border: Some(accent),
                border_width: 1.5,
                radius: 3.0,
                shadow: (shadow_scale > 0.1).then_some((
                    2.0 * shadow_scale,
                    2.0 * shadow_scale,
                    shadow,
                )),
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some(action.to_owned()),
        );
        let ic = icon_node(&mut tree, icon, 24.0, accent);
        let lb = txt(&mut tree, label, 12.5, text_col, true, false, false);
        let kh = txt(
            &mut tree,
            &format!("[{key_hint}]"),
            10.0,
            muted,
            true,
            true,
            false,
        );
        tree.append_child(btn, ic);
        tree.append_child(btn, lb);
        tree.append_child(btn, kh);
        tree.append_child(actions_row, btn);
    }

    tree.append_child(panel, actions_row);
    tree.append_child(outer, panel);
    tree.set_root(outer);
    tree
}

/// Layer-shell spec for the Niri Column Carousel Window Switcher.
#[must_use]
pub fn switcher_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-switcher".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        width: 720,
        height: 280,
        exclusive_zone: -1,
        margin: (0, 0, 0, 0),
        keyboard: KeyboardInteractivity::Exclusive,
        output_name: None,
    }
}

/// Builds the Niri Column Carousel Window Switcher [`UiTree`].
#[must_use]
pub fn build_switcher_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.surface);
    let card = s.color(&s.surface_container);
    let card_sel = s.color(&s.primary_container);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let shadow = s.color(&s.shadow);

    let pw = (width as f32 - 8.0).max(520.0);
    let ph =
        ((height as f32 - 8.0) * state.springs.panel_reveal.value().clamp(0.7, 1.0)).max(200.0);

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
    let title = txt(
        &mut tree,
        "COLUMN CAROUSEL",
        20.0,
        text_col,
        true,
        false,
        true,
    );
    let close_lbl = tree.add_node(
        NodeStyle {
            padding_x: 8.0,
            padding_y: 4.0,
            bg: Some(card),
            border: Some(outline),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some("panel:close".to_owned()),
    );
    let close_t = txt(&mut tree, "ESC", 10.5, muted, true, true, false);
    tree.append_child(close_lbl, close_t);
    tree.append_child(hdr, title);
    tree.append_child(hdr, close_lbl);
    tree.append_child(panel, hdr);

    let windows = state
        .accel
        .snapshot
        .read()
        .map(|snap| snap.niri.windows.clone())
        .unwrap_or_default();

    let strip = tree.add_node(
        NodeStyle {
            width: Some(pw - 32.0),
            direction: Direction::Row,
            gap: 10.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    if windows.is_empty() {
        let empty = txt(
            &mut tree,
            "No active Niri windows on the scrolling strip",
            12.5,
            muted,
            false,
            false,
            false,
        );
        tree.append_child(strip, empty);
    } else {
        let cur = state.switcher_cursor.min(windows.len() - 1);
        let start = cur.saturating_sub(1);
        for (idx, win) in windows.iter().enumerate().skip(start).take(4) {
            let selected = idx == cur;
            let card_w = ((pw - 32.0 - 30.0) / 4.0).max(140.0);
            let win_card = tree.add_node(
                NodeStyle {
                    width: Some(card_w),
                    height: Some(182.0),
                    direction: Direction::Column,
                    justify: Justify::SpaceBetween,
                    padding_x: 10.0,
                    padding_y: 10.0,
                    bg: Some(if selected { card_sel } else { card }),
                    border: Some(if selected { gold } else { outline }),
                    border_width: if selected { 2.0 } else { 1.5 },
                    radius: 3.0,
                    underline: selected.then_some((3.0, primary)),
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                Some(format!("switcher:focus:{}", win.id)),
            );

            let top_badge = tree.add_node(
                NodeStyle {
                    width: Some(card_w - 20.0),
                    direction: Direction::Row,
                    align_center: true,
                    justify: Justify::SpaceBetween,
                    ..NodeStyle::default()
                },
                WidgetContent::Container,
                None,
            );
            let app_id = win.app_id.as_deref().unwrap_or("window");
            let ic = icon_node(&mut tree, icon_for_app_id(app_id), 20.0, primary);
            let col_pos = win
                .layout
                .pos_in_scrolling_layout
                .map_or_else(|| "FLT".to_owned(), |(c, t)| format!("C{c}:T{t}"));
            let col_lbl = txt(&mut tree, &col_pos, 10.5, gold, true, true, false);
            tree.append_child(top_badge, ic);
            tree.append_child(top_badge, col_lbl);

            let title_text = win.title.as_deref().unwrap_or("Untitled");
            let mid_title = txt(
                &mut tree,
                &truncate_text(title_text, 18),
                12.5,
                text_col,
                true,
                false,
                false,
            );
            let sub_app = txt(
                &mut tree,
                &truncate_text(app_id, 18),
                10.5,
                muted,
                false,
                true,
                false,
            );

            tree.append_child(win_card, top_badge);
            tree.append_child(win_card, mid_title);
            tree.append_child(win_card, sub_app);
            tree.append_child(strip, win_card);
        }
    }

    tree.append_child(panel, strip);
    tree.append_child(outer, panel);
    tree.set_root(outer);
    tree
}

/// Layer-shell spec for the native Polkit Authentication Modal.
#[must_use]
pub fn polkit_spec() -> LayerSpec {
    LayerSpec {
        namespace: "loom-polkit".to_owned(),
        layer: Layer::Overlay,
        anchor: Anchor::empty(),
        width: 440,
        height: 230,
        exclusive_zone: -1,
        margin: (0, 0, 0, 0),
        keyboard: KeyboardInteractivity::Exclusive,
        output_name: None,
    }
}

/// Builds the comic Polkit authentication modal [`UiTree`].
#[must_use]
pub fn build_polkit_tree(state: &ShellAppState, width: u32, height: u32) -> UiTree {
    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.surface);
    let card = s.color(&s.surface_container);
    let primary = s.color(&s.primary);
    let gold = s.color(&s.secondary);
    let error = s.color(&s.error);
    let text_col = s.color(&s.on_surface);
    let muted = s.color(&s.on_surface_variant);
    let outline = s.color(&s.outline);
    let shadow = s.color(&s.shadow);

    let Some(prompt) = state.polkit_prompt.as_ref() else {
        return tree;
    };

    let pw = (width as f32 - 8.0).max(380.0);
    let ph = (height as f32 - 8.0).max(190.0);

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
            gap: 10.0,
            bg: Some(bg),
            border: Some(gold),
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

    let hdr = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            align_center: true,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let ic = icon_node(&mut tree, VectorIcon::Lock, 18.0, gold);
    let title = txt(
        &mut tree,
        "AUTHENTICATION REQUIRED",
        18.0,
        text_col,
        true,
        false,
        true,
    );
    tree.append_child(hdr, ic);
    tree.append_child(hdr, title);

    let msg = txt(
        &mut tree,
        &truncate_text(&prompt.message, 52),
        12.0,
        muted,
        false,
        false,
        false,
    );

    let masked = if prompt.password.is_empty() {
        "Password...".to_owned()
    } else {
        "•".repeat(prompt.password.chars().count().min(32))
    };
    let input_box = tree.add_node(
        NodeStyle {
            width: Some(pw - 32.0),
            height: Some(36.0),
            direction: Direction::Row,
            align_center: true,
            padding_x: 10.0,
            bg: Some(card),
            border: Some(primary),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let pw_lbl = txt(
        &mut tree,
        &masked,
        12.5,
        if prompt.password.is_empty() {
            muted
        } else {
            text_col
        },
        false,
        true,
        false,
    );
    tree.append_child(input_box, pw_lbl);

    let footer = tree.add_node(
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
    let status_lbl = txt(
        &mut tree,
        prompt.status.as_deref().unwrap_or(""),
        11.0,
        error,
        true,
        false,
        false,
    );
    let btns = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            gap: 8.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let cancel_b = pill(&mut tree, "Cancel", card, outline, muted, "polkit:cancel");
    let auth_b = pill(
        &mut tree,
        "Authenticate",
        primary,
        outline,
        s.color(&s.on_primary),
        "polkit:submit",
    );
    tree.append_child(btns, cancel_b);
    tree.append_child(btns, auth_b);
    tree.append_child(footer, status_lbl);
    tree.append_child(footer, btns);

    tree.append_child(panel, hdr);
    tree.append_child(panel, msg);
    tree.append_child(panel, input_box);
    tree.append_child(panel, footer);
    tree.append_child(outer, panel);
    tree.set_root(outer);
    tree
}

fn icon_for_app_id(app_id: &str) -> VectorIcon {
    let lower = app_id.to_ascii_lowercase();
    if lower.contains("ghostty")
        || lower.contains("kitty")
        || lower.contains("alacritty")
        || lower.contains("term")
    {
        VectorIcon::Terminal
    } else if lower.contains("firefox")
        || lower.contains("librewolf")
        || lower.contains("chrom")
        || lower.contains("zen")
    {
        VectorIcon::Browser
    } else if lower.contains("spotify") || lower.contains("music") {
        VectorIcon::Music
    } else if lower.contains("discord") || lower.contains("vesktop") || lower.contains("telegram") {
        VectorIcon::Chat
    } else if lower.contains("file") || lower.contains("nautilus") || lower.contains("nemo") {
        VectorIcon::Folder
    } else {
        VectorIcon::Window
    }
}

fn icon_node(tree: &mut UiTree, icon: VectorIcon, size: f32, color: Color) -> NodeId {
    tree.add_node(
        NodeStyle {
            width: Some(size),
            height: Some(size),
            ..NodeStyle::default()
        },
        WidgetContent::Icon { icon, size, color },
        None,
    )
}

fn txt(
    tree: &mut UiTree,
    text: &str,
    size: f32,
    color: Color,
    bold: bool,
    mono: bool,
    display: bool,
) -> NodeId {
    tree.add_node(
        NodeStyle {
            height: Some(size + 6.0),
            ..NodeStyle::default()
        },
        WidgetContent::Text {
            text: text.to_owned(),
            size,
            color,
            bold,
            mono,
            display,
            align_center: false,
        },
        None,
    )
}

fn pill(
    tree: &mut UiTree,
    label: &str,
    bg: Color,
    border: Color,
    fg: Color,
    action: &str,
) -> NodeId {
    let node = tree.add_node(
        NodeStyle {
            padding_x: 12.0,
            padding_y: 6.0,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some(action.to_owned()),
    );
    let lbl = txt(tree, label, 11.5, fg, true, false, false);
    tree.append_child(node, lbl);
    node
}

fn truncate_text(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}
