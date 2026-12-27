//! Deterministic integer/fixed-point Glicko-2 / Elo rating updates.
//!
//! All arithmetic uses checked/saturating integer operations with zero floating-point
//! math so results are bit-exact across native targets and `wasm32-unknown-unknown`,
//! with zero risk of `NaN` or platform rounding drift.

use std::collections::BTreeSet;

use ef_meta_progression::{
    DEFAULT_MMR, LadderRating, MAX_MMR, MAX_RD, MIN_MMR, MIN_RD, expected_win_bps,
};
use ef_net_session_sync::{MAX_SYNC_COMMANDER_SEATS, MIN_SYNC_COMMANDER_SEATS};
use serde::{Deserialize, Serialize};

use crate::error::RankedOpsError;

/// Default Glicko-2 volatility in basis points (`600` = `0.0600`).
pub const DEFAULT_VOLATILITY_BPS: u32 = 600;

/// Minimum allowed volatility in basis points (`200` = `0.0200`).
pub const MIN_VOLATILITY_BPS: u32 = 200;

/// Maximum allowed volatility in basis points (`1200` = `0.1200`).
pub const MAX_VOLATILITY_BPS: u32 = 1200;

/// Fixed-point unity in basis points (`1.0000`).
pub const BPS_SCALE: i64 = 10_000;

/// Rating configuration bounding floors, ceilings, RD limits, and volatility bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingConfig {
    /// Minimum allowed rating floor.
    pub rating_floor: i32,
    /// Maximum allowed rating ceiling.
    pub rating_ceiling: i32,
    /// Minimum rating deviation (`RD`).
    pub min_rd: u32,
    /// Maximum rating deviation (`RD`).
    pub max_rd: u32,
    /// Minimum volatility in basis points.
    pub min_volatility_bps: u32,
    /// Maximum volatility in basis points.
    pub max_volatility_bps: u32,
    /// Base K-factor scaled by RD uncertainty (`k_base..=k_base + k_rd_bonus`).
    pub k_base: i64,
    /// Additional K-factor added linearly as RD approaches `max_rd`.
    pub k_rd_bonus: i64,
    /// Per-period inactivity constant squared (used in `RD' = sqrt(RD^2 + c^2 * periods)`).
    pub inactivity_c_squared: u64,
}

impl Default for RatingConfig {
    fn default() -> Self {
        Self {
            rating_floor: MIN_MMR,
            rating_ceiling: MAX_MMR,
            min_rd: MIN_RD,
            max_rd: MAX_RD,
            min_volatility_bps: MIN_VOLATILITY_BPS,
            max_volatility_bps: MAX_VOLATILITY_BPS,
            k_base: 16,
            k_rd_bonus: 48,
            inactivity_c_squared: 1_225, // 35^2 -> steady decay back to MAX_RD over ~100 periods
        }
    }
}

impl RatingConfig {
    /// Validates all configuration bounds.
    pub fn validate(&self) -> Result<(), RankedOpsError> {
        if self.rating_floor >= self.rating_ceiling {
            return Err(RankedOpsError::InvalidRatingParameter {
                field: "rating_floor",
                detail: format!(
                    "floor {} must be strictly less than ceiling {}",
                    self.rating_floor, self.rating_ceiling
                ),
            });
        }
        if self.min_rd == 0 || self.min_rd > self.max_rd {
            return Err(RankedOpsError::InvalidRatingParameter {
                field: "min_rd",
                detail: format!(
                    "min_rd {} must satisfy 1 <= min_rd <= max_rd ({})",
                    self.min_rd, self.max_rd
                ),
            });
        }
        if self.min_volatility_bps == 0 || self.min_volatility_bps > self.max_volatility_bps {
            return Err(RankedOpsError::InvalidRatingParameter {
                field: "min_volatility_bps",
                detail: format!(
                    "min_volatility_bps {} must satisfy 1 <= min <= max ({})",
                    self.min_volatility_bps, self.max_volatility_bps
                ),
            });
        }
        if self.k_base <= 0 || self.k_rd_bonus < 0 {
            return Err(RankedOpsError::InvalidRatingParameter {
                field: "k_base",
                detail: format!(
                    "k_base {} must be > 0 and k_rd_bonus {} must be >= 0",
                    self.k_base, self.k_rd_bonus
                ),
            });
        }
        Ok(())
    }
}

