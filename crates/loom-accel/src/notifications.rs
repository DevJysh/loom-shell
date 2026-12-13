//! Freedesktop `org.freedesktop.Notifications` D-Bus daemon and bounded history store.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc::UnboundedSender;
use tracing::{info, warn};
use zbus::zvariant::OwnedValue;

/// Maximum notification history retained in memory.
pub const MAX_STORED_NOTIFICATIONS: usize = 100;

/// Desktop notification urgency level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Urgency {
    /// Low urgency background notice.
    Low,
    /// Normal desktop notification.
    #[default]
    Normal,
    /// Critical high-priority notification.
    Critical,
}

/// Stored desktop notification record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEntry {
    /// Monotonic notification identifier.
    pub id: u32,
    /// Sending application name.
    pub app_name: String,
    /// Bold summary title.
    pub summary: String,
    /// Optional body copy.
    pub body: String,
    /// Notification urgency.
    pub urgency: Urgency,
    /// Optional progress percentage (`0..=100`) parsed from hints.
    pub progress: Option<u8>,
    /// Creation timestamp in Unix epoch milliseconds.
    pub created_ms: u64,
    /// Toast expire timeout in milliseconds (`None` uses shell default).
    pub expire_timeout_ms: Option<u64>,
    /// True once dismissed from toast banner (still preserved in history until cleared).
    pub toast_dismissed: bool,
}

/// Thread-safe bounded notification store.
#[derive(Debug, Default)]
pub struct NotificationStore {
    next_id: u32,
    /// Do-Not-Disturb mode silences popup toasts while still recording history.
    pub dnd: bool,
    entries: VecDeque<NotificationEntry>,
}

impl NotificationStore {
    /// Creates an empty notification store.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_id: 1,
            dnd: false,
            entries: VecDeque::with_capacity(MAX_STORED_NOTIFICATIONS),
        }
    }

    /// Inserts or replaces a notification and enforces the 100-entry cap.
    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        app_name: String,
        replaces_id: u32,
        summary: String,
        body: String,
        urgency: Urgency,
        progress: Option<u8>,
        expire_timeout_ms: Option<u64>,
    ) -> u32 {
        let now = now_epoch_ms();
        let assigned_id = if replaces_id > 0 {
            if let Some(existing) = self.entries.iter_mut().find(|n| n.id == replaces_id) {
                existing.app_name = app_name;
                existing.summary = summary;
                existing.body = body;
                existing.urgency = urgency;
                existing.progress = progress;
                existing.created_ms = now;
                existing.expire_timeout_ms = expire_timeout_ms;
                existing.toast_dismissed = false;
                return replaces_id;
            }
            replaces_id
        } else {
            let id = self.next_id;
            self.next_id = self.next_id.saturating_add(1).max(1);
            id
        };

        while self.entries.len() >= MAX_STORED_NOTIFICATIONS {
            self.entries.pop_back();
        }

        self.entries.push_front(NotificationEntry {
            id: assigned_id,
            app_name,
            summary,
            body,
            urgency,
            progress,
            created_ms: now,
            expire_timeout_ms,
            toast_dismissed: false,
        });
        assigned_id
    }

    /// Marks a specific notification toast dismissed.
    pub fn dismiss(&mut self, id: u32) {
        if let Some(item) = self.entries.iter_mut().find(|n| n.id == id) {
            item.toast_dismissed = true;
        }
    }

    /// Removes a specific notification from history.
    pub fn remove(&mut self, id: u32) {
        self.entries.retain(|n| n.id != id);
    }

    /// Clears all stored notification history.
    pub fn clear_all(&mut self) {
        self.entries.clear();
    }

    /// Returns stored notifications ordered newest first.
    #[must_use]
    pub fn all(&self) -> Vec<NotificationEntry> {
        self.entries.iter().cloned().collect()
    }

    /// Returns currently visible active toast notifications respecting `dnd` and timeouts.
    #[must_use]
    pub fn active_toasts(&self, default_timeout_ms: u64) -> Vec<NotificationEntry> {
        if self.dnd {
            return Vec::new();
        }
        let now = now_epoch_ms();
        self.entries
            .iter()
            .filter(|n| !n.toast_dismissed)
            .filter(|n| {
                let limit = n.expire_timeout_ms.unwrap_or(default_timeout_ms);
                limit == 0 || now.saturating_sub(n.created_ms) <= limit
            })
            .take(4)
            .cloned()
            .collect()
    }

    /// Total count of stored notifications.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when notification history is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

