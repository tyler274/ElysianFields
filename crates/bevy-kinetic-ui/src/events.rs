//! Audio-visual coupling events emitted by kinetic menu navigation and confirm actions.

use bevy::ecs::message::Message;
use serde::{Deserialize, Serialize};

/// Discrete kinetic UI audio cue kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UiSfxKind {
    /// Crisp high-frequency tick when hovering or stepping across menu entries.
    HoverTick,
    /// Directional whoosh synced to a tab camera whip or orbit sweep.
    TabWhip,
    /// Punchy diagonal slash accent on menu confirm.
    ConfirmSlash,
    /// Soft descending sweep when backing out to a parent tab.
    BackCancel,
    /// Brief percussive transient paired with a 1-frame confirm inversion flash.
    FlashInvert,
}

/// Headless-safe ECS message carrying stereo pan and normalized intensity for audio coupling.
#[derive(Message, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiSfxEvent {
    /// Cue family to trigger in the audio backend.
    pub kind: UiSfxKind,
    /// Stereo pan in `[-1.0, 1.0]` (`-1.0` hard left, `0.0` center, `+1.0` hard right).
    pub pan: f32,
    /// Normalized intensity in `[0.0, 1.0]`.
    pub intensity: f32,
}

impl UiSfxEvent {
    /// Construct a sanitized SFX event clamping `pan` to `[-1.0, 1.0]` and `intensity` to `[0.0, 1.0]`.
    #[must_use]
    pub fn new(kind: UiSfxKind, pan: f32, intensity: f32) -> Self {
        let safe_pan = if pan.is_finite() {
            pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let safe_intensity = if intensity.is_finite() {
            intensity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            kind,
            pan: safe_pan,
            intensity: safe_intensity,
        }
    }

    /// Derive a stereo pan value from a horizontal screen offset or yaw sweep in degrees.
    #[must_use]
    pub fn pan_from_yaw_delta(yaw_delta_deg: f32) -> f32 {
        if !yaw_delta_deg.is_finite() {
            return 0.0;
        }
        (yaw_delta_deg / 180.0).clamp(-1.0, 1.0)
    }

    /// Returns `true` when both `pan` and `intensity` lie within valid normalized bounds.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.pan.is_finite()
            && (-1.0..=1.0).contains(&self.pan)
            && self.intensity.is_finite()
            && (0.0..=1.0).contains(&self.intensity)
    }
}
