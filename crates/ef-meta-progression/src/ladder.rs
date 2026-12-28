//! Ranked ladder tiers, deterministic integer Elo/Glicko-inspired rating updates,
//! tier-floor demotion shields, and Mythic percentile calculation.

use serde::{Deserialize, Serialize};

/// Competitive ranked ladder tier ordered from lowest to highest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RankTier {
    /// Entry tier (`Bronze 4` through `Bronze 1`).
    Bronze,
    /// Intermediate low tier (`Silver 4` through `Silver 1`).
    Silver,
    /// Mid-ladder tier (`Gold 4` through `Gold 1`).
    Gold,
    /// Upper-mid tier (`Platinum 4` through `Platinum 1`).
    Platinum,
    /// Pre-Mythic apex tier (`Diamond 4` through `Diamond 1`).
    Diamond,
    /// Top ladder tier ranked by MMR percentile (`1..=100`).
    Mythic,
}

impl RankTier {
    /// Number of divisions inside a standard tier (`4` down to `1`).
    pub const DIVISIONS_PER_TIER: u8 = 4;

    /// Number of pips required to advance a division in `Bronze..=Diamond`.
    pub const PIPS_PER_DIVISION: u8 = 5;

    /// Minimum division index (highest sub-rank inside a tier).
    pub const HIGHEST_DIVISION: u8 = 1;

    /// Maximum division index (floor sub-rank inside a tier).
    pub const FLOOR_DIVISION: u8 = 4;

    /// Returns the next higher tier, or `None` when already [`Self::Mythic`].
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Bronze => Some(Self::Silver),
            Self::Silver => Some(Self::Gold),
            Self::Gold => Some(Self::Platinum),
            Self::Platinum => Some(Self::Diamond),
            Self::Diamond => Some(Self::Mythic),
            Self::Mythic => None,
        }
    }

    /// Returns the nominal entry MMR for a tier (used for migration and seeding).
    #[must_use]
    pub const fn baseline_mmr(self) -> i32 {
        match self {
            Self::Bronze => 1000,
            Self::Silver => 1200,
            Self::Gold => 1400,
            Self::Platinum => 1600,
            Self::Diamond => 1800,
            Self::Mythic => 2000,
        }
    }

    /// Maps an MMR value to a canonical initial tier and division.
    #[must_use]
    pub const fn tier_and_division_for_mmr(mmr: i32) -> (Self, u8) {
        if mmr >= 2000 {
            (Self::Mythic, Self::HIGHEST_DIVISION)
        } else if mmr >= 1800 {
            (Self::Diamond, division_within_band(mmr, 1800, 200))
        } else if mmr >= 1600 {
            (Self::Platinum, division_within_band(mmr, 1600, 200))
        } else if mmr >= 1400 {
            (Self::Gold, division_within_band(mmr, 1400, 200))
        } else if mmr >= 1200 {
            (Self::Silver, division_within_band(mmr, 1200, 200))
        } else {
            (Self::Bronze, division_within_band(mmr, 1000, 200))
        }
    }
}

const fn division_within_band(mmr: i32, floor: i32, width: i32) -> u8 {
    let offset = if mmr <= floor { 0 } else { mmr - floor };
    let quarter = width / 4;
    let step = offset / quarter;
    if step >= 3 {
        1
    } else if step == 2 {
        2
    } else if step == 1 {
        3
    } else {
        4
    }
}

/// Minimum allowed MMR rating.
pub const MIN_MMR: i32 = 100;

/// Maximum allowed MMR rating.
pub const MAX_MMR: i32 = 3500;

/// Default starting MMR for a new player.
pub const DEFAULT_MMR: i32 = 1000;

/// Minimum rating deviation (settled veteran).
pub const MIN_RD: u32 = 50;

/// Maximum rating deviation (provisional player).
pub const MAX_RD: u32 = 350;

/// Anchor MMR mapped to 50th percentile in Mythic percentage calculations.
pub const MYTHIC_PERCENT_FLOOR_MMR: i32 = 1600;

/// Anchor MMR mapped to 100th percentile in Mythic percentage calculations.
pub const MYTHIC_PERCENT_CEILING_MMR: i32 = 2600;

/// Player's ranked ladder rating and standing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LadderRating {
    /// Hidden/public matchmaking rating (`MIN_MMR..=MAX_MMR`).
    pub mmr: i32,
    /// Rating deviation uncertainty (`MIN_RD..=MAX_RD`), Glicko-inspired.
    pub rd: u32,
    /// Total recorded ranked wins.
    pub wins: u32,
    /// Total recorded ranked losses.
    pub losses: u32,
    /// Current competitive rank tier.
    pub tier: RankTier,
    /// Division within the tier (`4` lowest down to `1` highest; always `1` for `Mythic`).
    pub division: u8,
    /// Pips accumulated inside the current division (`0..PIPS_PER_DIVISION`).
    pub pips: u8,
}

