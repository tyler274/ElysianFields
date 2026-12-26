//! Bounded G44 Formal Proof Ratchet V models and zero-assumption Kani harnesses for:
//! - Pod chess-clock non-negativity, increment cap, and timeout absorption
//! - Replay keyframe index seek clamping, idempotency, monotonicity, and version monotonicity
//! - Spatial audio gain clamp and symmetric peak limiter
//! - Chaos-sim mandatory loop cap termination and commander damage lethal monotonicity

use ef_mtg_rules::LETHAL_COMMANDER_DAMAGE;

/// Total number of new `#[kani::proof]` harnesses introduced in this G44 module.
pub const KANI_FV5_HARNESS_COUNT: usize = 4;

/// Number of seated players in a standard Commander pod.
pub const POD_SEATS: usize = 4;

/// Maximum per-player chess clock balance in milliseconds (1 hour).
pub const MAX_POD_CLOCK_MS: u32 = 3_600_000;

/// Maximum spatial audio bus gain/attenuation in basis points (`1.0000`).
pub const MAX_AUDIO_GAIN_BPS: u16 = 10_000;

/// Fixed-size 4-seat Commander pod chess clock model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PodChessClockModel {
    remaining_ms: [u32; POD_SEATS],
    timed_out: [bool; POD_SEATS],
}

impl PodChessClockModel {
    /// Initializes all seats with `initial_ms`, capped at [`MAX_POD_CLOCK_MS`].
    #[must_use]
    pub const fn new(initial_ms: u32) -> Self {
        let capped = if initial_ms > MAX_POD_CLOCK_MS {
            MAX_POD_CLOCK_MS
        } else {
            initial_ms
        };
        Self {
            remaining_ms: [capped; POD_SEATS],
            timed_out: [capped == 0; POD_SEATS],
        }
    }

    /// Consumes `elapsed_ms` from `seat`'s clock, saturating at `0` and flagging timeout.
    pub fn tick(&mut self, seat: usize, elapsed_ms: u32) -> bool {
        if seat >= POD_SEATS {
            return false;
        }
        let next = self.remaining_ms[seat].saturating_sub(elapsed_ms);
        self.remaining_ms[seat] = next;
        if next == 0 {
            self.timed_out[seat] = true;
        }
        self.timed_out[seat]
    }

    /// Grants a turn increment capped at [`MAX_POD_CLOCK_MS`]; never revives a timed-out seat.
    pub fn add_increment(&mut self, seat: usize, inc_ms: u32) -> bool {
        if seat >= POD_SEATS || self.timed_out[seat] {
            return false;
        }
        let sum = self.remaining_ms[seat].saturating_add(inc_ms);
        self.remaining_ms[seat] = if sum > MAX_POD_CLOCK_MS {
            MAX_POD_CLOCK_MS
        } else {
            sum
        };
        true
    }

    /// Returns remaining milliseconds for `seat`, if in bounds.
    #[must_use]
    pub const fn remaining_of(&self, seat: usize) -> Option<u32> {
        if seat >= POD_SEATS {
            None
        } else {
            Some(self.remaining_ms[seat])
        }
    }

    /// Returns whether `seat` has timed out, if in bounds.
    #[must_use]
    pub const fn is_timed_out(&self, seat: usize) -> Option<bool> {
        if seat >= POD_SEATS {
            None
        } else {
            Some(self.timed_out[seat])
        }
    }
}

/// Clamps a replay keyframe target index into the valid range for `frame_count` frames.
#[must_use]
pub const fn clamp_replay_keyframe(target: u32, frame_count: u32) -> u32 {
    if frame_count == 0 {
        0
    } else if target < frame_count {
        target
    } else {
        frame_count - 1
    }
}

/// Bounded replay archive keyframe cursor with monotonic seek-version counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplaySeekModel {
    frame_count: u32,
    cursor: u32,
    version: u64,
}

impl ReplaySeekModel {
    /// Creates a replay seek model at cursor `0` with initial version `0`.
    #[must_use]
    pub const fn new(frame_count: u32, version: u64) -> Self {
        Self {
            frame_count,
            cursor: 0,
            version,
        }
    }

    /// Seeks to `target` (clamped into valid bounds) and advances the seek version.
    pub fn seek(&mut self, target: u32) -> u32 {
        self.cursor = clamp_replay_keyframe(target, self.frame_count);
        self.version = self.version.saturating_add(1);
        self.cursor
    }

    /// Returns the total frame count of the archive.
    #[must_use]
    pub const fn frame_count(&self) -> u32 {
        self.frame_count
    }

    /// Returns the current clamped keyframe cursor.
    #[must_use]
    pub const fn cursor(&self) -> u32 {
        self.cursor
    }

