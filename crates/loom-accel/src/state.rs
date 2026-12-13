//! Unified background daemon state shared with `loom-qs` UI surfaces.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use loom_core::cache::ByteLruCache;
use loom_core::MemoryBudget;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use crate::apps::{
    discover_desktop_entries, discover_path_executables, discover_ssh_hosts, DesktopEntry,
    FrecencyStore,
};
use crate::audio::{query_audio_state, step_spectrum, AudioState};
use crate::brightness::{query_brightness, BrightnessState};
use crate::clipboard::{poll_current_clipboard, ClipboardHistory};
use crate::discover_niri_socket;
use crate::media::{query_active_media, MediaPlaybackStatus, MediaState};
use crate::niri::{query_initial_state, run_event_stream_loop, NiriState};
use crate::notifications::{run_notification_daemon, NotificationStore};
use crate::sysmon::{SysmonCollector, SysmonSnapshot};
use crate::wallpaper::{discover_wallpapers, BusyGrid, DecodedImage};

/// Complete shared system snapshot read by shell surfaces.
#[derive(Debug)]
pub struct ShellSnapshot {
    /// Live Niri compositor state.
    pub niri: NiriState,
    /// Hardware & network telemetry.
    pub sysmon: SysmonSnapshot,
    /// `PipeWire` audio volume & spectrum.
    pub audio: AudioState,
    /// Display backlight brightness.
    pub brightness: BrightnessState,
    /// Active MPRIS2 player metadata.
    pub media: MediaState,
    /// Night-light filter active state.
    pub night_light: bool,
    /// Cached desktop application entries.
    pub desktop_apps: Vec<DesktopEntry>,
    /// Cached `$PATH` executables.
    pub executables: Vec<String>,
    /// Cached `~/.ssh/config` host aliases.
    pub ssh_hosts: Vec<String>,
    /// Discovered wallpaper file paths.
    pub wallpapers: Vec<PathBuf>,
    /// Active wallpaper busy-region complexity map.
    pub busy_grid: BusyGrid,
    /// Bounded clipboard history.
    pub clipboard: ClipboardHistory,
    /// Launcher launch frequency ranking store.
    pub frecency: FrecencyStore,
}

impl Default for ShellSnapshot {
    fn default() -> Self {
        Self {
            niri: NiriState::default(),
            sysmon: SysmonSnapshot::default(),
            audio: AudioState::default(),
            brightness: BrightnessState::default(),
            media: MediaState::default(),
            night_light: false,
            desktop_apps: Vec::new(),
            executables: Vec::new(),
            ssh_hosts: Vec::new(),
            wallpapers: Vec::new(),
            busy_grid: BusyGrid::default(),
            clipboard: ClipboardHistory::new(),
            frecency: FrecencyStore::load(),
        }
    }
}

/// Handle controlling all background `loom-accel` worker tasks.
pub struct AccelDaemon {
    /// Thread-safe snapshot of all system state.
    pub snapshot: Arc<RwLock<ShellSnapshot>>,
    /// Thread-safe notification history & active toasts.
    pub notifications: Arc<RwLock<NotificationStore>>,
    /// Hard-capped LRU image/thumbnail cache.
    pub texture_cache: Arc<RwLock<ByteLruCache<PathBuf, DecodedImage>>>,
    wakeup_tx: UnboundedSender<()>,
    tasks: Vec<JoinHandle<()>>,
}