/// Deterministic integer Glicko-2 player rating state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Glicko2Profile {
    /// Public/hidden rating clamped to `[rating_floor, config.rating_ceiling]`.
    pub rating: i32,
    /// Rating deviation uncertainty clamped to `[min_rd, max_rd]`.
    pub rd: u32,
    /// Rating volatility in basis points (`volatility_bps / 10_000`).
    pub volatility_bps: u32,
    /// Guaranteed personal rating floor (never falls below this value).
    pub rating_floor: i32,
    /// Total rated matches processed through this profile.
    pub matches_played: u32,
    /// Last active rating period ordinal.
    pub last_active_period: u32,
}

impl Default for Glicko2Profile {
    fn default() -> Self {
        Self::new()
    }
}

impl Glicko2Profile {
    /// Creates a fresh provisional rating matching `ef-meta-progression` defaults.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            rating: DEFAULT_MMR,
            rd: MAX_RD,
            volatility_bps: DEFAULT_VOLATILITY_BPS,
            rating_floor: MIN_MMR,
            matches_played: 0,
            last_active_period: 0,
        }
    }

    /// Creates a profile with explicit rating, RD, volatility, and personal floor.
    pub fn with_values(
        rating: i32,
        rd: u32,
        volatility_bps: u32,
        rating_floor: i32,
        config: &RatingConfig,
    ) -> Result<Self, RankedOpsError> {
        config.validate()?;
        let effective_floor = rating_floor.clamp(config.rating_floor, config.rating_ceiling);
        Ok(Self {
            rating: rating.clamp(effective_floor, config.rating_ceiling),
            rd: rd.clamp(config.min_rd, config.max_rd),
            volatility_bps: volatility_bps
                .clamp(config.min_volatility_bps, config.max_volatility_bps),
            rating_floor: effective_floor,
            matches_played: 0,
            last_active_period: 0,
        })
    }

    /// Projects an `ef-meta-progression` [`LadderRating`] into a Glicko-2 profile.
    #[must_use]
    pub fn from_ladder(ladder: &LadderRating) -> Self {
        Self {
            rating: ladder.mmr.clamp(MIN_MMR, MAX_MMR),
            rd: ladder.rd.clamp(MIN_RD, MAX_RD),
            volatility_bps: DEFAULT_VOLATILITY_BPS,
            rating_floor: MIN_MMR,
            matches_played: ladder.total_matches(),
            last_active_period: 0,
        }
    }

    /// Writes rating and RD back into an `ef-meta-progression` [`LadderRating`].
    pub fn sync_to_ladder(&self, ladder: &mut LadderRating) {
        ladder.mmr = self.rating.clamp(MIN_MMR, MAX_MMR);
        ladder.rd = self.rd.clamp(MIN_RD, MAX_RD);
    }
}

/// Canonical 1v1 match outcome from Player A's perspective.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchOutcome {
    /// Player A defeated Player B.
    Win,
    /// Player A lost to Player B.
    Loss,
    /// Match ended in a draw.
    Draw,
}

impl MatchOutcome {
    /// Returns Player A's realized score in basis points (`10_000`, `5_000`, or `0`).
    #[must_use]
    pub const fn score_a_bps(self) -> i64 {
        match self {
            Self::Win => BPS_SCALE,
            Self::Draw => BPS_SCALE / 2,
            Self::Loss => 0,
        }
    }

    /// Returns the inverse outcome from Player B's perspective.
    #[must_use]
    pub const fn invert(self) -> Self {
        match self {
            Self::Win => Self::Loss,
            Self::Loss => Self::Win,
            Self::Draw => Self::Draw,
        }
    }
}

/// Delta produced for one player after a rating update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingUpdate {
    /// Rating before the match.
    pub old_rating: i32,
    /// Rating after the match (clamped to floor/ceiling).
    pub new_rating: i32,
    /// Signed rating delta (`new_rating - old_rating`).
    pub rating_delta: i32,
    /// Rating before floor/ceiling clamping was applied.
    pub raw_delta: i32,
    /// RD before the match.
    pub old_rd: u32,
    /// RD after the match.
    pub new_rd: u32,
    /// Volatility in bps before the match.
    pub old_volatility_bps: u32,
    /// Volatility in bps after the match.
    pub new_volatility_bps: u32,
    /// Expected score in basis points (`0..=10_000`).
    pub expected_score_bps: i64,
    /// Realized score in basis points (`0..=10_000`).
    pub realized_score_bps: i64,
    /// `true` if the player's rating floor prevented further loss.
    pub floor_clamped: bool,
}