    /// Returns the monotonic seek version.
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }
}

/// Clamps a spatial audio gain factor (basis points) into `[0, MAX_AUDIO_GAIN_BPS]`.
#[must_use]
pub const fn clamp_audio_gain_bps(raw_gain_bps: u16) -> u16 {
    if raw_gain_bps > MAX_AUDIO_GAIN_BPS {
        MAX_AUDIO_GAIN_BPS
    } else {
        raw_gain_bps
    }
}

/// Applies a symmetric hard peak limiter clamping `sample` into `[-peak_limit, peak_limit]`.
#[must_use]
pub const fn apply_spatial_peak_limiter(sample: i32, peak_limit: u16) -> i32 {
    let hi = peak_limit as i32;
    let lo = -hi;
    if sample < lo {
        lo
    } else if sample > hi {
        hi
    } else {
        sample
    }
}

/// Applies clamped gain scaling (in basis points) followed by symmetric peak limiting.
#[must_use]
pub const fn scale_and_limit_audio_sample(sample: i32, raw_gain_bps: u16, peak_limit: u16) -> i32 {
    let gain = clamp_audio_gain_bps(raw_gain_bps) as i64;
    let scaled = (sample as i64) * gain / (MAX_AUDIO_GAIN_BPS as i64);
    let hi = peak_limit as i64;
    let lo = -hi;
    if scaled < lo {
        -(peak_limit as i32)
    } else if scaled > hi {
        peak_limit as i32
    } else {
        scaled as i32
    }
}

/// Bounded chaos-simulation loop guard enforcing mandatory termination at `max_iterations`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaosLoopGuardModel {
    iterations: u32,
    max_iterations: u32,
    draw_declared: bool,
}

impl ChaosLoopGuardModel {
    /// Creates a new loop guard capped at `max_iterations`.
    #[must_use]
    pub const fn new(max_iterations: u32) -> Self {
        Self {
            iterations: 0,
            max_iterations,
            draw_declared: false,
        }
    }

    /// Executes one loop iteration, returning `true` when continuing and `false` once
    /// the mandatory draw cap is reached.
    pub fn step(&mut self) -> bool {
        if self.iterations < self.max_iterations {
            self.iterations += 1;
            true
        } else {
            self.draw_declared = true;
            false
        }
    }

    /// Returns the number of iterations executed so far.
    #[must_use]
    pub const fn iterations(&self) -> u32 {
        self.iterations
    }

    /// Returns whether the mandatory draw flag has been tripped.
    #[must_use]
    pub const fn draw_declared(&self) -> bool {
        self.draw_declared
    }

    /// Returns the configured maximum iteration cap.
    #[must_use]
    pub const fn max_iterations(&self) -> u32 {
        self.max_iterations
    }
}

/// Fixed-size 4-seat commander combat-damage tracker for chaos-simulation lethality checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaosCommanderDamageModel {
    damage_taken: [u32; POD_SEATS],
}

impl Default for ChaosCommanderDamageModel {
    fn default() -> Self {
        Self::new()
    }
}