impl AccelDaemon {
    /// Spawns all background `loom-accel` tasks and returns the daemon handle alongside a
    /// repaint-notification receiver for the Wayland event loop.
    #[must_use]
    pub fn start(budget: MemoryBudget) -> (Self, UnboundedReceiver<()>) {
        let (wakeup_tx, wakeup_rx) = mpsc::unbounded_channel();
        let snapshot = Arc::new(RwLock::new(ShellSnapshot::default()));
        let notifications = Arc::new(RwLock::new(NotificationStore::new()));
        let texture_cache = Arc::new(RwLock::new(ByteLruCache::new(budget.texture_cache_bytes)));

        let mut tasks = Vec::new();

        // 1. Initial synchronous hydration for instant startup (apps, brightness, niri).
        if let Ok(mut guard) = snapshot.write() {
            guard.brightness = query_brightness();
            guard.desktop_apps = discover_desktop_entries();
            guard.executables = discover_path_executables();
            guard.ssh_hosts = discover_ssh_hosts();
            guard.wallpapers = discover_wallpapers();
        }

        // 2. Persistent Niri EventStream listener.
        {
            let snap = Arc::clone(&snapshot);
            let tx = wakeup_tx.clone();
            tasks.push(tokio::spawn(async move {
                if let Some(sock) = crate::discover_niri_socket() {
                    let initial = query_initial_state(&sock).await;
                    if let Ok(mut guard) = snap.write() {
                        guard.niri = initial;
                    }
                    let _ = tx.send(());
                }
                run_event_stream_loop(move |niri_state| {
                    if let Ok(mut guard) = snap.write() {
                        guard.niri = niri_state;
                    }
                    let _ = tx.send(());
                })
                .await;
            }));
        }

        // 3. Hardware telemetry, audio & MPRIS polling task (2s cadence, off UI thread).
        {
            let snap = Arc::clone(&snapshot);
            let tx = wakeup_tx.clone();
            tasks.push(tokio::spawn(async move {
                let collector = Arc::new(std::sync::Mutex::new(SysmonCollector::new()));
                let mut tick = tokio::time::interval(Duration::from_secs(2));
                loop {
                    tick.tick().await;
                    let col = Arc::clone(&collector);
                    let sysmon = tokio::task::spawn_blocking(move || {
                        col.lock().map(|mut g| g.sample(true)).unwrap_or_default()
                    })
                    .await
                    .unwrap_or_default();
                    let mut audio = query_audio_state().await;
                    let media = query_active_media().await;
                    let playing = media.status == MediaPlaybackStatus::Playing;
                    if let Ok(guard) = snap.read() {
                        audio.spectrum = guard.audio.spectrum;
                    }
                    audio.spectrum = step_spectrum(audio.spectrum, playing, audio.muted, 0.5);

                    if let Ok(mut guard) = snap.write() {
                        guard.sysmon = sysmon;
                        guard.audio = audio;
                        guard.media = media;
                    }
                    let _ = tx.send(());
                }
            }));
        }

        // 4. Clipboard history watcher (1.5s lightweight check).
        {
            let snap = Arc::clone(&snapshot);
            let tx = wakeup_tx.clone();
            tasks.push(tokio::spawn(async move {
                let mut last_seen = String::new();
                let mut tick = tokio::time::interval(Duration::from_millis(1500));
                loop {
                    tick.tick().await;
                    if let Some(clip) = poll_current_clipboard().await {
                        if clip != last_seen {
                            last_seen.clone_from(&clip);
                            if let Ok(mut guard) = snap.write() {
                                guard.clipboard.record(clip);
                            }
                            let _ = tx.send(());
                        }
                    }
                }
            }));
        }

        // 5. Freedesktop Notifications D-Bus server.
        {
            let store = Arc::clone(&notifications);
            let tx = wakeup_tx.clone();
            tasks.push(tokio::spawn(async move {
                run_notification_daemon(store, tx).await;
            }));
        }

        // 6. Desktop application & wallpaper refresh (every 60s).
        {
            let snap = Arc::clone(&snapshot);
            tasks.push(tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(60));
                tick.tick().await;
                loop {
                    tick.tick().await;
                    let (apps, bins, walls) = tokio::task::spawn_blocking(|| {
                        (
                            discover_desktop_entries(),
                            discover_path_executables(),
                            discover_wallpapers(),
                        )
                    })
                    .await
                    .unwrap_or_default();
                    if let Ok(mut guard) = snap.write() {
                        guard.desktop_apps = apps;
                        guard.executables = bins;
                        guard.wallpapers = walls;
                    }
                }
            }));
        }

        (
            Self {
                snapshot,
                notifications,
                texture_cache,
                wakeup_tx,
                tasks,
            },
            wakeup_rx,
        )
    }

    /// Triggers an immediate UI repaint notification.
    pub fn notify_repaint(&self) {
        let _ = self.wakeup_tx.send(());
    }

    /// Returns whether `$NIRI_SOCKET` was discovered at runtime.
    #[must_use]
    pub fn has_niri_socket() -> bool {
        discover_niri_socket().is_some()
    }
}

impl Drop for AccelDaemon {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}