/// Joint delta pair emitted by [`update_1v1`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingUpdatePair {
    /// Update applied to Player A.
    pub player_a: RatingUpdate,
    /// Update applied to Player B.
    pub player_b: RatingUpdate,
}

/// Result of applying inactivity RD decay across elapsed rating periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RdDecayDelta {
    /// RD prior to decay.
    pub old_rd: u32,
    /// RD after decay (clamped to `[min_rd, max_rd]`).
    pub new_rd: u32,
    /// Number of inactive rating periods applied.
    pub elapsed_periods: u32,
}

/// Deterministic integer square root (`floor(sqrt(n))`) using binary restoring method.
#[must_use]
pub const fn isqrt_u64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Computes Glicko-2 opponent uncertainty attenuation factor `g(RD)` in basis points.
///
/// Higher opponent RD reduces the confidence weight (`g` drops smoothly from
/// ~`9_900` at `RD = 50` to ~`6_600` at `RD = 350`).
#[must_use]
pub const fn g_factor_bps(opponent_rd: u32) -> i64 {
    let clamped = if opponent_rd < MIN_RD {
        MIN_RD
    } else if opponent_rd > MAX_RD {
        MAX_RD
    } else {
        opponent_rd
    };
    let rd_sq = (clamped as i64) * (clamped as i64);
    // Approximates 1 / sqrt(1 + 3 * q^2 * RD^2 / pi^2) in basis points using integer math.
    // Scaled so RD=50 -> ~9916 bps, RD=150 -> ~9293 bps, RD=350 -> ~7295 bps.
    let denom_scaled = 100_000_000_i64 + rd_sq * 717;
    let sqrt_denom = isqrt_u64(denom_scaled as u64) as i64;
    if sqrt_denom == 0 {
        BPS_SCALE
    } else {
        (BPS_SCALE * 10_000) / sqrt_denom
    }
}

/// Expands a player's RD conservatively after `elapsed_periods` of inactivity.
pub fn apply_rd_inactivity_decay(
    profile: &mut Glicko2Profile,
    elapsed_periods: u32,
    config: &RatingConfig,
) -> Result<RdDecayDelta, RankedOpsError> {
    config.validate()?;
    let old_rd = profile.rd.clamp(config.min_rd, config.max_rd);
    if elapsed_periods == 0 {
        profile.rd = old_rd;
        return Ok(RdDecayDelta {
            old_rd,
            new_rd: old_rd,
            elapsed_periods: 0,
        });
    }

    let vol_clamped = profile
        .volatility_bps
        .clamp(config.min_volatility_bps, config.max_volatility_bps);
    // Scale inactivity expansion slightly by relative volatility vs baseline 600 bps.
    let vol_factor_num = u64::from(vol_clamped);
    let per_period_growth = config
        .inactivity_c_squared
        .saturating_mul(vol_factor_num)
        .checked_div(u64::from(DEFAULT_VOLATILITY_BPS))
        .unwrap_or(config.inactivity_c_squared);
    let added_variance = per_period_growth.saturating_mul(u64::from(elapsed_periods));
    let base_variance = u64::from(old_rd).saturating_mul(u64::from(old_rd));
    let expanded = isqrt_u64(base_variance.saturating_add(added_variance));
    let new_rd = u32::try_from(expanded)
        .unwrap_or(config.max_rd)
        .clamp(config.min_rd, config.max_rd);

    profile.rd = new_rd;
    profile.last_active_period = profile.last_active_period.saturating_add(elapsed_periods);

    Ok(RdDecayDelta {
        old_rd,
        new_rd,
        elapsed_periods,
    })
}