impl Default for LadderRating {
    fn default() -> Self {
        Self::new()
    }
}

impl LadderRating {
    /// Constructs a fresh provisional rating at `Bronze 4` (`0` pips, `1000` MMR, `350` RD).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            mmr: DEFAULT_MMR,
            rd: MAX_RD,
            wins: 0,
            losses: 0,
            tier: RankTier::Bronze,
            division: RankTier::FLOOR_DIVISION,
            pips: 0,
        }
    }

    /// Constructs a rating positioned at the floor of `tier` with the given MMR and RD.
    #[must_use]
    pub const fn at_tier_floor(tier: RankTier, mmr: i32, rd: u32) -> Self {
        let clamped_mmr = clamp_i32(mmr, MIN_MMR, MAX_MMR);
        let clamped_rd = clamp_u32(rd, MIN_RD, MAX_RD);
        let division = match tier {
            RankTier::Mythic => RankTier::HIGHEST_DIVISION,
            _ => RankTier::FLOOR_DIVISION,
        };
        Self {
            mmr: clamped_mmr,
            rd: clamped_rd,
            wins: 0,
            losses: 0,
            tier,
            division,
            pips: 0,
        }
    }

    /// Returns the total number of ranked matches played.
    #[must_use]
    pub const fn total_matches(&self) -> u32 {
        self.wins.saturating_add(self.losses)
    }

    /// Returns the deterministic Mythic percentile (`1..=100`, higher is better)
    /// when in [`RankTier::Mythic`], or `None` for lower tiers.
    #[must_use]
    pub const fn mythic_percent(&self) -> Option<u8> {
        if matches!(self.tier, RankTier::Mythic) {
            Some(calculate_mythic_percentage(self.mmr))
        } else {
            None
        }
    }
}

/// Summary of a single deterministic ranked match result update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingDelta {
    /// MMR prior to the match.
    pub old_mmr: i32,
    /// MMR after the match.
    pub new_mmr: i32,
    /// Signed change in MMR (`new_mmr - old_mmr`).
    pub mmr_delta: i32,
    /// Rating deviation prior to the match.
    pub old_rd: u32,
    /// Rating deviation after the match.
    pub new_rd: u32,
    /// Tier prior to the match.
    pub old_tier: RankTier,
    /// Tier after the match.
    pub new_tier: RankTier,
    /// Division prior to the match.
    pub old_division: u8,
    /// Division after the match.
    pub new_division: u8,
    /// Pips prior to the match.
    pub old_pips: u8,
    /// Pips after the match.
    pub new_pips: u8,
    /// Whether the player promoted to a higher tier.
    pub promoted: bool,
    /// Whether the player dropped to a lower division within their current tier.
    pub demoted: bool,
    /// Whether the tier-floor demotion shield prevented dropping below the tier floor.
    pub demotion_shield_triggered: bool,
    /// Updated Mythic percentile (`1..=100`) when in [`RankTier::Mythic`].
    pub mythic_percent: Option<u8>,
}

/// Deterministic integer expected score in basis points (`0..=10_000`).
///
/// Mirrors the logistic curve `1 / (1 + 10^(-diff / 400))` using symmetric
/// piecewise-linear interpolation so results are bit-exact across platforms
/// (including `wasm32-unknown-unknown`) and satisfy `E(d) + E(-d) == 10_000`.
#[must_use]
pub const fn expected_win_bps(rating_diff: i32) -> i64 {
    // Knot points for diff >= 0: (diff, expected_bps).
    const KNOTS: [(i32, i64); 8] = [
        (0, 5000),
        (50, 5715),
        (100, 6401),
        (200, 7597),
        (300, 8490),
        (400, 9091),
        (600, 9693),
        (800, 9901),
    ];

    if rating_diff < 0 {
        return 10_000 - expected_win_bps(rating_diff.saturating_neg());
    }
    if rating_diff >= 800 {
        return 9950;
    }

    let mut i = 0;
    while i < KNOTS.len() - 1 {
        let (x0, y0) = KNOTS[i];
        let (x1, y1) = KNOTS[i + 1];
        if rating_diff >= x0 && rating_diff <= x1 {
            let num = (rating_diff - x0) as i64 * (y1 - y0);
            let den = (x1 - x0) as i64;
            return y0 + num / den;
        }
        i += 1;
    }
    9950
}

/// Deterministic integer Mythic percentage (`1..=100`, higher is better) from MMR.
#[must_use]
pub const fn calculate_mythic_percentage(mmr: i32) -> u8 {
    if mmr <= MYTHIC_PERCENT_FLOOR_MMR {
        return 1;
    }
    if mmr >= MYTHIC_PERCENT_CEILING_MMR {
        return 100;
    }
    let span = (MYTHIC_PERCENT_CEILING_MMR - MYTHIC_PERCENT_FLOOR_MMR) as i64;
    let offset = (mmr - MYTHIC_PERCENT_FLOOR_MMR) as i64;
    let pct = 1 + (offset * 99) / span;
    if pct < 1 {
        1
    } else if pct > 100 {
        100
    } else {
        pct as u8
    }
}

