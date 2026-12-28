//! Pure-integer Divergent Universe equation activation thresholds (`2/1`, `4/2`,
//! `6/3`), per-path blessing cap clamping, and overflow-free basis-point synergy
//! multiplier calculation.
//!
//! Reuses [`BASE_BPS`], [`MAX_REWARD_MULTIPLIER_BPS`], and
//! [`ef_core::digest::fnv1a_64`]. Zero Bevy, zero floats, zero unordered maps,
//! zero wall-clock calls, zero RNG, and `wasm32-unknown-unknown`-clean.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::extraction_scaling_and_retention::{BASE_BPS, MAX_REWARD_MULTIPLIER_BPS};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const EQUATION_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Default maximum weighted blessing count tracked per Path.
pub const DEFAULT_PATH_BLESSING_CAP: u8 = 16;

/// Hard upper bound for configurable per-Path blessing caps.
pub const HARD_PATH_BLESSING_CAP: u8 = 32;

/// Canonical tier-1 equation activation threshold (`2` primary / `1` secondary).
pub const EQUATION_TIER_1_PRIMARY: u8 = 2;
/// Secondary blessing threshold for tier 1.
pub const EQUATION_TIER_1_SECONDARY: u8 = 1;

/// Canonical tier-2 equation activation threshold (`4` primary / `2` secondary).
pub const EQUATION_TIER_2_PRIMARY: u8 = 4;
/// Secondary blessing threshold for tier 2.
pub const EQUATION_TIER_2_SECONDARY: u8 = 2;

/// Canonical tier-3 equation activation threshold (`6` primary / `3` secondary).
pub const EQUATION_TIER_3_PRIMARY: u8 = 6;
/// Secondary blessing threshold for tier 3.
pub const EQUATION_TIER_3_SECONDARY: u8 = 3;

/// Primary/secondary weighted blessing requirement for one equation tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationTierThreshold {
    /// Required weighted primary-path blessing count (`>= 1`).
    pub primary_required: u8,
    /// Required weighted secondary-path blessing count.
    pub secondary_required: u8,
}

impl EquationTierThreshold {
    /// Tier-1 threshold (`2/1`).
    pub const TIER_1: Self = Self {
        primary_required: EQUATION_TIER_1_PRIMARY,
        secondary_required: EQUATION_TIER_1_SECONDARY,
    };

    /// Tier-2 threshold (`4/2`).
    pub const TIER_2: Self = Self {
        primary_required: EQUATION_TIER_2_PRIMARY,
        secondary_required: EQUATION_TIER_2_SECONDARY,
    };

    /// Tier-3 threshold (`6/3`).
    pub const TIER_3: Self = Self {
        primary_required: EQUATION_TIER_3_PRIMARY,
        secondary_required: EQUATION_TIER_3_SECONDARY,
    };
}

/// Summary report emitted by [`evaluate_equation_bounds`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationActivationBoundsReport {
    /// Clamped primary-path weighted blessing count (`0..=eff_cap`).
    pub primary_clamped: u8,
    /// Clamped secondary-path weighted blessing count (`0..=eff_cap`).
    pub secondary_clamped: u8,
    /// Highest activated equation tier (`0..=3`).
    pub active_tier: u8,
    /// Bounded synergy multiplier in `[BASE_BPS, MAX_REWARD_MULTIPLIER_BPS]`.
    pub synergy_multiplier_bps: u32,
    /// Deterministic 64-bit FNV-1a digest over the report fields.
    pub digest: u64,
}

/// Clamps a configurable per-path blessing cap into `0..=HARD_PATH_BLESSING_CAP`.
#[must_use]
pub const fn effective_blessing_cap_pure(cap: u8) -> u8 {
    if cap > HARD_PATH_BLESSING_CAP {
        HARD_PATH_BLESSING_CAP
    } else {
        cap
    }
}

/// Clamps a raw blessing count into `0..=effective_blessing_cap_pure(cap)`.
#[must_use]
pub const fn clamp_blessing_count_pure(raw: u8, cap: u8) -> u8 {
    let eff = effective_blessing_cap_pure(cap);
    if raw > eff { eff } else { raw }
}

/// Adds `delta` blessings clamped to `0..=eff_cap`, returning `(next, applied)`.
#[must_use]
pub const fn add_blessing_clamped_pure(current: u8, delta: u8, cap: u8) -> (u8, u8) {
    let eff = effective_blessing_cap_pure(cap);
    let base = if current > eff { eff } else { current };
    let summed = base.saturating_add(delta);
    let next = if summed > eff { eff } else { summed };
    (next, next.saturating_sub(base))
}

/// Exact equation activation threshold check.
#[must_use]
pub const fn is_equation_active_pure(
    primary_count: u8,
    secondary_count: u8,
    threshold: EquationTierThreshold,
) -> bool {
    threshold.primary_required > 0
        && primary_count >= threshold.primary_required
        && secondary_count >= threshold.secondary_required
}

