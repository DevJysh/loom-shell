//! Unix domain socket IPC server, `/proc/self/status` memory sampler, and config hot-reload
//! directory watcher.

use std::collections::VecDeque;
use std::fs;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use loom_core::config::LoomConfig;
use loom_core::ipc::{socket_path, IpcRequest, IpcResponse};
use loom_qs::wayland::Ping;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tracing::{info, warn};

/// Shared IPC queue bridged to the main Wayland loop.
pub type PendingIpcQueue = Arc<
    Mutex<
        VecDeque<(
            IpcRequest,
            Option<tokio::sync::oneshot::Sender<IpcResponse>>,
        )>,
    >,
>;

/// Reads current process resident set size (`VmRSS`) in KiB from `/proc/self/status`.
#[must_use]
pub fn read_rss_kib() -> u64 {
    let Ok(contents) = fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let num = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            return num;
        }
    }
    0
}

/// Spawns the JSON-line Unix domain socket server at `loom_core::ipc::socket_path()`.
pub fn spawn_ipc_server(pending: PendingIpcQueue, ping: Ping) {
    tokio::spawn(async move {
        let sock_path = socket_path();
        if let Some(parent) = sock_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        if sock_path.exists() {
            if StdUnixStream::connect(&sock_path).is_ok() {
                warn!(
                    "another loom-shell instance is already listening on {}",
                    sock_path.display()
                );
                return;
            }
            let _ = fs::remove_file(&sock_path);
        }

        let listener = match UnixListener::bind(&sock_path) {
            Ok(listener) => listener,
            Err(err) => {
                warn!("failed binding IPC socket {}: {err}", sock_path.display());
                return;
            }
        };

        info!("IPC server listening on {}", sock_path.display());
        loop {
            match listener.accept().await {
                Ok((stream, _addr)) => {
                    let q = Arc::clone(&pending);
                    let p = ping.clone();
                    tokio::spawn(async move {
                        handle_ipc_client(stream, q, p).await;
                    });
                }
                Err(err) => {
                    warn!("IPC accept failed: {err}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }
    });
}

async fn handle_ipc_client(stream: tokio::net::UnixStream, pending: PendingIpcQueue, ping: Ping) {
    let (reader, mut writer) = stream.into_split();
    let mut buf = String::new();
    let mut lines = BufReader::new(reader);
    let read_res = lines.read_line(&mut buf).await;
    if read_res.is_err() || buf.trim().is_empty() {
        return;
    }

    let response = match serde_json::from_str::<IpcRequest>(buf.trim()) {
        Ok(req) => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            if let Ok(mut guard) = pending.lock() {
                guard.push_back((req, Some(tx)));
            }
            ping.ping();
            match tokio::time::timeout(Duration::from_secs(3), rx).await {
                Ok(Ok(resp)) => resp,
                Ok(Err(_)) => IpcResponse::Error {
                    error: "shell dropped IPC request".to_owned(),
                },
                Err(_) => IpcResponse::Error {
                    error: "shell IPC request timed out".to_owned(),
                },
            }
        }
        Err(err) => IpcResponse::Error {
            error: format!("invalid IPC request: {err}"),
        },
    };

    if let Ok(mut line) = serde_json::to_string(&response) {
        line.push('\n');
        let _ = writer.write_all(line.as_bytes()).await;
        let _ = writer.flush().await;
    }
}

/// Starts a debounced recursive filesystem watcher over `~/.config/loom/` for hot reload.
#[must_use]
pub fn start_config_watcher(pending: PendingIpcQueue, ping: Ping) -> Option<RecommendedWatcher> {
    let dir = LoomConfig::config_dir();
    let _ = fs::create_dir_all(&dir);
    let last_push: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));

    let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
        let Ok(event) = res else {
            return;
        };
        if event.kind.is_access() {
            return;
        }
        if let Ok(mut last) = last_push.lock() {
            if last.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
                return;
            }
            *last = Some(Instant::now());
        }
        if let Ok(mut guard) = pending.lock() {
            guard.push_back((IpcRequest::ReloadConfig, None));
        }
        ping.ping();
    })
    .ok()?;

    if let Err(err) = watcher.watch(&dir, RecursiveMode::Recursive) {
        warn!("failed watching config directory {}: {err}", dir.display());
        return None;
    }
    info!("watching {} for live TOML/plugin hot reload", dir.display());
    Some(watcher)
}