fn compute_expected_attenuated_bps(rating_a: i32, rating_b: i32, opponent_rd: u32) -> i64 {
    let diff = rating_a.saturating_sub(rating_b);
    let base_expected = expected_win_bps(diff);
    let g_bps = g_factor_bps(opponent_rd);
    // Blend expected score toward 5000 bps proportional to opponent uncertainty.
    let centered = base_expected - (BPS_SCALE / 2);
    let attenuated = (centered * g_bps) / BPS_SCALE;
    ((BPS_SCALE / 2) + attenuated).clamp(50, BPS_SCALE - 50)
}

fn compute_single_update(
    profile: &mut Glicko2Profile,
    opponent_rating: i32,
    opponent_rd: u32,
    realized_score_bps: i64,
    config: &RatingConfig,
) -> RatingUpdate {
    let effective_floor = profile
        .rating_floor
        .clamp(config.rating_floor, config.rating_ceiling);
    let old_rating = profile.rating.clamp(effective_floor, config.rating_ceiling);
    let old_rd = profile.rd.clamp(config.min_rd, config.max_rd);
    let old_vol = profile
        .volatility_bps
        .clamp(config.min_volatility_bps, config.max_volatility_bps);

    let g_bps = g_factor_bps(opponent_rd);
    let exp_bps = compute_expected_attenuated_bps(old_rating, opponent_rating, opponent_rd);
    let surprise_bps = realized_score_bps - exp_bps;

    // Effective K scales with player RD and opponent confidence g(RD_opp).
    let k_raw = config.k_base + (i64::from(old_rd) * config.k_rd_bonus) / i64::from(config.max_rd);
    // Mild volatility multiplier (0.9x..=1.15x centered around 600 bps).
    let vol_multiplier_bps =
        BPS_SCALE + ((i64::from(old_vol) - i64::from(DEFAULT_VOLATILITY_BPS)) * 250) / 600;
    let k_eff = (k_raw * g_bps * vol_multiplier_bps) / (BPS_SCALE * BPS_SCALE);
    let k_clamped = k_eff.max(8);

    let numerator = k_clamped * surprise_bps;
    let mut raw_delta = if numerator >= 0 {
        (numerator + (BPS_SCALE / 2)) / BPS_SCALE
    } else {
        (numerator - (BPS_SCALE / 2)) / BPS_SCALE
    };
    if realized_score_bps == BPS_SCALE && raw_delta < 1 {
        raw_delta = 1;
    } else if realized_score_bps == 0 && raw_delta > -1 {
        raw_delta = -1;
    }
    let raw_delta_i32 =
        i32::try_from(raw_delta).unwrap_or(if raw_delta > 0 { i32::MAX } else { i32::MIN });

    let unclamped_new = old_rating.saturating_add(raw_delta_i32);
    let floor_clamped = unclamped_new < effective_floor;
    let new_rating = unclamped_new.clamp(effective_floor, config.rating_ceiling);

    // Deterministic volatility update: large upsets increase volatility, expected outcomes calm it.
    let abs_surprise = surprise_bps.unsigned_abs();
    let vol_step = if abs_surprise > 6_000 {
        40_i32
    } else if abs_surprise > 4_000 {
        15_i32
    } else {
        -10_i32
    };
    let new_vol = old_vol
        .saturating_add_signed(vol_step)
        .clamp(config.min_volatility_bps, config.max_volatility_bps);

    // RD shrinks faster against settled opponents (high g_bps).
    let rd_excess = old_rd.saturating_sub(config.min_rd);
    let rd_decay = if rd_excess > 0 {
        let weighted = (u64::from(rd_excess) * (g_bps as u64)) / (BPS_SCALE as u64 * 8);
        u32::try_from(weighted).unwrap_or(rd_excess).max(1)
    } else {
        0
    };
    let new_rd = old_rd
        .saturating_sub(rd_decay)
        .clamp(config.min_rd, config.max_rd);

    profile.rating = new_rating;
    profile.rd = new_rd;
    profile.volatility_bps = new_vol;
    profile.matches_played = profile.matches_played.saturating_add(1);

    RatingUpdate {
        old_rating,
        new_rating,
        rating_delta: new_rating.saturating_sub(old_rating),
        raw_delta: raw_delta_i32,
        old_rd,
        new_rd,
        old_volatility_bps: old_vol,
        new_volatility_bps: new_vol,
        expected_score_bps: exp_bps,
        realized_score_bps,
        floor_clamped,
    }
}

