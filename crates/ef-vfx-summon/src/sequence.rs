//! Deterministic 3D summon sequence phases and camera rail sampling.

use ef_hsr_sets::{ElementalType, PathIdentity};
use serde::{Deserialize, Serialize};

use crate::palette::{LinearColorRgba, element_palette, path_palette};

const CARD_ZOOM_END: f32 = 0.18;
const CIRCLE_IGNITE_END: f32 = 0.38;
const HOLOGRAM_RISE_END: f32 = 0.68;
const BOSS_ROAR_END: f32 = 0.85;

const TABLETOP_OVERVIEW_POS: [f32; 3] = [0.0, 9.5, 12.0];
const TABLETOP_OVERVIEW_LOOK: [f32; 3] = [0.0, 0.0, 0.0];
const TABLETOP_OVERVIEW_FOV: f32 = 52.0;

const CARD_CLOSEUP_POS: [f32; 3] = [0.0, 3.2, 4.4];
const CARD_CLOSEUP_LOOK: [f32; 3] = [0.0, 0.1, 0.0];
const CARD_CLOSEUP_FOV: f32 = 44.0;

const CIRCLE_SWEEP_POS: [f32; 3] = [3.6, 2.1, 5.2];
const CIRCLE_SWEEP_LOOK: [f32; 3] = [0.0, 0.6, 0.0];
const CIRCLE_SWEEP_FOV: f32 = 48.0;

const HOLOGRAM_CRANE_POS: [f32; 3] = [2.2, 3.8, 6.2];
const HOLOGRAM_CRANE_LOOK: [f32; 3] = [0.0, 2.4, 0.0];
const HOLOGRAM_CRANE_FOV: f32 = 50.0;

const BOSS_ROAR_POS: [f32; 3] = [0.0, 2.6, 4.6];
const BOSS_ROAR_LOOK: [f32; 3] = [0.0, 2.9, 0.0];
const BOSS_ROAR_FOV: f32 = 38.0;

/// Ordered phases of a holographic 3D card summon sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummonPhase {
    /// Camera drops from the tabletop overview onto the played card.
    CardZoom,
    /// Arcane Path-colored summoning circle ignites and expands.
    CircleIgnite,
    /// Holographic entity dissolves upward out of the circle.
    HologramRise,
    /// Dramatic close push-in as the summoned creature or boss manifests.
    BossRoar,
    /// Camera eases back out to the tabletop tactical overview.
    TabletopReturn,
    /// Sequence finished and ready to retire.
    Completed,
}

/// Sampled camera transform, active phase, and hologram dissolve progress along the summon rail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraRailPose {
    /// Camera world-space position `[x, y, z]`.
    pub position: [f32; 3],
    /// Camera world-space look target `[x, y, z]`.
    pub look_at: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov_deg: f32,
    /// Active summon phase at the sampled timestamp.
    pub phase: SummonPhase,
    /// Normalized hologram rise progress in `0.0..=1.0`.
    pub hologram_progress: f32,
}

/// Stateful holographic summon sequence driven deterministically by elapsed time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SummonSequence {
    /// Unique identifier for tracking and retiring this sequence.
    pub sequence_id: String,
    /// Human-readable title displayed during the summon sequence.
    pub title: String,
    /// Path identity governing the arcane circle palette.
    pub path: PathIdentity,
    /// Optional elemental accent color overriding the primary emissive flash.
    pub element: Option<ElementalType>,
    /// Total duration of the summon sequence in seconds.
    pub duration_secs: f32,
    /// Elapsed playback time in seconds.
    pub elapsed_secs: f32,
}

impl SummonSequence {
    /// Creates a new summon sequence starting at `elapsed_secs = 0.0`.
    ///
    /// Non-finite or non-positive durations fall back to `1.0` second to guarantee
    /// deterministic progress math.
    #[must_use]
    pub fn new(
        sequence_id: impl Into<String>,
        title: impl Into<String>,
        path: PathIdentity,
        element: Option<ElementalType>,
        duration_secs: f32,
    ) -> Self {
        let safe_duration = if duration_secs.is_finite() && duration_secs > 0.0 {
            duration_secs
        } else {
            1.0
        };
        Self {
            sequence_id: sequence_id.into(),
            title: title.into(),
            path,
            element,
            duration_secs: safe_duration,
            elapsed_secs: 0.0,
        }
    }

    /// Returns the primary HDR emissive color for this sequence.
    #[must_use]
    pub const fn accent_color(&self) -> LinearColorRgba {
        match self.element {
            Some(element) => element_palette(element),
            None => path_palette(self.path),
        }
    }

    /// Returns the active [`SummonPhase`] for the current `elapsed_secs`.
    #[must_use]
    pub fn current_phase(&self) -> SummonPhase {
        phase_for_normalized(self.normalized_time(self.elapsed_secs))
    }

    /// Samples the camera rail pose at the current `elapsed_secs`.
    #[must_use]
    pub fn current_pose(&self) -> CameraRailPose {
        self.sample_at(self.elapsed_secs)
    }

    /// Returns `true` once the sequence has reached [`SummonPhase::Completed`].
    #[must_use]
    pub fn is_completed(&self) -> bool {
        self.current_phase() == SummonPhase::Completed
    }

