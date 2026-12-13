//! Native backlight reader and `logind` D-Bus brightness control.

use std::fs;
use std::path::{Path, PathBuf};

/// Current display backlight snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrightnessState {
    /// Current brightness percentage (`1..=100`).
    pub percent: u8,
    /// Sysfs backlight device directory name (e.g. `intel_backlight`, `amdgpu_bl0`).
    pub device: Option<String>,
    /// Maximum hardware raw brightness value.
    pub max_brightness: u64,
}

impl Default for BrightnessState {
    fn default() -> Self {
        Self {
            percent: 100,
            device: None,
            max_brightness: 100,
        }
    }
}

/// Discovers the first hardware backlight device under `/sys/class/backlight`.
#[must_use]
pub fn query_brightness() -> BrightnessState {
    let base = Path::new("/sys/class/backlight");
    let Ok(entries) = fs::read_dir(base) else {
        return BrightnessState::default();
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(state) = read_device_brightness(&path) {
            return state;
        }
    }
    BrightnessState::default()
}

fn read_device_brightness(dir: &Path) -> Option<BrightnessState> {
    let cur = fs::read_to_string(dir.join("brightness"))
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    let max = fs::read_to_string(dir.join("max_brightness"))
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?
        .max(1);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let percent = ((cur as f64 / max as f64) * 100.0)
        .round()
        .clamp(1.0, 100.0) as u8;
    let device = dir.file_name().and_then(|n| n.to_str()).map(str::to_owned);

    Some(BrightnessState {
        percent,
        device,
        max_brightness: max,
    })
}

/// Steps hardware display brightness by `delta_pct` (e.g. `+5` or `-5`) via `logind` D-Bus,
/// falling back to direct sysfs write if permitted.
pub async fn step_brightness(delta_pct: i8) -> BrightnessState {
    let current = query_brightness();
    let Some(ref dev_name) = current.device else {
        return current;
    };

    let target_pct = current
        .percent
        .saturating_add_signed(delta_pct)
        .clamp(2, 100);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let target_raw = ((f64::from(target_pct) / 100.0) * (current.max_brightness as f64))
        .round()
        .clamp(1.0, current.max_brightness as f64) as u32;

    if set_via_logind(dev_name, target_raw).await.is_err() {
        let sys_path = PathBuf::from("/sys/class/backlight")
            .join(dev_name)
            .join("brightness");
        let _ = fs::write(sys_path, target_raw.to_string());
    }

    query_brightness()
}

/// Sets backlight brightness to an explicit percentage (`2..=100`).
pub async fn set_brightness_percent(percent: u8) -> BrightnessState {
    let current = query_brightness();
    let Some(ref dev_name) = current.device else {
        return current;
    };
    let clamped = percent.clamp(2, 100);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let target_raw = ((f64::from(clamped) / 100.0) * (current.max_brightness as f64))
        .round()
        .clamp(1.0, current.max_brightness as f64) as u32;

    if set_via_logind(dev_name, target_raw).await.is_err() {
        let sys_path = PathBuf::from("/sys/class/backlight")
            .join(dev_name)
            .join("brightness");
        let _ = fs::write(sys_path, target_raw.to_string());
    }

    query_brightness()
}

async fn set_via_logind(device: &str, value: u32) -> zbus::Result<()> {
    let conn = zbus::Connection::system().await?;
    conn.call_method(
        Some("org.freedesktop.login1"),
        "/org/freedesktop/login1/session/auto",
        Some("org.freedesktop.login1.Session"),
        "SetBrightness",
        &("backlight", device, value),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::query_brightness;

    #[test]
    fn query_brightness_returns_bounded_percentage() {
        let state = query_brightness();
        assert!((1..=100).contains(&state.percent));
    }
}
