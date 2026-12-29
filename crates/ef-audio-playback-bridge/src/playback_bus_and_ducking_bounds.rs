//! Bounded pure-integer audio playback bus gain clamping (`0..=10_000` bps),
//! monotonic sidechain ducking with floor clamping, strict mute override precedence,
//! and bounded active playback channel pool accounting.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const PLAYBACK_GAIN_BPS_SCALE: u16 = 10_000;

/// Hard ceiling for concurrent active playback channels.
pub const MAX_PLAYBACK_CHANNELS: u32 = 64;

/// Default concurrent playback channel cap.
pub const DEFAULT_PLAYBACK_CHANNEL_CAP: u32 = 32;

/// Default floor gain applied during sidechain ducking (`15%`).
pub const DEFAULT_DUCK_FLOOR_BPS: u16 = 1_500;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const PLAYBACK_BUS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Logical mixer bus categories managed by the playback bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBusKind {
    Master,
    Music,
    Dialogue,
    Sfx,
    Ambience,
}

/// Typed errors emitted by bounded playback channel pool configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackChannelBoundsError {
    #[error("playback channel cap must be at least 1")]
    ZeroChannelCap,
    #[error("playback channel cap {cap} exceeds maximum {max}")]
    ChannelCapTooLarge { cap: u32, max: u32 },
}

/// Clamps a raw bus gain value strictly within `0..=10_000` bps.
#[must_use]
pub const fn clamp_bus_gain_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > PLAYBACK_GAIN_BPS_SCALE {
        PLAYBACK_GAIN_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Applies sidechain ducking attenuation with floor clamping and strict mute override.
///
/// Guarantees:
/// - When `muted == true`, always returns `0`.
/// - When `muted == false`, returns a value in `[min(floor, base), base]`,
///   so ducking never amplifies a bus above its clamped `base_gain_bps`.
#[must_use]
pub const fn apply_ducking_and_mute_pure(
    base_gain_bps: u16,
    duck_attenuation_bps: u16,
    duck_floor_bps: u16,
    muted: bool,
) -> u16 {
    if muted {
        return 0;
    }
    let base = clamp_bus_gain_bps_pure(base_gain_bps);
    let atten = clamp_bus_gain_bps_pure(duck_attenuation_bps);
    let floor = clamp_bus_gain_bps_pure(duck_floor_bps);
    let effective_floor = if floor <= base { floor } else { base };

    let keep_bps = (PLAYBACK_GAIN_BPS_SCALE - atten) as u32;
    let attenuated = ((base as u32) * keep_bps / (PLAYBACK_GAIN_BPS_SCALE as u32)) as u16;
    if attenuated >= effective_floor {
        attenuated
    } else {
        effective_floor
    }
}

/// Acquires up to `requested` playback channels while enforcing `next_active <= cap`.
///
/// Returns `(next_active, granted, rejected)`.
#[must_use]
pub const fn acquire_channels_bounded_pure(
    active: u32,
    requested: u32,
    cap: u32,
) -> (u32, u32, u32) {
    let headroom = cap.saturating_sub(active);
    let granted = if requested <= headroom {
        requested
    } else {
        headroom
    };
    let rejected = requested - granted;
    let next_active = active.saturating_add(granted);
    (next_active, granted, rejected)
}

/// Releases up to `release` active playback channels without underflow.
///
/// Returns `(next_active, actual_released)`.
#[must_use]
pub const fn release_channels_bounded_pure(active: u32, release: u32) -> (u32, u32) {
    let actual_released = if release <= active { release } else { active };
    (active - actual_released, actual_released)
}

/// Bounded active playback channel pool state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackBusPoolState {
    pub active_channels: u32,
    pub max_channels: u32,
    pub total_acquired: u64,
    pub total_released: u64,
    pub total_rejected: u64,
}

impl PlaybackBusPoolState {
    /// Creates a new bounded playback channel pool validating `1..=MAX_PLAYBACK_CHANNELS`.
    pub const fn new(max_channels: u32) -> Result<Self, PlaybackChannelBoundsError> {
        if max_channels == 0 {
            return Err(PlaybackChannelBoundsError::ZeroChannelCap);
        }
        if max_channels > MAX_PLAYBACK_CHANNELS {
            return Err(PlaybackChannelBoundsError::ChannelCapTooLarge {
                cap: max_channels,
                max: MAX_PLAYBACK_CHANNELS,
            });
        }
        Ok(Self {
            active_channels: 0,
            max_channels,
            total_acquired: 0,
            total_released: 0,
            total_rejected: 0,
        })
    }