    /// Deterministically samples the camera rail pose at timestamp `t` (seconds).
    #[must_use]
    pub fn sample_at(&self, t: f32) -> CameraRailPose {
        let u = self.normalized_time(t);
        let phase = phase_for_normalized(u);

        match phase {
            SummonPhase::CardZoom => {
                let s = smoothstep(segment_ratio(u, 0.0, CARD_ZOOM_END));
                CameraRailPose {
                    position: lerp3(TABLETOP_OVERVIEW_POS, CARD_CLOSEUP_POS, s),
                    look_at: lerp3(TABLETOP_OVERVIEW_LOOK, CARD_CLOSEUP_LOOK, s),
                    fov_deg: lerp(TABLETOP_OVERVIEW_FOV, CARD_CLOSEUP_FOV, s),
                    phase,
                    hologram_progress: 0.0,
                }
            }
            SummonPhase::CircleIgnite => {
                let s = smoothstep(segment_ratio(u, CARD_ZOOM_END, CIRCLE_IGNITE_END));
                CameraRailPose {
                    position: lerp3(CARD_CLOSEUP_POS, CIRCLE_SWEEP_POS, s),
                    look_at: lerp3(CARD_CLOSEUP_LOOK, CIRCLE_SWEEP_LOOK, s),
                    fov_deg: lerp(CARD_CLOSEUP_FOV, CIRCLE_SWEEP_FOV, s),
                    phase,
                    hologram_progress: lerp(0.0, 0.15, s),
                }
            }
            SummonPhase::HologramRise => {
                let s = smoothstep(segment_ratio(u, CIRCLE_IGNITE_END, HOLOGRAM_RISE_END));
                CameraRailPose {
                    position: lerp3(CIRCLE_SWEEP_POS, HOLOGRAM_CRANE_POS, s),
                    look_at: lerp3(CIRCLE_SWEEP_LOOK, HOLOGRAM_CRANE_LOOK, s),
                    fov_deg: lerp(CIRCLE_SWEEP_FOV, HOLOGRAM_CRANE_FOV, s),
                    phase,
                    hologram_progress: lerp(0.15, 0.85, s),
                }
            }
            SummonPhase::BossRoar => {
                let s = smoothstep(segment_ratio(u, HOLOGRAM_RISE_END, BOSS_ROAR_END));
                CameraRailPose {
                    position: lerp3(HOLOGRAM_CRANE_POS, BOSS_ROAR_POS, s),
                    look_at: lerp3(HOLOGRAM_CRANE_LOOK, BOSS_ROAR_LOOK, s),
                    fov_deg: lerp(HOLOGRAM_CRANE_FOV, BOSS_ROAR_FOV, s),
                    phase,
                    hologram_progress: lerp(0.85, 1.0, s),
                }
            }
            SummonPhase::TabletopReturn => {
                let s = smoothstep(segment_ratio(u, BOSS_ROAR_END, 1.0));
                CameraRailPose {
                    position: lerp3(BOSS_ROAR_POS, TABLETOP_OVERVIEW_POS, s),
                    look_at: lerp3(BOSS_ROAR_LOOK, TABLETOP_OVERVIEW_LOOK, s),
                    fov_deg: lerp(BOSS_ROAR_FOV, TABLETOP_OVERVIEW_FOV, s),
                    phase,
                    hologram_progress: 1.0,
                }
            }
            SummonPhase::Completed => CameraRailPose {
                position: TABLETOP_OVERVIEW_POS,
                look_at: TABLETOP_OVERVIEW_LOOK,
                fov_deg: TABLETOP_OVERVIEW_FOV,
                phase,
                hologram_progress: 1.0,
            },
        }
    }

    /// Advances playback by `dt` seconds (ignoring negative or non-finite steps)
    /// and returns the resulting [`SummonPhase`].
    pub fn advance(&mut self, dt: f32) -> SummonPhase {
        let safe_duration = self.effective_duration();
        let base = if self.elapsed_secs.is_finite() {
            self.elapsed_secs.max(0.0)
        } else {
            0.0
        };
        if dt.is_finite() && dt > 0.0 {
            self.elapsed_secs = (base + dt).clamp(0.0, safe_duration);
        } else {
            self.elapsed_secs = base.clamp(0.0, safe_duration);
        }
        self.current_phase()
    }

    fn effective_duration(&self) -> f32 {
        if self.duration_secs.is_finite() && self.duration_secs > 0.0 {
            self.duration_secs
        } else {
            1.0
        }
    }

    fn normalized_time(&self, t: f32) -> f32 {
        if !t.is_finite() || t <= 0.0 {
            return 0.0;
        }
        (t / self.effective_duration()).clamp(0.0, 1.0)
    }
}

fn phase_for_normalized(u: f32) -> SummonPhase {
    if u < CARD_ZOOM_END {
        SummonPhase::CardZoom
    } else if u < CIRCLE_IGNITE_END {
        SummonPhase::CircleIgnite
    } else if u < HOLOGRAM_RISE_END {
        SummonPhase::HologramRise
    } else if u < BOSS_ROAR_END {
        SummonPhase::BossRoar
    } else if u < 1.0 {
        SummonPhase::TabletopReturn
    } else {
        SummonPhase::Completed
    }
}

fn segment_ratio(u: f32, start: f32, end: f32) -> f32 {
    ((u - start) / (end - start)).clamp(0.0, 1.0)
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}
