//! Pure-integer 7-stem adaptive soundscape crossfade matrix, speed-of-sound
//! acoustic thunder-delay cue scheduler, and fail-closed `Commercial` narrator
//! fallback UUID guard.
//!
//! Zero-Bevy (`default = []`), `#![forbid(unsafe_code)]`, pure integer, zero
//! floats, zero `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and
//! pure ASCII. Reuses existing `commercial_gate`,
//! `commercial_audio_and_spoiler_gate`, and `weather_stem_and_hrtf` helpers.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commercial_audio_and_spoiler_gate::{
    CommercialVoiceUuidResolution, enforce_commercial_voice_uuid,
};
use crate::commercial_gate::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, VoiceSourceKind,
};
use crate::weather_stem_and_hrtf::{MAX_GAIN_BPS, MAX_THUNDER_DISTANCE_M, crossfade_stem_bps};

/// Number of adaptive music and ambience stems mixed simultaneously.
pub const SOUNDSCAPE_STEM_COUNT: usize = 7;

/// Minimum physically modeled speed of sound in meters per second.
pub const MIN_SOUND_SPEED_M_S: u32 = 300;

/// Maximum physically modeled speed of sound in meters per second.
pub const MAX_SOUND_SPEED_M_S: u32 = 380;

/// Named stem indices in the 7-stem adaptive crossfade matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdaptiveStemSlot {
    /// Quiet tonal pad / harmonic bed.
    AmbientBed = 0,
    /// Melodic lead motif (strings/piano/synth).
    MelodyLead = 1,
    /// Low rhythmic pulse / sub bass.
    RhythmPulse = 2,
    /// High-energy combat percussion.
    CombatPercussion = 3,
    /// Tension ostinato for contested stacks.
    StackOstinato = 4,
    /// Environmental weather ambience bed.
    WeatherAmbience = 5,
    /// Sparse UI/foley resonance channel.
    UiResonance = 6,
}

impl AdaptiveStemSlot {
    /// Canonical ordered list of all 7 stem slots.
    pub const ALL: [Self; SOUNDSCAPE_STEM_COUNT] = [
        Self::AmbientBed,
        Self::MelodyLead,
        Self::RhythmPulse,
        Self::CombatPercussion,
        Self::StackOstinato,
        Self::WeatherAmbience,
        Self::UiResonance,
    ];
}

/// Game states driving the 7-stem adaptive crossfade matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundscapeGameState {
    MainMenu,
    Deckbuilder,
    Lobby,
    TabletopCalm,
    CombatClimax,
    StackTension,
}

impl SoundscapeGameState {
    /// Canonical ordered list of all 6 soundscape game states.
    pub const ALL: [Self; 6] = [
        Self::MainMenu,
        Self::Deckbuilder,
        Self::Lobby,
        Self::TabletopCalm,
        Self::CombatClimax,
        Self::StackTension,
    ];
}

/// Returns target basis-point gains (`0..=10_000`) for all 7 adaptive stems.
///
/// Stem order matches [`AdaptiveStemSlot::ALL`]:
/// `[AmbientBed, MelodyLead, RhythmPulse, CombatPercussion, StackOstinato, WeatherAmbience, UiResonance]`.
#[must_use]
pub const fn target_stem_gains_bps(state: SoundscapeGameState) -> [u16; SOUNDSCAPE_STEM_COUNT] {
    match state {
        SoundscapeGameState::MainMenu => [8_500, 7_000, 2_500, 0, 0, 3_500, 4_000],
        SoundscapeGameState::Deckbuilder => [7_500, 4_500, 1_500, 0, 0, 2_000, 5_500],
        SoundscapeGameState::Lobby => [7_000, 5_500, 3_000, 0, 1_000, 3_000, 4_500],
        SoundscapeGameState::TabletopCalm => [6_500, 5_000, 3_500, 1_500, 1_500, 6_000, 2_500],
        SoundscapeGameState::CombatClimax => [4_000, 9_000, 9_500, 10_000, 6_500, 5_500, 2_000],
        SoundscapeGameState::StackTension => [5_000, 6_000, 6_500, 4_000, 9_500, 4_500, 3_500],
    }
}

/// Advances all 7 stem gains toward `target` by at most `max_step_bps` per stem,
/// reusing [`crossfade_stem_bps`] to guarantee monotonic convergence inside `0..=10_000`.
#[must_use]
pub const fn step_stem_gains_bps(
    current: [u16; SOUNDSCAPE_STEM_COUNT],
    target: [u16; SOUNDSCAPE_STEM_COUNT],
    max_step_bps: u16,
) -> [u16; SOUNDSCAPE_STEM_COUNT] {
    [
        crossfade_stem_bps(current[0], target[0], max_step_bps),
        crossfade_stem_bps(current[1], target[1], max_step_bps),
        crossfade_stem_bps(current[2], target[2], max_step_bps),
        crossfade_stem_bps(current[3], target[3], max_step_bps),
        crossfade_stem_bps(current[4], target[4], max_step_bps),
        crossfade_stem_bps(current[5], target[5], max_step_bps),
        crossfade_stem_bps(current[6], target[6], max_step_bps),
    ]
}

/// Returns `true` when every stem gain in `gains` is within `0..=MAX_GAIN_BPS`.
#[must_use]
pub const fn all_stem_gains_in_bounds(gains: [u16; SOUNDSCAPE_STEM_COUNT]) -> bool {
    gains[0] <= MAX_GAIN_BPS
        && gains[1] <= MAX_GAIN_BPS
        && gains[2] <= MAX_GAIN_BPS
        && gains[3] <= MAX_GAIN_BPS
        && gains[4] <= MAX_GAIN_BPS
        && gains[5] <= MAX_GAIN_BPS
        && gains[6] <= MAX_GAIN_BPS
}

