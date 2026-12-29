//! Pure-integer stem volume basis-point clamping (`0..=10_000`), bounded
//! channel-index validation (`idx < channel_count <= MAX_STEM_CHANNELS`), and
//! deterministic solo/mute effective-gain evaluation.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const STEM_VOLUME_BPS_SCALE: u16 = 10_000;

/// Maximum stem channel slots backed by a 16-bit mute/solo mask.
pub const MAX_STEM_CHANNELS: usize = 16;

/// Canonical 7-stem channel count matching the HOYO-MiX and Voicebox mixer.
pub const DEFAULT_STEM_CHANNEL_COUNT: usize = 7;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const STEM_MIXER_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by stem volume, channel-index, and mute/solo mask bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StemMixerBoundsError {
    #[error("stem channel count must be at least 1")]
    ZeroChannelCount,
    #[error("stem channel count {count} exceeds maximum {max}")]
    ChannelCountTooLarge { count: usize, max: usize },
    #[error("stem channel index {index} out of bounds for {count} channels")]
    ChannelIndexOutOfBounds { index: usize, count: usize },
}

/// Clamps any raw stem volume value strictly inside `0..=10_000` bps.
#[must_use]
pub const fn clamp_stem_volume_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > STEM_VOLUME_BPS_SCALE {
        STEM_VOLUME_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Validates `channel_idx < channel_count <= MAX_STEM_CHANNELS`.
pub const fn validate_stem_channel_index_pure(
    channel_idx: usize,
    channel_count: usize,
) -> Result<usize, StemMixerBoundsError> {
    if channel_count == 0 {
        return Err(StemMixerBoundsError::ZeroChannelCount);
    }
    if channel_count > MAX_STEM_CHANNELS {
        return Err(StemMixerBoundsError::ChannelCountTooLarge {
            count: channel_count,
            max: MAX_STEM_CHANNELS,
        });
    }
    if channel_idx >= channel_count {
        return Err(StemMixerBoundsError::ChannelIndexOutOfBounds {
            index: channel_idx,
            count: channel_count,
        });
    }
    Ok(channel_idx)
}

/// Computes effective stem gain under deterministic mute/solo precedence:
/// - Out-of-range channel indices (`>= MAX_STEM_CHANNELS`) return `0`.
/// - Muted channels always return `0`.
/// - When any solo bit is active (`solo_mask != 0`), non-solo channels return `0`.
/// - Otherwise returns `clamp_stem_volume_bps_pure(base_volume_bps)`.
#[must_use]
pub const fn effective_stem_gain_bps_pure(
    base_volume_bps: u16,
    channel_idx: usize,
    mute_mask: u16,
    solo_mask: u16,
) -> u16 {
    if channel_idx >= MAX_STEM_CHANNELS {
        return 0;
    }
    let bit = 1_u16 << channel_idx;
    if (mute_mask & bit) != 0 {
        return 0;
    }
    if solo_mask != 0 && (solo_mask & bit) == 0 {
        return 0;
    }
    clamp_stem_volume_bps_pure(base_volume_bps)
}

/// Applies [`effective_stem_gain_bps_pure`] across all channels in `0..channel_count`,
/// forcing inactive slots (`>= channel_count`) to `0`.
#[must_use]
pub const fn apply_stem_mute_solo_matrix_pure(
    volumes_bps: &[u16; MAX_STEM_CHANNELS],
    channel_count: usize,
    mute_mask: u16,
    solo_mask: u16,
) -> [u16; MAX_STEM_CHANNELS] {
    let active_count = if channel_count <= MAX_STEM_CHANNELS {
        channel_count
    } else {
        MAX_STEM_CHANNELS
    };
    let active_mask = if active_count == MAX_STEM_CHANNELS {
        u16::MAX
    } else {
        (1_u16 << active_count) - 1
    };
    let scoped_solo = solo_mask & active_mask;

    let mut out = [0_u16; MAX_STEM_CHANNELS];
    let mut i = 0;
    while i < active_count {
        out[i] = effective_stem_gain_bps_pure(volumes_bps[i], i, mute_mask, scoped_solo);
        i += 1;
    }
    out
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that volume clamping stays in `0..=10_000` bps and
    /// channel-index validation strictly enforces `idx < count <= MAX_STEM_CHANNELS`.
    #[kani::proof]
    fn proof_stem_volume_and_channel_index_bounds() {
        let raw_bps: u16 = kani::any();
        assert!(clamp_stem_volume_bps_pure(raw_bps) <= STEM_VOLUME_BPS_SCALE);

        let idx: usize = kani::any();
        let count: usize = kani::any();
        let res = validate_stem_channel_index_pure(idx, count);
        let expected_ok = count >= 1 && count <= MAX_STEM_CHANNELS && idx < count;
        assert!(res.is_ok() == expected_ok);
    }

    /// Proves unconditionally that muted channels, non-solo channels when any solo
    /// is active, and out-of-range indices always evaluate to `0` gain.
    #[kani::proof]
    fn proof_stem_solo_mute_effective_gain_exact() {
        let base: u16 = kani::any();
        let idx: usize = kani::any();
        let mute_mask: u16 = kani::any();
        let solo_mask: u16 = kani::any();

        let gain = effective_stem_gain_bps_pure(base, idx, mute_mask, solo_mask);
        assert!(gain <= STEM_VOLUME_BPS_SCALE);
        assert!(gain <= clamp_stem_volume_bps_pure(base));

        if idx >= MAX_STEM_CHANNELS {
            assert!(gain == 0);
        } else {
            let bit = 1_u16 << idx;
            let muted = (mute_mask & bit) != 0;
            let silenced_by_solo = solo_mask != 0 && (solo_mask & bit) == 0;
            if muted || silenced_by_solo {
                assert!(gain == 0);
            } else {
                assert!(gain == clamp_stem_volume_bps_pure(base));
            }
        }
    }
}