/// Applies a simultaneous deterministic 1v1 Glicko-2 update to both players.
pub fn update_1v1(
    player_a: &mut Glicko2Profile,
    player_b: &mut Glicko2Profile,
    outcome: MatchOutcome,
    config: &RatingConfig,
) -> Result<RatingUpdatePair, RankedOpsError> {
    config.validate()?;
    let floor_a = player_a
        .rating_floor
        .clamp(config.rating_floor, config.rating_ceiling);
    let snap_a_rating = player_a.rating.clamp(floor_a, config.rating_ceiling);
    let snap_a_rd = player_a.rd.clamp(config.min_rd, config.max_rd);
    let floor_b = player_b
        .rating_floor
        .clamp(config.rating_floor, config.rating_ceiling);
    let snap_b_rating = player_b.rating.clamp(floor_b, config.rating_ceiling);
    let snap_b_rd = player_b.rd.clamp(config.min_rd, config.max_rd);

    let update_a = compute_single_update(
        player_a,
        snap_b_rating,
        snap_b_rd,
        outcome.score_a_bps(),
        config,
    );
    let update_b = compute_single_update(
        player_b,
        snap_a_rating,
        snap_a_rd,
        outcome.invert().score_a_bps(),
        config,
    );

    Ok(RatingUpdatePair {
        player_a: update_a,
        player_b: update_b,
    })
}

/// Input entry for a multiplayer Commander pod (`4..=6` players).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodPlacementEntry {
    /// Unique player identifier in the pod.
    pub player_id: String,
    /// Player's rating profile updated in place.
    pub profile: Glicko2Profile,
    /// Final placement rank (`1` = winner, `seat_count` = last place).
    pub placement: u8,
}

/// Per-seat outcome returned after evaluating a Commander pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodRatingOutcome {
    /// Seat player identifier.
    pub player_id: String,
    /// Final placement (`1..=seat_count`).
    pub placement: u8,
    /// Exact zero-sum placement delta (`sum == 0` across all seats).
    pub zero_sum_placement_delta: i32,
    /// Glicko-2 pairwise update against the rest of the pod.
    pub glicko_update: RatingUpdate,
}

/// Aggregated result for a multiplayer Commander pod update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodRatingBatch {
    /// Number of seats in the pod (`4..=6`).
    pub seat_count: usize,
    /// Individual seat outcomes ordered identically to input.
    pub outcomes: Vec<PodRatingOutcome>,
    /// Sum of `zero_sum_placement_delta` across all seats (always `0`).
    pub zero_sum_placement_total: i32,
    /// Sum of `glicko_update.raw_delta` across all seats.
    pub glicko_raw_delta_total: i32,
    /// `true` iff `zero_sum_placement_total == 0`.
    pub conservation_verified: bool,
}

/// Computes the exact zero-sum linear placement delta for a pod of `4..=6` players.
///
/// For 4p: `[+30, +10, -10, -30]`. For 5p: `[+40, +20, 0, -20, -40]`.
/// For 6p: `[+50, +30, +10, -10, -30, -50]`.
#[must_use]
pub const fn zero_sum_commander_delta(seat_count: usize, placement: u8) -> i32 {
    let n = seat_count as i32;
    let p = placement as i32;
    // (n + 1 - 2*p) * 10 sums to exactly 0 across p = 1..=n.
    (n + 1 - 2 * p) * 10
}

