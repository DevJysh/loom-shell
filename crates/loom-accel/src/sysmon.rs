//! Hardware telemetry, battery, network, updates, and session uptime collection.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use sysinfo::System;

/// Periodic hardware & session status snapshot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SysmonSnapshot {
    /// Global CPU utilization percentage (`0.0..=100.0`).
    pub cpu_percent: f32,
    /// Used RAM in MiB.
    pub memory_used_mib: u64,
    /// Total installed RAM in MiB.
    pub memory_total_mib: u64,
    /// CPU package or thermal-zone temperature in Celsius.
    pub cpu_temp_celsius: Option<f32>,
    /// Primary battery charge percentage (`0..=100`), if present.
    pub battery_percent: Option<u8>,
    /// True while AC charger is actively charging or full.
    pub battery_charging: bool,
    /// Connected Wi-Fi SSID if online over wireless.
    pub wifi_ssid: Option<String>,
    /// True if any wireless or wired non-loopback interface is up.
    pub network_connected: bool,
    /// Cached pending system updates count.
    pub updates_available: u32,
    /// Host kernel uptime in seconds.
    pub uptime_secs: u64,
    /// Current Loom Shell session screen-time seconds.
    pub screen_time_secs: u64,
    /// Host machine name.
    pub hostname: String,
    /// Active Linux username.
    pub username: String,
}

/// Stateful telemetry collector avoiding process-spawning inside the UI loop.
pub struct SysmonCollector {
    sys: System,
    started_at: Instant,
    last_updates_check: Option<Instant>,
    cached_updates: u32,
    last_wifi_check: Option<Instant>,
    cached_ssid: Option<String>,
}

impl Default for SysmonCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl SysmonCollector {
    /// Creates a new telemetry collector and primes baseline CPU stats.
    #[must_use]
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self {
            sys,
            started_at: Instant::now(),
            last_updates_check: None,
            cached_updates: 0,
            last_wifi_check: None,
            cached_ssid: None,
        }
    }

    /// Samples current hardware telemetry synchronously (called on background tokio blocking pool).
    pub fn sample(&mut self, check_updates: bool) -> SysmonSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let (battery_percent, battery_charging) = read_battery();
        let cpu_temp_celsius = read_cpu_temp();
        let network_connected = has_active_network();

        let should_poll_wifi = self
            .last_wifi_check
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(12));
        if should_poll_wifi {
            self.cached_ssid = if network_connected {
                read_active_wifi_ssid()
            } else {
                None
            };
            self.last_wifi_check = Some(Instant::now());
        }

        if check_updates
            && self
                .last_updates_check
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(1800))
        {
            self.cached_updates = count_pending_updates();
            self.last_updates_check = Some(Instant::now());
        }

        SysmonSnapshot {
            cpu_percent: self.sys.global_cpu_usage(),
            memory_used_mib: self.sys.used_memory() / (1024 * 1024),
            memory_total_mib: self.sys.total_memory() / (1024 * 1024),
            cpu_temp_celsius,
            battery_percent,
            battery_charging,
            wifi_ssid: self.cached_ssid.clone(),
            network_connected,
            updates_available: self.cached_updates,
            uptime_secs: System::uptime(),
            screen_time_secs: self.started_at.elapsed().as_secs(),
            hostname: System::host_name().unwrap_or_else(|| "niri".to_owned()),
            username: std::env::var("USER").unwrap_or_else(|_| "user".to_owned()),
        }
    }
}

fn read_cpu_temp() -> Option<f32> {
    let hwmon_dir = Path::new("/sys/class/hwmon");
    if let Ok(entries) = fs::read_dir(hwmon_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = fs::read_to_string(path.join("name")).unwrap_or_default();
            let trimmed = name.trim();
            if matches!(trimmed, "k10temp" | "coretemp" | "zenpower" | "acpitz") {
                if let Ok(raw) = fs::read_to_string(path.join("temp1_input")) {
                    if let Ok(milli) = raw.trim().parse::<f32>() {
                        return Some(milli / 1000.0);
                    }
                }
            }
        }
    }

    let thermal_dir = Path::new("/sys/class/thermal");
    if let Ok(entries) = fs::read_dir(thermal_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(raw) = fs::read_to_string(path.join("temp")) {
                if let Ok(milli) = raw.trim().parse::<f32>() {
                    if milli > 1000.0 {
                        return Some(milli / 1000.0);
                    }
                }
            }
        }
    }

    None
}

fn read_battery() -> (Option<u8>, bool) {
    let power_dir = Path::new("/sys/class/power_supply");
    let Ok(entries) = fs::read_dir(power_dir) else {
        return (None, false);
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with("BAT") {
            continue;
        }
        let path = entry.path();
        let cap = fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok());
        let status = fs::read_to_string(path.join("status")).unwrap_or_default();
        let charging = matches!(status.trim(), "Charging" | "Full");
        if cap.is_some() {
            return (cap, charging);
        }
    }

    (None, false)
}

fn has_active_network() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name == "lo" {
            continue;
        }
        if let Ok(state) = fs::read_to_string(entry.path().join("operstate")) {
            if state.trim() == "up" {
                return true;
            }
        }
    }
    false
}

fn read_active_wifi_ssid() -> Option<String> {
    let out = std::process::Command::new("nmcli")
        .args(["-t", "-f", "TYPE,NAME", "connection", "show", "--active"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some(ssid) = line.strip_prefix("802-11-wireless:") {
            let trimmed = ssid.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn count_pending_updates() -> u32 {
    let Ok(out) = std::process::Command::new("checkupdates").output() else {
        return 0;
    };
    if !out.status.success() {
        return 0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let count = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count() as u32;
    count
}

#[cfg(test)]
mod tests {
    use super::SysmonCollector;

    #[test]
    fn samples_host_telemetry_cleanly() {
        let mut collector = SysmonCollector::new();
        let snap = collector.sample(false);
        assert!(snap.memory_total_mib > 0);
        assert_ne!(snap.hostname, "");
    }
}
