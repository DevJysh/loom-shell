//! Critically damped spring physics for smooth, jitter-free animations.

use serde::{Deserialize, Serialize};

/// Motion tuning preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MotionPreset {
    /// Serene, critically damped curves with zero overshoot.
    #[default]
    Calm,
    /// Slightly crisper response while maintaining zero bounce.
    Snappy,
    /// Instant transitions respecting accessibility reduced-motion preferences.
    Instant,
}

/// Physical spring parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    /// Spring stiffness coefficient.
    pub stiffness: f32,
    /// Damping coefficient (`2 * sqrt(stiffness)` is critically damped).
    pub damping: f32,
    /// Stop snapping once displacement & velocity fall below this epsilon.
    pub epsilon: f32,
    /// Disable interpolation and jump directly to targets.
    pub reduce_motion: bool,
}

impl Default for SpringConfig {
    fn default() -> Self {
        Self::from_preset(MotionPreset::Calm)
    }
}

impl SpringConfig {
    /// Constructs tuned spring parameters from a named preset.
    #[must_use]
    pub const fn from_preset(preset: MotionPreset) -> Self {
        match preset {
            MotionPreset::Calm => Self {
                stiffness: 320.0,
                damping: 35.8,
                epsilon: 0.001,
                reduce_motion: false,
            },
            MotionPreset::Snappy => Self {
                stiffness: 480.0,
                damping: 43.8,
                epsilon: 0.001,
                reduce_motion: false,
            },
            MotionPreset::Instant => Self {
                stiffness: 1000.0,
                damping: 64.0,
                epsilon: 0.001,
                reduce_motion: true,
            },
        }
    }
}

/// Scalar spring integrator with clamped sub-stepping for deterministic stability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    value: f32,
    velocity: f32,
    target: f32,
    config: SpringConfig,
}

impl Spring {
    /// Creates a settled spring initialized at `initial`.
    #[must_use]
    pub const fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            config,
        }
    }

    /// Updates the target value; snaps immediately if `reduce_motion` is active.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
        if self.config.reduce_motion {
            self.value = target;
            self.velocity = 0.0;
        }
    }

    /// Immediately moves both current value and target to `value` with zero velocity.
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Replaces the spring tuning configuration.
    pub fn set_config(&mut self, config: SpringConfig) {
        self.config = config;
        if config.reduce_motion {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    /// Advances the spring simulation by `dt_secs` and returns the updated scalar value.
    pub fn step(&mut self, dt_secs: f32) -> f32 {
        if self.config.reduce_motion || self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return self.value;
        }

        // Sub-step large frame gaps (up to 100 ms) so integration never diverges.
        let clamped_dt = dt_secs.clamp(0.0, 0.1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let substeps = ((clamped_dt / 0.004).ceil() as u32).clamp(1, 25);
        #[allow(clippy::cast_precision_loss)]
        let h = clamped_dt / (substeps as f32);

        for _ in 0..substeps {
            let force = (self.target - self.value) * self.config.stiffness
                - self.velocity * self.config.damping;
            self.velocity += force * h;
            self.value += self.velocity * h;
        }

        if (self.target - self.value).abs() < self.config.epsilon
            && self.velocity.abs() < self.config.epsilon
        {
            self.value = self.target;
            self.velocity = 0.0;
        }

        self.value
    }

    /// Current interpolated value.
    #[must_use]
    pub const fn value(&self) -> f32 {
        self.value
    }

    /// Current target value.
    #[must_use]
    pub const fn target(&self) -> f32 {
        self.target
    }

    /// Returns `true` when the spring has converged at its target.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < self.config.epsilon
            && self.velocity.abs() < self.config.epsilon
    }
}

#[cfg(test)]
mod tests {
    use super::{MotionPreset, Spring, SpringConfig};

    #[test]
    fn spring_converges_cleanly_without_overshoot() {
        let mut spring = Spring::new(0.0, SpringConfig::from_preset(MotionPreset::Calm));
        spring.set_target(1.0);
        let mut max_seen = 0.0_f32;
        for _ in 0..120 {
            let val = spring.step(1.0 / 60.0);
            max_seen = max_seen.max(val);
        }
        assert!(spring.is_settled());
        assert!((spring.value() - 1.0).abs() < 0.002);
        assert!(
            max_seen <= 1.01,
            "expected calm curve without bounce, got {max_seen}"
        );
    }

    #[test]
    fn instant_preset_snaps_immediately() {
        let mut spring = Spring::new(0.0, SpringConfig::from_preset(MotionPreset::Instant));
        spring.set_target(100.0);
        assert!(spring.is_settled());
        assert!((spring.value() - 100.0).abs() < f32::EPSILON);
    }
}