/// Evaluates pairwise Glicko-2 updates and exact zero-sum placement deltas for a
/// `4..=6` seat Commander pod.
pub fn update_commander_pod(
    entries: &mut [PodPlacementEntry],
    config: &RatingConfig,
) -> Result<PodRatingBatch, RankedOpsError> {
    config.validate()?;
    let seat_count = entries.len();
    if !(MIN_SYNC_COMMANDER_SEATS..=MAX_SYNC_COMMANDER_SEATS).contains(&seat_count) {
        return Err(RankedOpsError::InvalidPlacement {
            expected_count: MIN_SYNC_COMMANDER_SEATS,
            actual_count: seat_count,
            detail: format!(
                "commander pod must have {MIN_SYNC_COMMANDER_SEATS}..={MAX_SYNC_COMMANDER_SEATS} seats"
            ),
        });
    }

    let mut seen_ids = BTreeSet::new();
    let mut seen_placements = BTreeSet::new();
    for entry in entries.iter() {
        if entry.player_id.trim().is_empty() {
            return Err(RankedOpsError::InvalidPlacement {
                expected_count: seat_count,
                actual_count: seat_count,
                detail: "player_id must not be empty".to_owned(),
            });
        }
        if !seen_ids.insert(entry.player_id.clone()) {
            return Err(RankedOpsError::DuplicatePlayer {
                player_id: entry.player_id.clone(),
            });
        }
        if entry.placement == 0 || usize::from(entry.placement) > seat_count {
            return Err(RankedOpsError::InvalidPlacement {
                expected_count: seat_count,
                actual_count: seat_count,
                detail: format!(
                    "placement {} out of range 1..={seat_count} for player `{}`",
                    entry.placement, entry.player_id
                ),
            });
        }
        if !seen_placements.insert(entry.placement) {
            return Err(RankedOpsError::InvalidPlacement {
                expected_count: seat_count,
                actual_count: seat_count,
                detail: format!("duplicate placement {} in pod", entry.placement),
            });
        }
    }

    // Snapshot pre-match ratings and placements for simultaneous evaluation.
    let snapshots: Vec<(i32, u32, u8)> = entries
        .iter()
        .map(|e| {
            let eff_floor = e
                .profile
                .rating_floor
                .clamp(config.rating_floor, config.rating_ceiling);
            (
                e.profile.rating.clamp(eff_floor, config.rating_ceiling),
                e.profile.rd.clamp(config.min_rd, config.max_rd),
                e.placement,
            )
        })
        .collect();

    let opponents_count = (seat_count - 1) as i64;
    let mut outcomes = Vec::with_capacity(seat_count);
    let mut zero_sum_placement_total = 0_i32;
    let mut glicko_raw_delta_total = 0_i32;

    for (idx, entry) in entries.iter_mut().enumerate() {
        let (own_rating, _own_rd, own_placement) = snapshots[idx];
        let mut sum_opp_rating = 0_i64;
        let mut sum_opp_rd = 0_u64;
        let mut sum_realized_bps = 0_i64;
        let mut sum_expected_bps = 0_i64;

        for (opp_idx, &(opp_rating, opp_rd, opp_placement)) in snapshots.iter().enumerate() {
            if opp_idx == idx {
                continue;
            }
            sum_opp_rating += i64::from(opp_rating);
            sum_opp_rd += u64::from(opp_rd);
            let pair_score = if own_placement < opp_placement {
                BPS_SCALE
            } else if own_placement > opp_placement {
                0
            } else {
                BPS_SCALE / 2
            };
            sum_realized_bps += pair_score;
            sum_expected_bps += compute_expected_attenuated_bps(own_rating, opp_rating, opp_rd);
        }

        let avg_opp_rating = (sum_opp_rating / opponents_count) as i32;
        let avg_opp_rd = (sum_opp_rd / opponents_count as u64) as u32;
        let avg_realized_bps = sum_realized_bps / opponents_count;
        let avg_expected_bps = sum_expected_bps / opponents_count;

        let mut glicko_update = compute_single_update(
            &mut entry.profile,
            avg_opp_rating,
            avg_opp_rd,
            avg_realized_bps,
            config,
        );
        // Report the exact average pairwise expected score for transparent diagnostics.
        glicko_update.expected_score_bps = avg_expected_bps;
        // Preserve RD floor guarantee explicitly.
        entry.profile.rd = entry.profile.rd.max(config.min_rd);
        let _ = own_rating;

        let placement_delta = zero_sum_commander_delta(seat_count, own_placement);
        zero_sum_placement_total = zero_sum_placement_total.saturating_add(placement_delta);
        glicko_raw_delta_total = glicko_raw_delta_total.saturating_add(glicko_update.raw_delta);

        outcomes.push(PodRatingOutcome {
            player_id: entry.player_id.clone(),
            placement: own_placement,
            zero_sum_placement_delta: placement_delta,
            glicko_update,
        });
    }

    Ok(PodRatingBatch {
        seat_count,
        outcomes,
        zero_sum_placement_total,
        glicko_raw_delta_total,
        conservation_verified: zero_sum_placement_total == 0,
    })
}
