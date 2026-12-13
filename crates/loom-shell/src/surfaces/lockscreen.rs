//! Native `ext-session-lock-v1` Lockscreen surface, PAM authenticator, and `logind` sleep watcher.

#![allow(clippy::cast_precision_loss)]

use std::collections::VecDeque;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Local;
use loom_accel::media::MediaPlaybackStatus;
use loom_core::ipc::{IpcRequest, IpcResponse, SessionCommand};
use loom_core::palette::Color;
use loom_qs::arena::{Direction, Justify, NodeId, NodeStyle, UiTree, VectorIcon, WidgetContent};
use loom_qs::wayland::Ping;
use pam_client::conv_mock::Conversation;
use pam_client::{Context, Flag};
use tracing::{debug, info, warn};
use zbus::export::futures_core::Stream;
use zbus::Proxy;

use crate::state::ShellAppState;

/// Shared IPC command queue bridged between background Tokio watchers and the Wayland loop.
pub type LockIpcQueue = Arc<
    Mutex<
        VecDeque<(
            IpcRequest,
            Option<tokio::sync::oneshot::Sender<IpcResponse>>,
        )>,
    >,
>;

/// Candidate PAM service profiles checked in order against `/etc/pam.d/`.
const PAM_SERVICE_CANDIDATES: &[&str] = &[
    "swaylock",
    "hyprlock",
    "system-auth",
    "login",
    "common-auth",
];

/// Detects an available PAM service profile from `/etc/pam.d/`.
#[must_use]
pub fn detect_pam_service() -> &'static str {
    for candidate in PAM_SERVICE_CANDIDATES {
        if Path::new("/etc/pam.d").join(candidate).is_file() {
            return candidate;
        }
    }
    "login"
}

/// Verifies `username` and `password` synchronously via `pam-client`.
///
/// Passwords are never logged or retained past this call.
///
/// # Errors
/// Returns a concise sanitized authentication failure message.
pub fn verify_pam_password(username: &str, password: &str) -> Result<(), String> {
    if username.trim().is_empty() {
        return Err("Unable to determine active user account".to_owned());
    }
    if password.is_empty() {
        return Err("Enter your password to unlock".to_owned());
    }

    let service = detect_pam_service();
    let conv = Conversation::with_credentials(username, password);
    let mut ctx = Context::new(service, Some(username), conv)
        .map_err(|err| format!("PAM init error ({service}): {err}"))?;

    ctx.authenticate(Flag::NONE)
        .map_err(|err| format!("Authentication failed ({err})"))
}

/// Spawns a background D-Bus listener on `org.freedesktop.login1.Manager.PrepareForSleep`.
///
/// When the system prepares to suspend (`sleeping == true`) and `lock_on_suspend` is enabled,
/// pushes [`IpcRequest::Session`] with [`SessionCommand::Lock`] and wakes the Wayland loop.
pub fn spawn_logind_sleep_watcher(
    pending_ipc: LockIpcQueue,
    lock_on_suspend: Arc<AtomicBool>,
    ping: Ping,
) {
    tokio::spawn(async move {
        let conn = match zbus::Connection::system().await {
            Ok(conn) => conn,
            Err(err) => {
                warn!("system D-Bus unavailable; logind PrepareForSleep watcher disabled: {err}");
                return;
            }
        };

        let proxy = match Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await
        {
            Ok(proxy) => proxy,
            Err(err) => {
                warn!("failed constructing logind D-Bus proxy: {err}");
                return;
            }
        };

        let mut stream = match proxy.receive_signal("PrepareForSleep").await {
            Ok(stream) => stream,
            Err(err) => {
                warn!("failed subscribing to PrepareForSleep signal: {err}");
                return;
            }
        };

        info!("subscribed to logind PrepareForSleep auto-lock signal");
        loop {
            let next_msg = std::future::poll_fn(|cx| Pin::new(&mut stream).poll_next(cx)).await;
            let Some(msg) = next_msg else {
                break;
            };
            if let Ok(sleeping) = msg.body().deserialize::<bool>() {
                debug!("logind PrepareForSleep({sleeping}) received");
                if sleeping && lock_on_suspend.load(Ordering::Relaxed) {
                    if let Ok(mut q) = pending_ipc.lock() {
                        q.push_back((
                            IpcRequest::Session {
                                action: SessionCommand::Lock,
                            },
                            None,
                        ));
                    }
                    ping.ping();
                }
            }
        }
    });
}