/// Deterministic Mythic percentage (`1..=100`) relative to an explicit cohort of MMRs.
///
/// Falls back to [`calculate_mythic_percentage`] when `cohort_mmrs` is empty.
#[must_use]
pub fn calculate_mythic_percentage_in_cohort(mmr: i32, cohort_mmrs: &[i32]) -> u8 {
    if cohort_mmrs.is_empty() {
        return calculate_mythic_percentage(mmr);
    }
    let beaten_or_tied = cohort_mmrs.iter().filter(|&&other| mmr >= other).count() as u64;
    let total = cohort_mmrs.len() as u64;
    let pct = (beaten_or_tied * 100) / total;
    pct.clamp(1, 100) as u8
}

/// Applies a single ranked match outcome to `rating` using deterministic integer
/// Elo/Glicko-inspired math, pip/division transitions, and tier-floor demotion shields.
pub fn record_match_result(rating: &mut LadderRating, opponent_mmr: i32, won: bool) -> RatingDelta {
    let old_mmr = rating.mmr;
    let old_rd = rating.rd;
    let old_tier = rating.tier;
    let old_division = rating.division;
    let old_pips = rating.pips;

    let bounded_opponent = clamp_i32(opponent_mmr, MIN_MMR, MAX_MMR);
    let clamped_rd = clamp_u32(rating.rd, MIN_RD, MAX_RD);
    let diff = old_mmr.saturating_sub(bounded_opponent);
    let exp_bps = expected_win_bps(diff);
    let actual_bps = if won { 10_000_i64 } else { 0_i64 };

    // Glicko-inspired dynamic K-factor scaled linearly with RD (22..=64).
    let k_factor = 16_i64 + (i64::from(clamped_rd) * 48_i64) / i64::from(MAX_RD);
    let numerator = k_factor * (actual_bps - exp_bps);
    let mut raw_delta = if numerator >= 0 {
        (numerator + 5_000) / 10_000
    } else {
        (numerator - 5_000) / 10_000
    };
    if won && raw_delta < 1 {
        raw_delta = 1;
    } else if !won && raw_delta > -1 {
        raw_delta = -1;
    }

    let new_mmr = clamp_i32(old_mmr.saturating_add(raw_delta as i32), MIN_MMR, MAX_MMR);
    let rd_decay = if clamped_rd > MIN_RD {
        ((clamped_rd - MIN_RD) / 10).max(1)
    } else {
        0
    };
    let new_rd = clamped_rd.saturating_sub(rd_decay).max(MIN_RD);

    rating.mmr = new_mmr;
    rating.rd = new_rd;

    let mut promoted = false;
    let mut demoted = false;
    let mut demotion_shield_triggered = false;

    if won {
        rating.wins = rating.wins.saturating_add(1);
        if rating.tier != RankTier::Mythic {
            rating.pips = rating.pips.saturating_add(1);
            if rating.pips >= RankTier::PIPS_PER_DIVISION {
                if rating.division > RankTier::HIGHEST_DIVISION {
                    rating.division -= 1;
                    rating.pips = 0;
                } else if let Some(next_tier) = rating.tier.next() {
                    rating.tier = next_tier;
                    rating.division = match next_tier {
                        RankTier::Mythic => RankTier::HIGHEST_DIVISION,
                        _ => RankTier::FLOOR_DIVISION,
                    };
                    rating.pips = 0;
                    promoted = true;
                }
            }
        }
    } else {
        rating.losses = rating.losses.saturating_add(1);
        if rating.tier == RankTier::Mythic {
            // Tier-floor shield prevents dropping out of Mythic while MMR still adjusts.
            demotion_shield_triggered = true;
        } else if rating.pips > 0 {
            rating.pips -= 1;
        } else if rating.division < RankTier::FLOOR_DIVISION {
            rating.division += 1;
            rating.pips = RankTier::PIPS_PER_DIVISION - 1;
            demoted = true;
        } else {
            // Tier-floor shield at (tier, division 4, 0 pips).
            demotion_shield_triggered = true;
        }
    }

    RatingDelta {
        old_mmr,
        new_mmr,
        mmr_delta: new_mmr.saturating_sub(old_mmr),
        old_rd,
        new_rd,
        old_tier,
        new_tier: rating.tier,
        old_division,
        new_division: rating.division,
        old_pips,
        new_pips: rating.pips,
        promoted,
        demoted,
        demotion_shield_triggered,
        mythic_percent: rating.mythic_percent(),
    }
}

const fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

const fn clamp_u32(value: u32, min: u32, max: u32) -> u32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}