    /// Acquires up to `requested` channels, returning `(granted, rejected)`.
    pub fn acquire(&mut self, requested: u32) -> (u32, u32) {
        let (next_active, granted, rejected) =
            acquire_channels_bounded_pure(self.active_channels, requested, self.max_channels);
        self.active_channels = next_active;
        self.total_acquired = self.total_acquired.saturating_add(u64::from(granted));
        self.total_rejected = self.total_rejected.saturating_add(u64::from(rejected));
        (granted, rejected)
    }

    /// Releases up to `count` channels, returning the actual released count.
    pub fn release(&mut self, count: u32) -> u32 {
        let (next_active, actual_released) =
            release_channels_bounded_pure(self.active_channels, count);
        self.active_channels = next_active;
        self.total_released = self
            .total_released
            .saturating_add(u64::from(actual_released));
        actual_released
    }

    /// Verifies exact conservation (`active + total_released == total_acquired`) and cap bound.
    #[must_use]
    pub const fn invariants_hold(&self) -> bool {
        if self.active_channels > self.max_channels {
            return false;
        }
        match (self.active_channels as u64).checked_add(self.total_released) {
            Some(total) => total == self.total_acquired,
            None => false,
        }
    }
}

/// Evaluates effective gain across a pair of `(bus, base_gain_bps, muted)` settings
/// with optional global sidechain ducking active.
#[must_use]
pub const fn compute_bus_effective_gain_bps(
    bus: AudioBusKind,
    base_gain_bps: u16,
    muted: bool,
    dialogue_ducking_active: bool,
    duck_attenuation_bps: u16,
) -> u16 {
    if muted {
        return 0;
    }
    let should_duck =
        dialogue_ducking_active && matches!(bus, AudioBusKind::Music | AudioBusKind::Ambience);
    if should_duck {
        apply_ducking_and_mute_pure(
            base_gain_bps,
            duck_attenuation_bps,
            DEFAULT_DUCK_FLOOR_BPS,
            false,
        )
    } else {
        clamp_bus_gain_bps_pure(base_gain_bps)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that sidechain ducking is monotonically non-increasing
    /// against clamped base gain, honors the effective floor when unmuted, and that
    /// mute override strictly forces output to zero.
    #[kani::proof]
    fn proof_ducking_monotonic_and_mute_override() {
        let base: u16 = kani::any();
        let atten: u16 = kani::any();
        let floor: u16 = kani::any();
        let muted: bool = kani::any();

        let out = apply_ducking_and_mute_pure(base, atten, floor, muted);
        let clamped_base = clamp_bus_gain_bps_pure(base);
        let clamped_floor = clamp_bus_gain_bps_pure(floor);
        let effective_floor = if clamped_floor <= clamped_base {
            clamped_floor
        } else {
            clamped_base
        };

        assert!(out <= PLAYBACK_GAIN_BPS_SCALE);
        assert!(out <= clamped_base);
        if muted {
            assert!(out == 0);
        } else {
            assert!(out >= effective_floor);
        }
    }

    /// Proves unconditionally that bounded playback channel acquisition and release
    /// preserve exact totals without overflow, underflow, or exceeding the channel cap.
    #[kani::proof]
    fn proof_playback_channel_pool_conserved() {
        let active: u32 = kani::any();
        let requested: u32 = kani::any();
        let cap: u32 = kani::any();

        let (next_active, granted, rejected) =
            acquire_channels_bounded_pure(active, requested, cap);
        assert!(granted.checked_add(rejected) == Some(requested));
        assert!(active.checked_add(granted) == Some(next_active));
        if active <= cap {
            assert!(next_active <= cap);
        }

        let release: u32 = kani::any();
        let (after_release, released) = release_channels_bounded_pure(next_active, release);
        assert!(after_release.checked_add(released) == Some(next_active));
        assert!(after_release <= next_active);
    }
}