/// Builds the full-screen Anastasya comic lockscreen [`UiTree`] for an `ext-session-lock-v1` output.
#[must_use]
pub fn build_lockscreen_tree(state: &mut ShellAppState, width: u32, height: u32) -> UiTree {
    let wall_frame = state.ensure_wallpaper_frame(width, height);
    let wall_scrim = wall_frame
        .as_ref()
        .map(|_| match state.config.theme.theme.mode {
            loom_core::ThemeMode::Dark => Color::rgba(10, 14, 22, 145),
            loom_core::ThemeMode::Light => Color::rgba(234, 241, 248, 150),
        });

    let mut tree = UiTree::new();
    let s = &state.scheme;
    let (bw, radius, grain, shadow_scale) = state.style_metrics();
    let bg = s.color(&s.background);
    let surface = s.color(&s.surface);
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

    let root_w = (width as f32).max(640.0);
    let root_h = (height as f32).max(480.0);

    let root = tree.add_node(
        NodeStyle {
            width: Some(root_w),
            height: Some(root_h),
            direction: Direction::Column,
            justify: Justify::SpaceBetween,
            align_center: true,
            padding_x: 24.0,
            padding_y: 22.0,
            bg: Some(bg),
            bg_image: wall_frame,
            bg_scrim: wall_scrim,
            paper_grain: grain.max(0.03),
            halftone: 0.025,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let snap = state.accel.snapshot.read().ok();
    let sys = snap.as_ref().map(|g| g.sysmon.clone()).unwrap_or_default();
    let media = snap.as_ref().map(|g| g.media.clone()).unwrap_or_default();
    drop(snap);

    // ── Top Status Bar Strip ──
    let top_strip = tree.add_node(
        NodeStyle {
            width: Some((root_w - 48.0).min(1240.0)),
            direction: Direction::Row,
            justify: Justify::SpaceBetween,
            align_center: true,
            padding_x: 14.0,
            padding_y: 8.0,
            bg: Some(surface),
            border: Some(outline),
            border_width: bw,
            radius: radius.max(3.0),
            shadow: (shadow_scale > 0.1).then_some((
                2.0 * shadow_scale,
                2.0 * shadow_scale,
                shadow,
            )),
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let left_brand = row(&mut tree, 8.0);
    let crest = icon_node(&mut tree, VectorIcon::Snowflake, 16.0, primary);
    let brand_lbl = txt(&mut tree, "LOOM LOCK", 15.0, text_col, true, false, true);
    let host_lbl = txt(
        &mut tree,
        &format!("@ {}", sys.hostname),
        12.0,
        muted,
        false,
        true,
        false,
    );
    tree.append_child(left_brand, crest);
    tree.append_child(left_brand, brand_lbl);
    tree.append_child(left_brand, host_lbl);

    let right_pills = row(&mut tree, 10.0);
    let net_label = if sys.network_connected {
        sys.wifi_ssid.as_deref().unwrap_or("Online").to_owned()
    } else {
        "Offline".to_owned()
    };
    let net_pill = status_chip(
        &mut tree,
        if sys.network_connected {
            VectorIcon::Wifi
        } else {
            VectorIcon::WifiOff
        },
        &net_label,
        card_hi,
        outline_var,
        primary,
        text_col,
    );
    tree.append_child(right_pills, net_pill);

    if let Some(pct) = sys.battery_percent {
        let bat_pill = status_chip(
            &mut tree,
            VectorIcon::Battery,
            &format!("{pct}%"),
            card_hi,
            outline_var,
            gold,
            text_col,
        );
        tree.append_child(right_pills, bat_pill);
    }

    tree.append_child(top_strip, left_brand);
    tree.append_child(top_strip, right_pills);
    tree.append_child(root, top_strip);

    // ── Center Editorial Lock Card ──
    let now = Local::now();
    let clock_str = now.format("%H:%M").to_string();
    let date_str = now.format("%A, %B %d").to_string();

    let center_card = tree.add_node(
        NodeStyle {
            width: Some(460.0),
            direction: Direction::Column,
            align_center: true,
            padding_x: 28.0,
            padding_y: 26.0,
            gap: 12.0,
            bg: Some(card),
            border: Some(primary),
            border_width: bw.max(2.0),
            radius: radius.max(4.0),
            shadow: (shadow_scale > 0.1).then_some((
                5.0 * shadow_scale,
                5.0 * shadow_scale,
                shadow,
            )),
            paper_grain: grain,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );

    let clock_node = txt(&mut tree, &clock_str, 74.0, text_col, true, false, true);
    let date_node = txt(&mut tree, &date_str, 13.5, gold, true, true, false);
    tree.append_child(center_card, clock_node);
    tree.append_child(center_card, date_node);

    let user_pill = status_chip(
        &mut tree,
        VectorIcon::Lock,
        &sys.username,
        card_hi,
        outline,
        primary,
        text_col,
    );
    tree.append_child(center_card, user_pill);

    // Password input box + reveal toggle + submit button
    let input_row = row(&mut tree, 8.0);
    let masked_display = if state.lockscreen.password.is_empty() {
        "Enter password...".to_owned()
    } else if state.lockscreen.reveal_password {
        state.lockscreen.password.clone()
    } else {
        "•".repeat(state.lockscreen.password.chars().count().min(36))
    };
    let input_fg = if state.lockscreen.password.is_empty() {
        muted
    } else {
        text_col
    };
    let input_border = if state.lockscreen.error_message.is_some() {
        error
    } else {
        primary
    };

    let pw_box = tree.add_node(
        NodeStyle {
            width: Some(268.0),
            height: Some(38.0),
            direction: Direction::Row,
            align_center: true,
            padding_x: 12.0,
            bg: Some(surface),
            border: Some(input_border),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some("lock:submit".to_owned()),
    );
    let pw_lbl = txt(
        &mut tree,
        &masked_display,
        13.0,
        input_fg,
        false,
        true,
        false,
    );
    tree.append_child(pw_box, pw_lbl);

    if state.config.lockscreen.show_password_reveal {
        let reveal_btn = tree.add_node(
            NodeStyle {
                width: Some(38.0),
                height: Some(38.0),
                direction: Direction::Row,
                align_center: true,
                justify: Justify::Center,
                bg: Some(if state.lockscreen.reveal_password {
                    s.color(&s.primary_container)
                } else {
                    card_hi
                }),
                border: Some(outline),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            Some("lock:reveal".to_owned()),
        );
        let eye = icon_node(
            &mut tree,
            VectorIcon::Eye,
            16.0,
            if state.lockscreen.reveal_password {
                gold
            } else {
                text_col
            },
        );
        tree.append_child(reveal_btn, eye);
        tree.append_child(input_row, pw_box);
        tree.append_child(input_row, reveal_btn);
    } else {
        tree.append_child(input_row, pw_box);
    }

    let submit_btn = tree.add_node(
        NodeStyle {
            width: Some(82.0),
            height: Some(38.0),
            direction: Direction::Row,
            align_center: true,
            justify: Justify::Center,
            bg: Some(primary),
            border: Some(outline),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        Some("lock:submit".to_owned()),
    );
    let unlock_lbl = txt(
        &mut tree,
        "UNLOCK",
        13.0,
        s.color(&s.on_primary),
        true,
        false,
        true,
    );
    tree.append_child(submit_btn, unlock_lbl);

    tree.append_child(input_row, submit_btn);
    tree.append_child(center_card, input_row);

    if state.lockscreen.caps_lock && state.config.lockscreen.show_caps_lock {
        let caps_pill = tree.add_node(
            NodeStyle {
                padding_x: 10.0,
                padding_y: 4.0,
                bg: Some(s.color(&s.secondary_container)),
                border: Some(gold),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let caps_txt = txt(&mut tree, "CAPS LOCK IS ON", 11.0, gold, true, true, false);
        tree.append_child(caps_pill, caps_txt);
        tree.append_child(center_card, caps_pill);
    }

    if let Some(err) = state.lockscreen.error_message.as_deref() {
        let err_pill = tree.add_node(
            NodeStyle {
                width: Some(404.0),
                padding_x: 10.0,
                padding_y: 6.0,
                bg: Some(surface),
                border: Some(error),
                border_width: 1.5,
                radius: 3.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let err_txt = txt(&mut tree, err, 11.5, error, true, false, false);
        tree.append_child(err_pill, err_txt);
        tree.append_child(center_card, err_pill);
    }

    tree.append_child(root, center_card);

    // ── Bottom Media Deck (or spacer) ──
    if state.config.lockscreen.show_media && !media.title.is_empty() {
        let media_bar = tree.add_node(
            NodeStyle {
                width: Some(460.0),
                direction: Direction::Row,
                align_center: true,
                justify: Justify::SpaceBetween,
                padding_x: 14.0,
                padding_y: 10.0,
                gap: 10.0,
                bg: Some(card),
                border: Some(outline),
                border_width: bw,
                radius: radius.max(3.0),
                shadow: (shadow_scale > 0.1).then_some((
                    3.0 * shadow_scale,
                    3.0 * shadow_scale,
                    shadow,
                )),
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );

        let info_col = tree.add_node(
            NodeStyle {
                direction: Direction::Column,
                flex_grow: 1.0,
                gap: 2.0,
                ..NodeStyle::default()
            },
            WidgetContent::Container,
            None,
        );
        let track = txt(
            &mut tree,
            &truncate_text(&media.title, 34),
            12.5,
            text_col,
            true,
            false,
            false,
        );
        let artist_str = if media.artists.is_empty() {
            if media.player_name.is_empty() {
                "Playing Media".to_owned()
            } else {
                media.player_name.clone()
            }
        } else {
            media.artists.join(", ")
        };
        let artist = txt(&mut tree, &artist_str, 11.0, muted, false, false, false);
        tree.append_child(info_col, track);
        tree.append_child(info_col, artist);

        let ctrls = row(&mut tree, 6.0);
        let prev_b = icon_tile(
            &mut tree,
            VectorIcon::Prev,
            card_hi,
            outline_var,
            text_col,
            "media:prev",
        );
        let play_icon = if media.status == MediaPlaybackStatus::Playing {
            VectorIcon::Pause
        } else {
            VectorIcon::Play
        };
        let play_b = icon_tile(
            &mut tree,
            play_icon,
            s.color(&s.primary_container),
            primary,
            text_col,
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
        tree.append_child(ctrls, prev_b);
        tree.append_child(ctrls, play_b);
        tree.append_child(ctrls, next_b);

        tree.append_child(media_bar, info_col);
        tree.append_child(media_bar, ctrls);
        tree.append_child(root, media_bar);
    } else {
        let hint = txt(
            &mut tree,
            "Type password and press Enter to unlock",
            11.0,
            muted,
            false,
            true,
            false,
        );
        tree.append_child(root, hint);
    }

    tree.set_root(root);
    tree
}

fn row(tree: &mut UiTree, gap: f32) -> NodeId {
    tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            align_center: true,
            gap,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    )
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

fn status_chip(
    tree: &mut UiTree,
    icon: VectorIcon,
    label: &str,
    bg: Color,
    border: Color,
    icon_col: Color,
    text_col: Color,
) -> NodeId {
    let chip = tree.add_node(
        NodeStyle {
            direction: Direction::Row,
            align_center: true,
            gap: 6.0,
            padding_x: 10.0,
            padding_y: 4.0,
            bg: Some(bg),
            border: Some(border),
            border_width: 1.5,
            radius: 3.0,
            ..NodeStyle::default()
        },
        WidgetContent::Container,
        None,
    );
    let ic = icon_node(tree, icon, 14.0, icon_col);
    let lb = txt(tree, label, 11.5, text_col, true, true, false);
    tree.append_child(chip, ic);
    tree.append_child(chip, lb);
    chip
}

fn icon_tile(
    tree: &mut UiTree,
    icon: VectorIcon,
    bg: Color,
    border: Color,
    color: Color,
    action: &str,
) -> NodeId {
    let node = tree.add_node(
        NodeStyle {
            width: Some(32.0),
            height: Some(32.0),
            direction: Direction::Row,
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
    let ic = icon_node(tree, icon, 14.0, color);
    tree.append_child(node, ic);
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

#[cfg(test)]
mod tests {
    use super::detect_pam_service;

    #[test]
    fn pam_service_returns_non_empty_profile() {
        assert_ne!(detect_pam_service(), "");
    }
}