impl ChaosCommanderDamageModel {
    /// Creates a zeroed commander damage tracker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            damage_taken: [0; POD_SEATS],
        }
    }

    /// Adds saturating commander combat damage to `seat`.
    pub fn deal_damage(&mut self, seat: usize, amount: u32) -> Option<u32> {
        if seat >= POD_SEATS {
            return None;
        }
        let next = self.damage_taken[seat].saturating_add(amount);
        self.damage_taken[seat] = next;
        Some(next)
    }

    /// Returns whether `seat` has reached lethal commander damage (`>= 21`).
    #[must_use]
    pub const fn is_lethal(&self, seat: usize) -> bool {
        seat < POD_SEATS && self.damage_taken[seat] >= LETHAL_COMMANDER_DAMAGE
    }

    /// Returns the accumulated commander damage for `seat`, if in bounds.
    #[must_use]
    pub const fn damage_of(&self, seat: usize) -> Option<u32> {
        if seat >= POD_SEATS {
            None
        } else {
            Some(self.damage_taken[seat])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pod_chess_clock_ticks_caps_and_absorbs_timeout() {
        let mut clock = PodChessClockModel::new(MAX_POD_CLOCK_MS + 500);
        assert_eq!(clock.remaining_of(0), Some(MAX_POD_CLOCK_MS));
        assert!(!clock.tick(0, MAX_POD_CLOCK_MS - 10));
        assert_eq!(clock.remaining_of(0), Some(10));
        assert!(clock.add_increment(0, 25));
        assert_eq!(clock.remaining_of(0), Some(35));
        assert!(clock.tick(0, 100));
        assert_eq!(clock.remaining_of(0), Some(0));
        assert_eq!(clock.is_timed_out(0), Some(true));
        assert!(!clock.add_increment(0, 500));
        assert_eq!(clock.remaining_of(0), Some(0));
        assert_eq!(clock.remaining_of(1), Some(MAX_POD_CLOCK_MS));
    }

    #[test]
    fn replay_seek_clamps_bounds_and_advances_version() {
        let mut empty = ReplaySeekModel::new(0, 10);
        assert_eq!(empty.seek(5), 0);
        assert_eq!(empty.version(), 11);

        let mut replay = ReplaySeekModel::new(12, 3);
        assert_eq!(replay.seek(50), 11);
        assert_eq!(replay.cursor(), 11);
        assert_eq!(replay.version(), 4);
        assert_eq!(replay.seek(4), 4);
        assert_eq!(replay.version(), 5);
        assert_eq!(clamp_replay_keyframe(clamp_replay_keyframe(99, 12), 12), 11);
    }

    #[test]
    fn spatial_audio_limiter_clamps_symmetrically() {
        assert_eq!(clamp_audio_gain_bps(15_000), MAX_AUDIO_GAIN_BPS);
        assert_eq!(apply_spatial_peak_limiter(-40_000, 32_767), -32_767);
        assert_eq!(apply_spatial_peak_limiter(40_000, 32_767), 32_767);
        assert_eq!(scale_and_limit_audio_sample(20_000, 5_000, 8_000), 8_000);
        assert_eq!(scale_and_limit_audio_sample(-20_000, 5_000, 8_000), -8_000);
        assert_eq!(scale_and_limit_audio_sample(1_000, 5_000, 8_000), 500);
    }

    #[test]
    fn chaos_loop_guard_and_commander_damage_terminate_and_latch_lethal() {
        let mut guard = ChaosLoopGuardModel::new(3);
        assert!(guard.step());
        assert!(guard.step());
        assert!(guard.step());
        assert!(!guard.step());
        assert!(guard.draw_declared());
        assert_eq!(guard.iterations(), 3);
        assert!(!guard.step());
        assert_eq!(guard.iterations(), 3);

        let mut cmdr = ChaosCommanderDamageModel::new();
        assert_eq!(cmdr.deal_damage(2, 20), Some(20));
        assert!(!cmdr.is_lethal(2));
        assert_eq!(cmdr.deal_damage(2, 1), Some(LETHAL_COMMANDER_DAMAGE));
        assert!(cmdr.is_lethal(2));
        assert_eq!(cmdr.deal_damage(2, u32::MAX), Some(u32::MAX));
        assert!(cmdr.is_lethal(2));
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(6)]
    fn verify_pod_chess_clock_bounds() {
        let initial_ms: u32 = kani::any();
        let elapsed_ms: u32 = kani::any();
        let extra_elapsed_ms: u32 = kani::any();
        let inc_ms: u32 = kani::any();
        let seat = (kani::any::<u8>() as usize) & (POD_SEATS - 1);

        let mut clock = PodChessClockModel::new(initial_ms);
        let snap_remaining = clock.remaining_ms;
        let snap_timed_out = clock.timed_out;

        let start = clock.remaining_ms[seat];
        assert!(start <= MAX_POD_CLOCK_MS);
        assert_eq!(clock.timed_out[seat], start == 0);

        let timed_out_after_tick = clock.tick(seat, elapsed_ms);
        let after_tick = clock.remaining_ms[seat];
        assert!(after_tick <= start);
        assert!(after_tick <= MAX_POD_CLOCK_MS);
        assert_eq!(timed_out_after_tick, after_tick == 0);

        // Elementwise check: non-active seats are strictly untouched.
        let mut i = 0;
        while i < POD_SEATS {
            if i != seat {
                assert_eq!(clock.remaining_ms[i], snap_remaining[i]);
                assert_eq!(clock.timed_out[i], snap_timed_out[i]);
            }
            i += 1;
        }

        if timed_out_after_tick {
            // Timeout is absorbing across both further ticks and increment attempts.
            assert!(!clock.add_increment(seat, inc_ms));
            assert!(clock.tick(seat, extra_elapsed_ms));
            assert_eq!(clock.remaining_ms[seat], 0);
            assert!(clock.timed_out[seat]);
        } else {
            assert!(clock.add_increment(seat, inc_ms));
            assert!(clock.remaining_ms[seat] <= MAX_POD_CLOCK_MS);
            assert!(!clock.timed_out[seat]);
        }
    }

    #[kani::proof]
    fn verify_replay_keyframe_seek_bounds() {
        let frame_count: u32 = kani::any();
        let t1: u32 = kani::any();
        let t2: u32 = kani::any();
        // Mask top bit so `ver + 1` is strictly greater without saturating.
        let base_ver: u64 = kani::any::<u64>() & (u64::MAX >> 1);

        let c1 = clamp_replay_keyframe(t1, frame_count);
        let c2 = clamp_replay_keyframe(t2, frame_count);

        if frame_count == 0 {
            assert_eq!(c1, 0);
            assert_eq!(c2, 0);
        } else {
            assert!(c1 < frame_count);
            assert!(c2 < frame_count);
        }

        // Idempotency.
        assert_eq!(clamp_replay_keyframe(c1, frame_count), c1);
        assert_eq!(clamp_replay_keyframe(c2, frame_count), c2);

        // Monotonicity.
        if t1 <= t2 {
            assert!(c1 <= c2);
        } else {
            assert!(c1 >= c2);
        }

        // Seek model preserves archive length and strictly advances version.
        let mut model = ReplaySeekModel::new(frame_count, base_ver);
        let got1 = model.seek(t1);
        assert_eq!(got1, c1);
        assert_eq!(model.cursor(), c1);
        assert_eq!(model.frame_count(), frame_count);
        assert!(model.version() > base_ver);

        let ver_after_1 = model.version();
        let got2 = model.seek(t2);
        assert_eq!(got2, c2);
        assert_eq!(model.frame_count(), frame_count);
        assert!(model.version() > ver_after_1);
    }

    #[kani::proof]
    fn verify_spatial_audio_limiter_clamp() {
        let sample: i32 = kani::any();
        let raw_gain_bps: u16 = kani::any();
        let other_gain_bps: u16 = kani::any();
        let peak_limit: u16 = kani::any();

        let clamped_gain = clamp_audio_gain_bps(raw_gain_bps);
        assert!(clamped_gain <= MAX_AUDIO_GAIN_BPS);
        assert_eq!(clamp_audio_gain_bps(clamped_gain), clamped_gain);

        let other_clamped = clamp_audio_gain_bps(other_gain_bps);
        if raw_gain_bps <= other_gain_bps {
            assert!(clamped_gain <= other_clamped);
        } else {
            assert!(clamped_gain >= other_clamped);
        }

        let hi = i32::from(peak_limit);
        let lo = -hi;

        let limited = apply_spatial_peak_limiter(sample, peak_limit);
        assert!(limited >= lo && limited <= hi);
        assert_eq!(apply_spatial_peak_limiter(limited, peak_limit), limited);

        // Odd symmetry across all non-MIN signed samples (avoid i32::MIN negation overflow).
        if sample != i32::MIN {
            assert_eq!(apply_spatial_peak_limiter(-sample, peak_limit), -limited);
        }

        let out = scale_and_limit_audio_sample(sample, raw_gain_bps, peak_limit);
        assert!(out >= lo && out <= hi);
        assert_eq!(apply_spatial_peak_limiter(out, peak_limit), out);
    }

    #[kani::proof]
    #[kani::unwind(20)]
    fn verify_chaos_sim_loop_cap_and_lethal_monotonicity() {
        let cap = u32::from(kani::any::<u8>() & 0x0f);
        let seat = (kani::any::<u8>() as usize) & (POD_SEATS - 1);
        let cur_dmg: u32 = kani::any();
        let dealt_dmg: u32 = kani::any();

        let mut guard = ChaosLoopGuardModel::new(cap);
        let mut steps_taken: u32 = 0;
        let max_steps = cap + 1;
        while steps_taken < max_steps {
            let cont = guard.step();
            if steps_taken < cap {
                assert!(cont);
                assert!(!guard.draw_declared());
            } else {
                assert!(!cont);
                assert!(guard.draw_declared());
            }
            assert!(guard.iterations() <= cap);
            steps_taken += 1;
        }
        assert_eq!(guard.iterations(), cap);
        assert!(guard.draw_declared());
        // Post-cap step remains latched.
        assert!(!guard.step());
        assert_eq!(guard.iterations(), cap);
        assert!(guard.draw_declared());

        // Commander combat damage monotonicity and lethal absorption.
        let mut cmdr = ChaosCommanderDamageModel::new();
        let _ = cmdr.deal_damage(seat, cur_dmg);
        let snap = cmdr.damage_taken;
        let was_lethal = cmdr.is_lethal(seat);
        assert_eq!(was_lethal, cur_dmg >= LETHAL_COMMANDER_DAMAGE);

        let after = cmdr.deal_damage(seat, dealt_dmg).unwrap();
        assert!(after >= cur_dmg);
        if was_lethal {
            assert!(cmdr.is_lethal(seat));
        }

        // Elementwise check: non-target seats untouched.
        let mut i = 0;
        while i < POD_SEATS {
            if i != seat {
                assert_eq!(cmdr.damage_taken[i], snap[i]);
            }
            i += 1;
        }
    }
}
