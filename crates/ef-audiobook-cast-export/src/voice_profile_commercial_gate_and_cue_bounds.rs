//! Pure-integer Commercial voice-profile licensing gate preserving the
//! canonical narrator fallback UUID (`00613a3b-6460-4b4c-81df-13b06418310e`)
//! and bounded audio cue duration, offset, and gain clamping.
//!
//! Pure-Rust, zero-Bevy, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII,
//! zero new local hash helpers. Reuses
//! `crate::licensing::{CANONICAL_NARRATOR_UUID, DistributionProfile}`.

use serde::{Deserialize, Serialize};

use crate::licensing::{CANONICAL_NARRATOR_UUID, DistributionProfile};

/// Minimum allowed cue gain in basis points (`0%`, silence).
pub const MIN_CUE_GAIN_BPS: u16 = 0;
/// Maximum allowed cue gain in basis points (`100%`, unity ceiling).
pub const MAX_CUE_GAIN_BPS: u16 = 10_000;
/// Default safe cue gain in basis points (`80%`).
pub const DEFAULT_CUE_GAIN_BPS: u16 = 8_000;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const AUDIO_CAST_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Pure routing verdict returned by [`resolve_voice_route_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceRouteDecision {
    /// Original licensed voice approved for the requested distribution profile.
    ApprovedOriginal,
    /// Cloned `non_commercial_only` voice approved strictly under `NonCommercial`.
    ApprovedNonCommercialClone,
    /// Failed closed to `CANONICAL_NARRATOR_UUID`.
    RoutedToCanonicalFallback,
}

/// Validates canonical lowercase/uppercase `8-4-4-4-12` ASCII hexadecimal UUID format.
#[must_use]
pub fn is_valid_uuid_shape(uuid: &str) -> bool {
    let bytes = uuid.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    let mut i = 0usize;
    while i < 36 {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            if bytes[i] != b'-' {
                return false;
            }
        } else if !bytes[i].is_ascii_hexdigit() {
            return false;
        }
        i += 1;
    }
    true
}

/// Pure Commercial/NonCommercial voice routing decision.
///
/// Guarantees:
/// - `Commercial` NEVER approves `non_commercial_only` cloned voices.
/// - Any invalid/missing UUID fails closed to `RoutedToCanonicalFallback`.
#[must_use]
pub const fn resolve_voice_route_pure(
    is_commercial: bool,
    non_commercial_only: bool,
    has_valid_uuid: bool,
) -> VoiceRouteDecision {
    if !has_valid_uuid {
        return VoiceRouteDecision::RoutedToCanonicalFallback;
    }
    if is_commercial {
        if non_commercial_only {
            VoiceRouteDecision::RoutedToCanonicalFallback
        } else {
            VoiceRouteDecision::ApprovedOriginal
        }
    } else if non_commercial_only {
        VoiceRouteDecision::ApprovedNonCommercialClone
    } else {
        VoiceRouteDecision::ApprovedOriginal
    }
}

/// Resolves the effective voice UUID for `profile`, strictly falling back to
/// [`CANONICAL_NARRATOR_UUID`] when Commercial policy or UUID checks fail.
#[must_use]
pub fn resolve_voice_uuid(
    profile: DistributionProfile,
    non_commercial_only: bool,
    candidate_uuid: &str,
) -> (&str, VoiceRouteDecision) {
    let is_commercial = profile == DistributionProfile::Commercial;
    let has_valid_uuid = is_valid_uuid_shape(candidate_uuid);
    let decision = resolve_voice_route_pure(is_commercial, non_commercial_only, has_valid_uuid);
    let resolved = match decision {
        VoiceRouteDecision::RoutedToCanonicalFallback => CANONICAL_NARRATOR_UUID,
        VoiceRouteDecision::ApprovedOriginal | VoiceRouteDecision::ApprovedNonCommercialClone => {
            candidate_uuid
        }
    };
    (resolved, decision)
}

/// Clamps audio cue gain into `0..=10_000` bps (`0%..=100%`).
#[must_use]
pub const fn clamp_cue_gain_bps_pure(raw_gain_bps: u16) -> u16 {
    if raw_gain_bps > MAX_CUE_GAIN_BPS {
        MAX_CUE_GAIN_BPS
    } else {
        raw_gain_bps
    }
}

/// Bounded audio cue placement guaranteed to stay inside `[0, track_duration_ms]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClampedAudioCue {
    pub offset_ms: u64,
    pub duration_ms: u64,
    pub end_ms: u64,
    pub track_duration_ms: u64,
    pub gain_bps: u16,
    pub clipped_or_adjusted: bool,
}

/// Clamps an audio cue window and gain strictly inside track bounds with zero overflow.
#[must_use]
pub const fn clamp_audio_cue_window_pure(
    track_duration_ms: u64,
    raw_offset_ms: u64,
    raw_duration_ms: u64,
    raw_gain_bps: u16,
) -> ClampedAudioCue {
    let offset_ms = if raw_offset_ms > track_duration_ms {
        track_duration_ms
    } else {
        raw_offset_ms
    };
    let remaining = track_duration_ms - offset_ms;
    let duration_ms = if raw_duration_ms > remaining {
        remaining
    } else {
        raw_duration_ms
    };
    let end_ms = offset_ms + duration_ms;
    let gain_bps = clamp_cue_gain_bps_pure(raw_gain_bps);
    let clipped_or_adjusted =
        offset_ms != raw_offset_ms || duration_ms != raw_duration_ms || gain_bps != raw_gain_bps;

    ClampedAudioCue {
        offset_ms,
        duration_ms,
        end_ms,
        track_duration_ms,
        gain_bps,
        clipped_or_adjusted,
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves Commercial mode fails closed on `non_commercial_only` clones and
    /// invalid UUIDs across all symbolic flags with zero assumption escapes.
    #[kani::proof]
    fn verify_commercial_voice_gate_fails_closed() {
        let is_commercial: bool = kani::any();
        let non_commercial_only: bool = kani::any();
        let has_valid_uuid: bool = kani::any();

        let decision = resolve_voice_route_pure(is_commercial, non_commercial_only, has_valid_uuid);
        if !has_valid_uuid {
            assert!(decision == VoiceRouteDecision::RoutedToCanonicalFallback);
        }
        if is_commercial {
            assert!(decision != VoiceRouteDecision::ApprovedNonCommercialClone);
            if non_commercial_only {
                assert!(decision == VoiceRouteDecision::RoutedToCanonicalFallback);
            }
        }
    }

    /// Proves audio cue offset, duration, end position, and gain remain strictly
    /// within track and unity bounds with zero overflow or assumption escapes.
    #[kani::proof]
    fn verify_audio_cue_window_and_gain_bounds() {
        let track_ms: u64 = kani::any();
        let raw_offset: u64 = kani::any();
        let raw_duration: u64 = kani::any();
        let raw_gain: u16 = kani::any();

        let cue = clamp_audio_cue_window_pure(track_ms, raw_offset, raw_duration, raw_gain);
        assert!(cue.gain_bps <= MAX_CUE_GAIN_BPS);
        assert!(cue.offset_ms <= track_ms);
        assert!(cue.end_ms == cue.offset_ms + cue.duration_ms);
        assert!(cue.end_ms <= track_ms);
        if raw_offset <= track_ms
            && raw_duration <= track_ms - raw_offset
            && raw_gain <= MAX_CUE_GAIN_BPS
        {
            assert!(!cue.clipped_or_adjusted);
        }
    }
}
