//! `PipeWire` audio volume, mute, microphone, and reactive spectrum state.

use tokio::process::Command;

/// Snapshot of system audio and equalizer levels.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioState {
    /// Master sink output volume percentage (`0..=150`).
    pub volume_percent: u8,
    /// True if master audio output is muted.
    pub muted: bool,
    /// True if default microphone source is muted.
    pub mic_muted: bool,
    /// Normalized 12-band equalizer envelope (`0.0..=1.0`).
    pub spectrum: [f32; 12],
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            volume_percent: 60,
            muted: false,
            mic_muted: false,
            spectrum: [0.0; 12],
        }
    }
}

/// Queries current `PipeWire` sink & source state via `wpctl`.
pub async fn query_audio_state() -> AudioState {
    let mut state = AudioState::default();

    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .await
    {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout);
            parse_wpctl_volume(&line, &mut state.volume_percent, &mut state.muted);
        }
    }

    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .output()
        .await
    {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout);
            let mut unused_vol = 0_u8;
            parse_wpctl_volume(&line, &mut unused_vol, &mut state.mic_muted);
        }
    }

    state
}

/// Adjusts master output volume (`"+5%"`, `"-5%"`, or `"0.65"`).
pub async fn adjust_volume(delta_arg: &str) -> AudioState {
    let _ = Command::new("wpctl")
        .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", delta_arg])
        .status()
        .await;
    query_audio_state().await
}

/// Toggles master output mute.
pub async fn toggle_mute() -> AudioState {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .status()
        .await;
    query_audio_state().await
}

/// Toggles default microphone source mute.
pub async fn toggle_mic_mute() -> AudioState {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .status()
        .await;
    query_audio_state().await
}

/// Advances calm harmonic spectrum envelope bars when media is actively playing.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn step_spectrum(prev: [f32; 12], playing: bool, muted: bool, phase: f32) -> [f32; 12] {
    let mut out = [0.0_f32; 12];
    for (idx, item) in out.iter_mut().enumerate() {
        let target = if playing && !muted {
            let f = idx as f32;
            let wave = (phase * (1.8 + f * 0.27) + f * 0.7).sin() * 0.32
                + (phase * (3.1 + f * 0.19) + f * 1.3).cos() * 0.22;
            (0.45 + wave).clamp(0.12, 0.96)
        } else {
            0.0
        };
        *item = prev[idx] * 0.65 + target * 0.35;
        if *item < 0.01 {
            *item = 0.0;
        }
    }
    out
}

/// Parses output such as `"Volume: 0.60 [MUTED]"`.
pub fn parse_wpctl_volume(output: &str, volume_out: &mut u8, muted_out: &mut bool) {
    *muted_out = output.contains("[MUTED]");
    for token in output.split_whitespace() {
        if let Ok(val) = token.parse::<f32>() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pct = (val * 100.0).round().clamp(0.0, 150.0) as u8;
            *volume_out = pct;
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_wpctl_volume, step_spectrum};

    #[test]
    fn parses_wpctl_output_variants() {
        let mut vol = 0_u8;
        let mut muted = false;
        parse_wpctl_volume("Volume: 0.60\n", &mut vol, &mut muted);
        assert_eq!(vol, 60);
        assert!(!muted);

        parse_wpctl_volume("Volume: 0.35 [MUTED]\n", &mut vol, &mut muted);
        assert_eq!(vol, 35);
        assert!(muted);
    }

    #[test]
    fn spectrum_decays_to_zero_when_stopped() {
        let mut bars = step_spectrum([0.8; 12], false, false, 1.0);
        for _ in 0..20 {
            bars = step_spectrum(bars, false, false, 1.0);
        }
        assert!(bars.iter().all(|&b| b == 0.0));
    }
}
