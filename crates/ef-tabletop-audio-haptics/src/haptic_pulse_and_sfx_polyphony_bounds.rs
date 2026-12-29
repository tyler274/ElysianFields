//! Pure-integer haptic pulse duration/intensity bounds, cooldown throttling, and
//! bounded SFX polyphony voice cap with strict priority stealing.
//!
//! Reuses [`BPS_SCALE`], [`HapticPulse`], [`VoicePriority`], and [`fnv1a_u64`] from
//! [`crate::types`] and [`REDUCED_HAPTICS_CEILING_BPS`] from [`crate::haptics`].
//! Zero floats, zero unordered maps, zero-Bevy, `wasm32`-clean, and strictly deterministic.

use serde::{Deserialize, Serialize};

use crate::haptics::REDUCED_HAPTICS_CEILING_BPS;
use crate::types::{BPS_SCALE, HapticPulse, VoicePriority};

/// Hard ceiling on single haptic pulse duration (milliseconds).
pub const MAX_HAPTIC_DURATION_MS: u32 = 500;

/// Minimum allowed cooldown between haptic pulses (milliseconds).
pub const MIN_HAPTIC_COOLDOWN_MS: u64 = 40;

/// Maximum allowed cooldown between haptic pulses (milliseconds).
pub const MAX_HAPTIC_COOLDOWN_MS: u64 = 5_000;

/// Hard stack ceiling on bounded SFX polyphony slots.
pub const MAX_SFX_POLYPHONY_CAP: usize = 32;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const HAPTIC_POLYPHONY_KANI_HARNESS_COUNT: usize = 2;

/// Maps [`VoicePriority`] to a monotonic numeric rank (`0..=255`).
#[must_use]
pub const fn voice_priority_rank(priority: VoicePriority) -> u8 {
    match priority {
        VoicePriority::Low => 10,
        VoicePriority::Normal => 40,
        VoicePriority::High => 80,
        VoicePriority::Critical => 120,
    }
}

/// Clamps haptic cooldown duration strictly inside `40..=5_000` ms.
#[must_use]
pub const fn clamp_haptic_cooldown_ms_pure(cooldown_ms: u64) -> u64 {
    if cooldown_ms < MIN_HAPTIC_COOLDOWN_MS {
        MIN_HAPTIC_COOLDOWN_MS
    } else if cooldown_ms > MAX_HAPTIC_COOLDOWN_MS {
        MAX_HAPTIC_COOLDOWN_MS
    } else {
        cooldown_ms
    }
}

/// Clamps a [`HapticPulse`] to safe intensity and duration limits, applying
/// [`REDUCED_HAPTICS_CEILING_BPS`] whenever `reduced_haptics == true`.
#[must_use]
pub const fn clamp_haptic_pulse_pure(raw: HapticPulse, reduced_haptics: bool) -> HapticPulse {
    let ceiling = if reduced_haptics {
        REDUCED_HAPTICS_CEILING_BPS
    } else {
        BPS_SCALE
    };
    let low_freq_bps = if raw.low_freq_bps > ceiling {
        ceiling
    } else {
        raw.low_freq_bps
    };
    let high_freq_bps = if raw.high_freq_bps > ceiling {
        ceiling
    } else {
        raw.high_freq_bps
    };
    let duration_ms = if raw.duration_ms > MAX_HAPTIC_DURATION_MS {
        MAX_HAPTIC_DURATION_MS
    } else {
        raw.duration_ms
    };
    HapticPulse {
        low_freq_bps,
        high_freq_bps,
        duration_ms,
    }
}

/// Pure-integer haptic cooldown throttle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HapticThrottleState {
    /// Timestamp of the last emitted pulse (ms).
    pub last_pulse_ms: u64,
    /// True once at least one pulse has been emitted.
    pub has_fired: bool,
    /// Minimum interval required between consecutive pulses (`40..=5_000` ms).
    pub cooldown_ms: u64,
    /// Total emitted pulses.
    pub pulses_emitted: u64,
    /// Total pulses suppressed due to cooldown or clock rollback.
    pub pulses_throttled: u64,
}

impl HapticThrottleState {
    /// Creates a fresh throttle state with clamped cooldown duration.
    #[must_use]
    pub const fn new(cooldown_ms: u64) -> Self {
        Self {
            last_pulse_ms: 0,
            has_fired: false,
            cooldown_ms: clamp_haptic_cooldown_ms_pure(cooldown_ms),
            pulses_emitted: 0,
            pulses_throttled: 0,
        }
    }
}

/// Outcome of attempting to emit a single bounded haptic pulse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HapticDispatchDecision {
    /// Pulse clamped and emitted cleanly.
    Emitted { pulse: HapticPulse },
    /// Pulse suppressed because cooldown has not elapsed (or clock rolled back).
    ThrottledCooldown { remaining_ms: u64 },
    /// Pulse suppressed because haptics/audio is muted.
    SuppressedMuted,
}