/// Computes the highest activated equation tier (`0..=3`) for `(primary, secondary)`.
#[must_use]
pub const fn highest_equation_tier_pure(primary_count: u8, secondary_count: u8) -> u8 {
    if is_equation_active_pure(
        primary_count,
        secondary_count,
        EquationTierThreshold::TIER_3,
    ) {
        3
    } else if is_equation_active_pure(
        primary_count,
        secondary_count,
        EquationTierThreshold::TIER_2,
    ) {
        2
    } else if is_equation_active_pure(
        primary_count,
        secondary_count,
        EquationTierThreshold::TIER_1,
    ) {
        1
    } else {
        0
    }
}

/// Computes a bounded overflow-free synergy multiplier in
/// `[BASE_BPS, MAX_REWARD_MULTIPLIER_BPS]`.
#[must_use]
pub const fn compute_equation_synergy_bps_pure(
    primary_count: u8,
    secondary_count: u8,
    cap: u8,
) -> u32 {
    let p = clamp_blessing_count_pure(primary_count, cap);
    let s = clamp_blessing_count_pure(secondary_count, cap);
    let tier = highest_equation_tier_pure(p, s);
    let tier_bonus = match tier {
        3 => 15_000_u32,
        2 => 8_000_u32,
        1 => 3_500_u32,
        _ => 0_u32,
    };
    let p_bonus_cnt = if p > 16 { 16_u32 } else { p as u32 };
    let s_bonus_cnt = if s > 16 { 16_u32 } else { s as u32 };
    let raw = BASE_BPS
        .saturating_add(tier_bonus)
        .saturating_add(p_bonus_cnt.saturating_mul(500))
        .saturating_add(s_bonus_cnt.saturating_mul(250));
    if raw > MAX_REWARD_MULTIPLIER_BPS {
        MAX_REWARD_MULTIPLIER_BPS
    } else {
        raw
    }
}

/// Evaluates clamped blessing counts, active tier, synergy bps, and FNV-1a digest.
#[must_use]
pub fn evaluate_equation_bounds(
    primary_raw: u8,
    secondary_raw: u8,
    cap: u8,
) -> EquationActivationBoundsReport {
    let primary_clamped = clamp_blessing_count_pure(primary_raw, cap);
    let secondary_clamped = clamp_blessing_count_pure(secondary_raw, cap);
    let active_tier = highest_equation_tier_pure(primary_clamped, secondary_clamped);
    let synergy_multiplier_bps =
        compute_equation_synergy_bps_pure(primary_clamped, secondary_clamped, cap);
    let mut buf = [0_u8; 7];
    buf[0] = primary_clamped;
    buf[1] = secondary_clamped;
    buf[2] = active_tier;
    buf[3..7].copy_from_slice(&synergy_multiplier_bps.to_le_bytes());
    let digest = fnv1a_64(&buf);
    EquationActivationBoundsReport {
        primary_clamped,
        secondary_clamped,
        active_tier,
        synergy_multiplier_bps,
        digest,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_blessing_cap_and_activation_monotonic() {
        let p = kani::any::<u8>();
        let s = kani::any::<u8>();
        let dp = kani::any::<u8>();
        let ds = kani::any::<u8>();
        let cap = kani::any::<u8>();
        let eff = effective_blessing_cap_pure(cap);

        let cur_p = clamp_blessing_count_pure(p, cap);
        let cur_s = clamp_blessing_count_pure(s, cap);
        let (next_p, app_p) = add_blessing_clamped_pure(cur_p, dp, cap);
        let (next_s, app_s) = add_blessing_clamped_pure(cur_s, ds, cap);

        assert!(next_p <= eff);
        assert!(next_s <= eff);
        assert_eq!(app_p, next_p - cur_p);
        assert_eq!(app_s, next_s - cur_s);

        let t_before = highest_equation_tier_pure(cur_p, cur_s);
        let t_after = highest_equation_tier_pure(next_p, next_s);
        assert!(t_after >= t_before);
        assert_eq!(t_after == 3, next_p >= 6 && next_s >= 3);
        assert_eq!(t_after == 0, next_p < 2 || next_s < 1);
    }

    #[kani::proof]
    fn prove_synergy_multiplier_bps_bounded_and_monotonic() {
        let p = kani::any::<u8>();
        let s = kani::any::<u8>();
        let dp = kani::any::<u8>();
        let ds = kani::any::<u8>();
        let cap = kani::any::<u8>();

        let cur_p = clamp_blessing_count_pure(p, cap);
        let cur_s = clamp_blessing_count_pure(s, cap);
        let (next_p, _) = add_blessing_clamped_pure(cur_p, dp, cap);
        let (next_s, _) = add_blessing_clamped_pure(cur_s, ds, cap);

        let m_before = compute_equation_synergy_bps_pure(cur_p, cur_s, cap);
        let m_after = compute_equation_synergy_bps_pure(next_p, next_s, cap);

        assert!(m_before >= BASE_BPS);
        assert!(m_before <= MAX_REWARD_MULTIPLIER_BPS);
        assert!(m_after >= BASE_BPS);
        assert!(m_after <= MAX_REWARD_MULTIPLIER_BPS);
        assert!(m_after >= m_before);
    }
}