struct NotificationDaemon {
    store: Arc<RwLock<NotificationStore>>,
    wakeup: UnboundedSender<()>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
#[allow(
    clippy::too_many_arguments,
    clippy::unused_self,
    clippy::used_underscore_binding,
    clippy::needless_pass_by_value
)]
impl NotificationDaemon {
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let _ = (&app_icon, &actions);
        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v.clone()).ok())
            .map_or(Urgency::Normal, |lvl| match lvl {
                0 => Urgency::Low,
                2 => Urgency::Critical,
                _ => Urgency::Normal,
            });
        let progress = hints
            .get("value")
            .and_then(|v| i32::try_from(v.clone()).ok())
            .map(|p| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    p.clamp(0, 100) as u8
                }
            });
        let timeout_ms = if expire_timeout > 0 {
            #[allow(clippy::cast_sign_loss)]
            Some(expire_timeout as u64)
        } else {
            None
        };

        let id = if let Ok(mut guard) = self.store.write() {
            guard.push(
                app_name,
                replaces_id,
                summary,
                body,
                urgency,
                progress,
                timeout_ms,
            )
        } else {
            0
        };
        let _ = self.wakeup.send(());
        id
    }

    fn close_notification(&self, id: u32) {
        if let Ok(mut guard) = self.store.write() {
            guard.dismiss(id);
        }
        let _ = self.wakeup.send(());
    }

    fn get_capabilities(&self) -> Vec<String> {
        vec![
            "body".to_owned(),
            "body-markup".to_owned(),
            "persistence".to_owned(),
            "actions".to_owned(),
        ]
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "Loom Shell".to_owned(),
            "DevJysh".to_owned(),
            env!("CARGO_PKG_VERSION").to_owned(),
            "1.2".to_owned(),
        )
    }
}

/// Attempts to register `org.freedesktop.Notifications` on the session D-Bus and keeps the
/// connection alive until `shutdown` fires.
pub async fn run_notification_daemon(
    store: Arc<RwLock<NotificationStore>>,
    wakeup: UnboundedSender<()>,
) {
    let daemon = NotificationDaemon { store, wakeup };
    let builder = match zbus::connection::Builder::session() {
        Ok(b) => b,
        Err(err) => {
            warn!("session D-Bus unavailable for notifications: {err}");
            return;
        }
    };

    match builder
        .name("org.freedesktop.Notifications")
        .and_then(|b| b.serve_at("/org/freedesktop/Notifications", daemon))
    {
        Ok(ready) => match ready.build().await {
            Ok(_conn) => {
                info!("registered org.freedesktop.Notifications daemon");
                std::future::pending::<()>().await;
            }
            Err(err) => {
                warn!("notifications bus name unavailable (running local store only): {err}");
            }
        },
        Err(err) => {
            warn!("failed to configure notification service: {err}");
        }
    }
}

#[must_use]
#[allow(clippy::cast_possible_truncation)]
fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::{NotificationStore, Urgency, MAX_STORED_NOTIFICATIONS};

    #[test]
    fn enforces_notification_history_cap() {
        let mut store = NotificationStore::new();
        for i in 0..150_u32 {
            store.push(
                "app".to_owned(),
                0,
                format!("msg {i}"),
                String::new(),
                Urgency::Normal,
                None,
                None,
            );
        }
        assert_eq!(store.len(), MAX_STORED_NOTIFICATIONS);
    }
}