/// Attempts to emit a clamped haptic pulse while respecting mute, reduced haptics,
/// cooldown throttle, and clock-rollback fail-closed protection.
#[must_use]
pub const fn try_emit_haptic_pulse_pure(
    mut state: HapticThrottleState,
    now_ms: u64,
    raw: HapticPulse,
    muted: bool,
    reduced_haptics: bool,
) -> (HapticThrottleState, HapticDispatchDecision) {
    if muted {
        return (state, HapticDispatchDecision::SuppressedMuted);
    }
    let cooldown = clamp_haptic_cooldown_ms_pure(state.cooldown_ms);
    state.cooldown_ms = cooldown;

    if state.has_fired {
        if now_ms < state.last_pulse_ms {
            state.pulses_throttled = state.pulses_throttled.saturating_add(1);
            return (
                state,
                HapticDispatchDecision::ThrottledCooldown {
                    remaining_ms: cooldown,
                },
            );
        }
        let elapsed = now_ms - state.last_pulse_ms;
        if elapsed < cooldown {
            state.pulses_throttled = state.pulses_throttled.saturating_add(1);
            return (
                state,
                HapticDispatchDecision::ThrottledCooldown {
                    remaining_ms: cooldown - elapsed,
                },
            );
        }
    }

    let clamped = clamp_haptic_pulse_pure(raw, reduced_haptics);
    state.has_fired = true;
    state.last_pulse_ms = now_ms;
    state.pulses_emitted = state.pulses_emitted.saturating_add(1);
    (state, HapticDispatchDecision::Emitted { pulse: clamped })
}

/// One fixed slot inside [`BoundedSfxPolyphonyPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BoundedSfxSlot {
    /// Whether this slot currently holds an active SFX voice.
    pub active: bool,
    /// Stable voice identifier.
    pub voice_id: u64,
    /// Monotonic numeric priority rank (`0..=255`).
    pub priority: u8,
    /// Timestamp when this voice expires (ms).
    pub ends_ms: u64,
}

/// Outcome of requesting one voice slot from [`BoundedSfxPolyphonyPool`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SfxAllocationDecision {
    /// Allocated into an empty or freshly expired slot.
    Allocated { slot: usize, voice_id: u64 },
    /// Pool was full; evicted a strictly lower-priority active voice.
    Stolen {
        slot: usize,
        voice_id: u64,
        evicted_voice_id: u64,
        evicted_priority: u8,
    },
    /// Pool was full with equal-or-higher priority voices; request dropped.
    DroppedCapFull,
}

/// Fixed-capacity stack SFX polyphony pool enforcing `active_count <= cap`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedSfxPolyphonyPool {
    /// Backing fixed array of voice slots.
    pub slots: [BoundedSfxSlot; MAX_SFX_POLYPHONY_CAP],
    /// Configured active polyphony ceiling (`1..=32`).
    pub cap: usize,
    /// Current count of active non-expired voices (`<= cap`).
    pub active_count: usize,
    /// Cumulative voices allocated into free slots.
    pub total_allocated: u64,
    /// Cumulative voices that stole a strictly lower-priority slot.
    pub total_stolen: u64,
    /// Cumulative voices dropped because the pool was full of >= priority voices.
    pub total_dropped: u64,
}

impl BoundedSfxPolyphonyPool {
    /// Creates an empty polyphony pool clamped to `1..=MAX_SFX_POLYPHONY_CAP`.
    #[must_use]
    pub const fn new(cap: usize) -> Self {
        let clamped_cap = if cap == 0 {
            1
        } else if cap > MAX_SFX_POLYPHONY_CAP {
            MAX_SFX_POLYPHONY_CAP
        } else {
            cap
        };
        Self {
            slots: [BoundedSfxSlot {
                active: false,
                voice_id: 0,
                priority: 0,
                ends_ms: 0,
            }; MAX_SFX_POLYPHONY_CAP],
            cap: clamped_cap,
            active_count: 0,
            total_allocated: 0,
            total_stolen: 0,
            total_dropped: 0,
        }
    }
}