/// Errors emitted by the acoustic thunder-delay cue scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum ThunderCueError {
    #[error(
        "speed of sound {speed_m_s} m/s outside [{MIN_SOUND_SPEED_M_S}, {MAX_SOUND_SPEED_M_S}]"
    )]
    SpeedOutOfBounds { speed_m_s: u32 },
    #[error("thunder distance {distance_m} m exceeds ceiling {MAX_THUNDER_DISTANCE_M} m")]
    DistanceExceedsCeiling { distance_m: u32 },
}

/// Scheduled thunder crack cue derived from visual lightning flash time and distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThunderCueEvent {
    pub flash_time_ms: u64,
    pub distance_m: u32,
    pub speed_of_sound_m_s: u32,
    pub delay_ms: u32,
    pub trigger_time_ms: u64,
}

/// Computes acoustic thunder propagation delay in pure integer milliseconds
/// (`distance_m * 1000 / speed_of_sound_m_s`).
///
/// Rejects `speed_of_sound_m_s` outside `300..=380` m/s (eliminating divide-by-zero)
/// and `distance_m` above `MAX_THUNDER_DISTANCE_M` (`20_000` m).
///
/// # Errors
///
/// Returns [`ThunderCueError`] when speed or distance falls outside valid physical bounds.
pub const fn thunder_delay_ms_with_speed(
    distance_m: u32,
    speed_of_sound_m_s: u32,
) -> Result<u32, ThunderCueError> {
    if speed_of_sound_m_s < MIN_SOUND_SPEED_M_S || speed_of_sound_m_s > MAX_SOUND_SPEED_M_S {
        return Err(ThunderCueError::SpeedOutOfBounds {
            speed_m_s: speed_of_sound_m_s,
        });
    }
    if distance_m > MAX_THUNDER_DISTANCE_M {
        return Err(ThunderCueError::DistanceExceedsCeiling { distance_m });
    }
    let delay = (distance_m as u64) * 1_000 / (speed_of_sound_m_s as u64);
    Ok(delay as u32)
}

/// Schedules a thunder audio cue relative to `flash_time_ms` with saturating time addition.
///
/// # Errors
///
/// Returns [`ThunderCueError`] if speed or distance is out of bounds.
pub const fn schedule_thunder_cue(
    flash_time_ms: u64,
    distance_m: u32,
    speed_of_sound_m_s: u32,
) -> Result<ThunderCueEvent, ThunderCueError> {
    let delay_ms = match thunder_delay_ms_with_speed(distance_m, speed_of_sound_m_s) {
        Ok(d) => d,
        Err(err) => return Err(err),
    };
    Ok(ThunderCueEvent {
        flash_time_ms,
        distance_m,
        speed_of_sound_m_s,
        delay_ms,
        trigger_time_ms: flash_time_ms.saturating_add(delay_ms as u64),
    })
}

/// Resolves a candidate narrator voice UUID against the strict `Commercial` fallback
/// gate by delegating directly to [`enforce_commercial_voice_uuid`].
#[must_use]
pub fn resolve_soundscape_narrator_uuid(
    candidate_uuid: &str,
    source_kind: VoiceSourceKind,
    non_commercial_only: bool,
    profile: DistributionProfile,
) -> CommercialVoiceUuidResolution {
    enforce_commercial_voice_uuid(candidate_uuid, source_kind, non_commercial_only, profile)
}

/// Returns `true` strictly when `uuid` matches [`CANONICAL_NARRATOR_FALLBACK_ID`].
#[must_use]
pub fn is_canonical_narrator_fallback(uuid: &str) -> bool {
    uuid == CANONICAL_NARRATOR_FALLBACK_ID
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_stem_crossfade_bounded_and_monotonic() {
        let cur: u16 = kani::any();
        let tgt: u16 = kani::any();
        let step: u16 = kani::any();
        let current = [cur; SOUNDSCAPE_STEM_COUNT];
        let target = [tgt; SOUNDSCAPE_STEM_COUNT];
        let next = step_stem_gains_bps(current, target, step);
        assert!(all_stem_gains_in_bounds(next));

        let c_clamped = if cur > MAX_GAIN_BPS {
            MAX_GAIN_BPS
        } else {
            cur
        };
        let t_clamped = if tgt > MAX_GAIN_BPS {
            MAX_GAIN_BPS
        } else {
            tgt
        };
        let n0 = next[0];
        if c_clamped <= t_clamped {
            assert!(n0 >= c_clamped && n0 <= t_clamped);
        } else {
            assert!(n0 <= c_clamped && n0 >= t_clamped);
        }
    }

    #[kani::proof]
    fn kani_thunder_delay_safe_and_monotonic() {
        let d1: u32 = kani::any();
        let d2: u32 = kani::any();
        let speed: u32 = kani::any();

        let r1 = thunder_delay_ms_with_speed(d1, speed);
        if speed < MIN_SOUND_SPEED_M_S || speed > MAX_SOUND_SPEED_M_S {
            assert!(matches!(r1, Err(ThunderCueError::SpeedOutOfBounds { .. })));
            return;
        }
        if d1 > MAX_THUNDER_DISTANCE_M {
            assert!(matches!(
                r1,
                Err(ThunderCueError::DistanceExceedsCeiling { .. })
            ));
            return;
        }
        let Ok(ms1) = r1 else {
            panic!("valid domain must succeed");
        };
        if d2 >= d1 && d2 <= MAX_THUNDER_DISTANCE_M {
            let Ok(ms2) = thunder_delay_ms_with_speed(d2, speed) else {
                panic!("valid domain must succeed");
            };
            assert!(ms2 >= ms1);
        }
    }
}
