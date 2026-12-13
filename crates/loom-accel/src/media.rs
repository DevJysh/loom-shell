//! Native MPRIS2 D-Bus media player inspection and playback control.

use std::collections::HashMap;

use loom_core::ipc::MediaCommand;
use zbus::zvariant::OwnedValue;
use zbus::{fdo::DBusProxy, Connection};

/// Current playback status of the active MPRIS2 player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaPlaybackStatus {
    /// No active player detected.
    #[default]
    Stopped,
    /// Player is paused.
    Paused,
    /// Track is actively playing.
    Playing,
}

/// Active media player metadata snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaState {
    /// D-Bus bus name (`org.mpris.MediaPlayer2.*`).
    pub bus_name: String,
    /// Display player identity.
    pub player_name: String,
    /// Current track title.
    pub title: String,
    /// Artist names.
    pub artists: Vec<String>,
    /// Album title.
    pub album: String,
    /// Optional artwork URI (`file://...` or `https://...`).
    pub art_url: Option<String>,
    /// Playback status.
    pub status: MediaPlaybackStatus,
    /// Track position in milliseconds.
    pub position_ms: i64,
    /// Total track duration in milliseconds.
    pub length_ms: i64,
}

/// Discovers the highest-priority active MPRIS2 player over the session D-Bus.
pub async fn query_active_media() -> MediaState {
    let Ok(conn) = Connection::session().await else {
        return MediaState::default();
    };
    let Ok(dbus) = DBusProxy::new(&conn).await else {
        return MediaState::default();
    };
    let Ok(names) = dbus.list_names().await else {
        return MediaState::default();
    };

    let players: Vec<String> = names
        .into_iter()
        .map(|n| n.to_string())
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .collect();

    let mut best: Option<MediaState> = None;
    for bus in players {
        if let Some(state) = inspect_player(&conn, &bus).await {
            if state.status == MediaPlaybackStatus::Playing {
                return state;
            }
            if best.is_none() {
                best = Some(state);
            }
        }
    }

    best.unwrap_or_default()
}

/// Dispatches a playback control method (`PlayPause`, `Stop`, `Next`, `Previous`) to the
/// currently active MPRIS2 player.
pub async fn send_media_command(cmd: MediaCommand) {
    let current = query_active_media().await;
    if current.bus_name.is_empty() {
        return;
    }
    let Ok(conn) = Connection::session().await else {
        return;
    };

    let method = match cmd {
        MediaCommand::PlayPause => "PlayPause",
        MediaCommand::Stop => "Stop",
        MediaCommand::Next => "Next",
        MediaCommand::Previous => "Previous",
    };

    let _ = conn
        .call_method(
            Some(current.bus_name.as_str()),
            "/org/mpris/MediaPlayer2",
            Some("org.mpris.MediaPlayer2.Player"),
            method,
            &(),
        )
        .await;
}

async fn inspect_player(conn: &Connection, bus: &str) -> Option<MediaState> {
    let props_proxy = zbus::fdo::PropertiesProxy::builder(conn)
        .destination(bus)
        .ok()?
        .path("/org/mpris/MediaPlayer2")
        .ok()?
        .build()
        .await
        .ok()?;

    let iface =
        zbus::names::InterfaceName::from_static_str("org.mpris.MediaPlayer2.Player").ok()?;
    let all = props_proxy.get_all(iface).await.ok()?;

    let status_str = all
        .get("PlaybackStatus")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_else(|| "Stopped".to_owned());
    let status = match status_str.as_str() {
        "Playing" => MediaPlaybackStatus::Playing,
        "Paused" => MediaPlaybackStatus::Paused,
        _ => MediaPlaybackStatus::Stopped,
    };

    let pos_us = all
        .get("Position")
        .and_then(|v| i64::try_from(v.clone()).ok())
        .unwrap_or(0);

    let meta: HashMap<String, OwnedValue> = all
        .get("Metadata")
        .and_then(|v| HashMap::<String, OwnedValue>::try_from(v.clone()).ok())
        .unwrap_or_default();

    let title = meta
        .get("xesam:title")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    let album = meta
        .get("xesam:album")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    let artists = meta
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
        .unwrap_or_default();
    let art_url = meta
        .get("mpris:artUrl")
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.is_empty());
    let length_us = meta
        .get("mpris:length")
        .and_then(|v| {
            i64::try_from(v.clone()).ok().or_else(|| {
                u64::try_from(v.clone())
                    .ok()
                    .and_then(|u| i64::try_from(u).ok())
            })
        })
        .unwrap_or(0);

    let player_name = bus
        .strip_prefix("org.mpris.MediaPlayer2.")
        .and_then(|rest| rest.split('.').next())
        .unwrap_or("player")
        .to_owned();

    Some(MediaState {
        bus_name: bus.to_owned(),
        player_name,
        title,
        artists,
        album,
        art_url,
        status,
        position_ms: pos_us / 1000,
        length_ms: length_us / 1000,
    })
}

#[cfg(test)]
mod tests {
    use super::{MediaPlaybackStatus, MediaState};

    #[test]
    fn default_media_state_is_stopped() {
        let state = MediaState::default();
        assert_eq!(state.status, MediaPlaybackStatus::Stopped);
        assert_eq!(state.title, "");
    }
}