/// Allocates a voice in `pool` after expiring finished slots, stealing only a strictly
/// lower-priority voice when the polyphony ceiling is saturated.
#[must_use]
pub const fn allocate_sfx_voice_pure(
    mut pool: BoundedSfxPolyphonyPool,
    now_ms: u64,
    voice_id: u64,
    priority: u8,
    duration_ms: u32,
) -> (BoundedSfxPolyphonyPool, SfxAllocationDecision) {
    let cap = if pool.cap == 0 {
        1
    } else if pool.cap > MAX_SFX_POLYPHONY_CAP {
        MAX_SFX_POLYPHONY_CAP
    } else {
        pool.cap
    };
    pool.cap = cap;

    let ends_ms = now_ms.saturating_add(duration_ms as u64);
    let mut free_idx: Option<usize> = None;
    let mut active_count: usize = 0;
    let mut lowest_idx: Option<usize> = None;
    let mut lowest_prio: u8 = u8::MAX;
    let mut lowest_end: u64 = u64::MAX;

    let mut i: usize = 0;
    while i < cap {
        if pool.slots[i].active && pool.slots[i].ends_ms <= now_ms {
            pool.slots[i].active = false;
            pool.slots[i].voice_id = 0;
            pool.slots[i].priority = 0;
            pool.slots[i].ends_ms = 0;
        }
        if pool.slots[i].active {
            active_count += 1;
            let p = pool.slots[i].priority;
            let e = pool.slots[i].ends_ms;
            if lowest_idx.is_none() || p < lowest_prio || (p == lowest_prio && e < lowest_end) {
                lowest_idx = Some(i);
                lowest_prio = p;
                lowest_end = e;
            }
        } else if free_idx.is_none() {
            free_idx = Some(i);
        }
        i += 1;
    }

    if let Some(slot) = free_idx {
        pool.slots[slot] = BoundedSfxSlot {
            active: true,
            voice_id,
            priority,
            ends_ms,
        };
        pool.active_count = active_count + 1;
        pool.total_allocated = pool.total_allocated.saturating_add(1);
        return (pool, SfxAllocationDecision::Allocated { slot, voice_id });
    }

    if let Some(slot) = lowest_idx
        && priority > lowest_prio
    {
        let evicted_voice_id = pool.slots[slot].voice_id;
        let evicted_priority = pool.slots[slot].priority;
        pool.slots[slot] = BoundedSfxSlot {
            active: true,
            voice_id,
            priority,
            ends_ms,
        };
        pool.active_count = active_count;
        pool.total_stolen = pool.total_stolen.saturating_add(1);
        return (
            pool,
            SfxAllocationDecision::Stolen {
                slot,
                voice_id,
                evicted_voice_id,
                evicted_priority,
            },
        );
    }

    pool.active_count = active_count;
    pool.total_dropped = pool.total_dropped.saturating_add(1);
    (pool, SfxAllocationDecision::DroppedCapFull)
}

/// Computes a deterministic 64-bit digest of pool counters reusing [`fnv1a_u64`].
#[must_use]
pub fn sfx_pool_digest(pool: &BoundedSfxPolyphonyPool) -> u64 {
    let mut h = ef_core::digest::Fnv1a64Hasher::new();
    h.write_u64(pool.cap as u64);
    h.write_u64(pool.active_count as u64);
    h.write_u64(pool.total_allocated);
    h.write_u64(pool.total_stolen);
    h.write_u64(pool.total_dropped);
    h.finish()
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_haptic_pulse_bounds_and_cooldown_throttle() {
        let low: u16 = kani::any();
        let high: u16 = kani::any();
        let dur: u32 = kani::any();
        let cooldown: u64 = kani::any();
        let now_a: u64 = kani::any();
        let now_b: u64 = kani::any();
        let reduced: bool = kani::any();
        let muted: bool = kani::any();

        let raw = HapticPulse {
            low_freq_bps: low,
            high_freq_bps: high,
            duration_ms: dur,
        };
        let clamped = clamp_haptic_pulse_pure(raw, reduced);
        let ceiling = if reduced {
            REDUCED_HAPTICS_CEILING_BPS
        } else {
            BPS_SCALE
        };
        assert!(clamped.low_freq_bps <= ceiling);
        assert!(clamped.high_freq_bps <= ceiling);
        assert!(clamped.duration_ms <= MAX_HAPTIC_DURATION_MS);

        let st0 = HapticThrottleState::new(cooldown);
        let (st1, dec1) = try_emit_haptic_pulse_pure(st0, now_a, raw, muted, reduced);
        if muted {
            assert!(matches!(dec1, HapticDispatchDecision::SuppressedMuted));
        } else {
            assert!(matches!(dec1, HapticDispatchDecision::Emitted { .. }));
            let (_st2, dec2) = try_emit_haptic_pulse_pure(st1, now_b, raw, false, reduced);
            if now_b < now_a || now_b - now_a < st1.cooldown_ms {
                assert!(matches!(
                    dec2,
                    HapticDispatchDecision::ThrottledCooldown { .. }
                ));
            }
        }
    }

    #[kani::proof]
    fn kani_sfx_polyphony_cap_and_strict_priority_stealing() {
        let p0: u8 = kani::any();
        let p1: u8 = kani::any();
        let p2: u8 = kani::any();
        let d0: u32 = kani::any();
        let d1: u32 = kani::any();
        let d2: u32 = kani::any();

        let pool0 = BoundedSfxPolyphonyPool::new(2);
        let (pool1, dec1) = allocate_sfx_voice_pure(pool0, 100, 1, p0, d0);
        assert!(pool1.active_count <= pool1.cap);
        assert!(matches!(dec1, SfxAllocationDecision::Allocated { .. }));

        let (pool2, dec2) = allocate_sfx_voice_pure(pool1, 100, 2, p1, d1);
        assert!(pool2.active_count <= pool2.cap);
        assert!(
            matches!(dec2, SfxAllocationDecision::Allocated { .. })
                || matches!(dec2, SfxAllocationDecision::Stolen { .. })
                || matches!(dec2, SfxAllocationDecision::DroppedCapFull)
        );

        let (pool3, dec3) = allocate_sfx_voice_pure(pool2, 100, 3, p2, d2);
        assert!(pool3.active_count <= pool3.cap);
        if let SfxAllocationDecision::Stolen {
            evicted_priority, ..
        } = dec3
        {
            assert!(p2 > evicted_priority);
        }
    }
}
