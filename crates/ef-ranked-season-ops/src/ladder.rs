//! Ranked season ladder management, promotion/demotion protection, soft season resets,
//! idempotent reward track grants, 4p Commander season updates, and shell save syncing.

use std::collections::BTreeSet;

use ef_campaign_meta::CampaignState;
use ef_meta_progression::{
    DEFAULT_MMR, LadderRating, MAX_RD, MetaProfile, RankTier, RatingDelta,
    calculate_mythic_percentage_in_cohort, record_match_result,
};
use ef_playable_shell::PlayableShell;
use serde::{Deserialize, Serialize};

use crate::error::RankedOpsError;
use crate::rating::{
    Glicko2Profile, MatchOutcome, PodPlacementEntry, PodRatingBatch, RatingConfig, RatingUpdate,
    update_1v1, update_commander_pod,
};

/// Ordered list of competitive ranked tiers from `Bronze` through `Mythic`.
pub const ALL_RANK_TIERS: [RankTier; 6] = [
    RankTier::Bronze,
    RankTier::Silver,
    RankTier::Gold,
    RankTier::Platinum,
    RankTier::Diamond,
    RankTier::Mythic,
];

/// Number of demotion-protection grace matches granted upon entering a higher tier.
pub const DEFAULT_PROMOTION_SHIELD_MATCHES: u8 = 3;

/// Reward bundle defined for reaching a given [`RankTier`] peak during a season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierRewardGrant {
    /// Tier threshold unlocked.
    pub tier: RankTier,
    /// Cosmetic shard grant.
    pub shards: u32,
    /// Booster pack vouchers granted.
    pub booster_packs: u32,
    /// Optional cosmetic identifier unlocked inside `ef-meta-progression`.
    pub cosmetic_id: Option<String>,
}

/// Returns the canonical end-of-season reward definition for `tier`.
#[must_use]
pub fn reward_for_tier(tier: RankTier) -> TierRewardGrant {
    match tier {
        RankTier::Bronze => TierRewardGrant {
            tier,
            shards: 50,
            booster_packs: 1,
            cosmetic_id: None,
        },
        RankTier::Silver => TierRewardGrant {
            tier,
            shards: 100,
            booster_packs: 2,
            cosmetic_id: None,
        },
        RankTier::Gold => TierRewardGrant {
            tier,
            shards: 200,
            booster_packs: 3,
            cosmetic_id: Some("sleeve-express-ticket".to_owned()),
        },
        RankTier::Platinum => TierRewardGrant {
            tier,
            shards: 350,
            booster_packs: 4,
            cosmetic_id: None,
        },
        RankTier::Diamond => TierRewardGrant {
            tier,
            shards: 500,
            booster_packs: 5,
            cosmetic_id: Some("playmat-parlor-car".to_owned()),
        },
        RankTier::Mythic => TierRewardGrant {
            tier,
            shards: 750,
            booster_packs: 6,
            cosmetic_id: Some("style-astral-parallax".to_owned()),
        },
    }
}

/// Configuration controlling soft season resets between competitive seasons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonResetConfig {
    /// Anchor MMR toward which ratings compress during reset.
    pub anchor_mmr: i32,
    /// Percentage of distance above/below `anchor_mmr` retained in bps (`6000` = `60%`).
    pub retention_bps: i64,
    /// RD added upon season rollover (clamped to `MAX_RD`).
    pub rd_boost: u32,
}

impl Default for SeasonResetConfig {
    fn default() -> Self {
        Self {
            anchor_mmr: DEFAULT_MMR,
            retention_bps: 6_000,
            rd_boost: 60,
        }
    }
}

/// Per-player ranked season standing unifying `ef-meta-progression` ladder state
/// with deterministic Glicko-2 uncertainty tracking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonStanding {
    /// Unique player identifier.
    pub player_id: String,
    /// Active season ordinal (1-indexed).
    pub season: u32,
    /// Canonical `ef-meta-progression` ladder state (tier, division, pips, MMR, RD).
    pub ladder: LadderRating,
    /// Deterministic Glicko-2 rating profile.
    pub glicko: Glicko2Profile,
    /// Highest tier achieved during this season.
    pub peak_tier: RankTier,
    /// Remaining promotion demotion-protection grace matches.
    pub demotion_protection_matches: u8,
    /// Matches played in the current season.
    pub matches_this_season: u32,
    /// Commander placement tallies (`[1st, 2nd, 3rd, 4th+]`).
    pub commander_placements: [u32; 4],
    /// Reward tiers already granted in this season (ensures idempotency).
    pub claimed_reward_tiers: BTreeSet<RankTier>,
    /// Total shards accumulated from seasonal reward claims.
    pub reward_shards_total: u32,
    /// Total booster pack vouchers accumulated from seasonal reward claims.
    pub reward_packs_total: u32,
}

impl SeasonStanding {
    /// Creates a new player standing at `Bronze 4` for the specified `season`.
    #[must_use]
    pub fn new(player_id: impl Into<String>, season: u32) -> Self {
        let ladder = LadderRating::new();
        let glicko = Glicko2Profile::from_ladder(&ladder);
        Self {
            player_id: player_id.into(),
            season,
            ladder,
            glicko,
            peak_tier: RankTier::Bronze,
            demotion_protection_matches: 0,
            matches_this_season: 0,
            commander_placements: [0; 4],
            claimed_reward_tiers: BTreeSet::new(),
            reward_shards_total: 0,
            reward_packs_total: 0,
        }
    }

    /// Creates a standing seeded at the floor of `tier` with explicit MMR and RD.
    #[must_use]
    pub fn seeded(
        player_id: impl Into<String>,
        season: u32,
        tier: RankTier,
        mmr: i32,
        rd: u32,
    ) -> Self {
        let ladder = LadderRating::at_tier_floor(tier, mmr, rd);
        let glicko = Glicko2Profile::from_ladder(&ladder);
        Self {
            player_id: player_id.into(),
            season,
            ladder,
            glicko,
            peak_tier: tier,
            demotion_protection_matches: 0,
            matches_this_season: 0,
            commander_placements: [0; 4],
            claimed_reward_tiers: BTreeSet::new(),
            reward_shards_total: 0,
            reward_packs_total: 0,
        }
    }
}

/// Receipt emitted after applying a 1v1 ranked match to a [`SeasonStanding`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedMatchReceipt {
    /// Player identifier updated.
    pub player_id: String,
    /// `ef-meta-progression` pip/division/tier delta.
    pub ladder_delta: RatingDelta,
    /// Deterministic Glicko-2 update.
    pub glicko_update: RatingUpdate,
    /// `true` iff promotion demotion-protection grace matches blocked a drop.
    pub promotion_shield_consumed: bool,
    /// Remaining promotion protection matches after this game.
    pub remaining_protection_matches: u8,
}

/// Applies a 1v1 ranked match outcome, updating both the canonical ladder state
/// and Glicko-2 uncertainty profile while enforcing promotion demotion protection.
pub fn apply_ranked_match(
    standing: &mut SeasonStanding,
    opponent: &mut SeasonStanding,
    outcome: MatchOutcome,
    config: &RatingConfig,
) -> Result<RankedMatchReceipt, RankedOpsError> {
    let pre_standing_mmr = standing.ladder.mmr;
    let pre_opp_mmr = opponent.ladder.mmr;
    let pair = update_1v1(&mut standing.glicko, &mut opponent.glicko, outcome, config)?;
    let ladder_delta = update_single_ladder_side(standing, pre_opp_mmr, outcome);
    let _opp_delta = update_single_ladder_side(opponent, pre_standing_mmr, outcome.invert());

    standing.glicko.sync_to_ladder(&mut standing.ladder);
    opponent.glicko.sync_to_ladder(&mut opponent.ladder);

    Ok(RankedMatchReceipt {
        player_id: standing.player_id.clone(),
        ladder_delta: ladder_delta.0,
        glicko_update: pair.player_a,
        promotion_shield_consumed: ladder_delta.1,
        remaining_protection_matches: standing.demotion_protection_matches,
    })
}

fn update_single_ladder_side(
    standing: &mut SeasonStanding,
    opponent_mmr: i32,
    outcome: MatchOutcome,
) -> (RatingDelta, bool) {
    let prev_tier = standing.ladder.tier;
    let prev_div = standing.ladder.division;
    let prev_pips = standing.ladder.pips;
    let mut shield_consumed = false;

    let mut delta = match outcome {
        MatchOutcome::Win => record_match_result(&mut standing.ladder, opponent_mmr, true),
        MatchOutcome::Loss => {
            if standing.demotion_protection_matches > 0
                && prev_div == RankTier::FLOOR_DIVISION
                && prev_pips == 0
            {
                standing.demotion_protection_matches -= 1;
                shield_consumed = true;
                let mut d = record_match_result(&mut standing.ladder, opponent_mmr, false);
                standing.ladder.tier = prev_tier;
                standing.ladder.division = prev_div;
                standing.ladder.pips = prev_pips;
                d.new_tier = prev_tier;
                d.new_division = prev_div;
                d.new_pips = prev_pips;
                d.demoted = false;
                d.demotion_shield_triggered = true;
                d
            } else {
                record_match_result(&mut standing.ladder, opponent_mmr, false)
            }
        }
        MatchOutcome::Draw => {
            let old_mmr = standing.ladder.mmr;
            let old_rd = standing.ladder.rd;
            RatingDelta {
                old_mmr,
                new_mmr: old_mmr,
                mmr_delta: 0,
                old_rd,
                new_rd: old_rd,
                old_tier: prev_tier,
                new_tier: prev_tier,
                old_division: prev_div,
                new_division: prev_div,
                old_pips: prev_pips,
                new_pips: prev_pips,
                promoted: false,
                demoted: false,
                demotion_shield_triggered: false,
                mythic_percent: standing.ladder.mythic_percent(),
            }
        }
    };

    if delta.promoted {
        standing.demotion_protection_matches = DEFAULT_PROMOTION_SHIELD_MATCHES;
        delta.demotion_shield_triggered = false;
    }
    if standing.ladder.tier > standing.peak_tier {
        standing.peak_tier = standing.ladder.tier;
    }
    standing.matches_this_season = standing.matches_this_season.saturating_add(1);
    (delta, shield_consumed)
}

/// Receipt emitted after applying a 4..=6 seat Commander pod to season standings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSeasonPodReceipt {
    /// Pairwise Glicko-2 and zero-sum placement delta batch.
    pub rating_batch: PodRatingBatch,
    /// Per-seat ladder pips applied (`1st: +2, 2nd: +1, 3rd: 0, 4th+: -1`).
    pub pip_deltas: Vec<(String, i8)>,
}

/// Applies Commander pod placements (`4..=6` seats) to ranked season standings.
pub fn apply_commander_pod_placements(
    standings: &mut [SeasonStanding],
    placements: &[u8],
    config: &RatingConfig,
) -> Result<CommanderSeasonPodReceipt, RankedOpsError> {
    if standings.len() != placements.len() {
        return Err(RankedOpsError::InvalidPlacement {
            expected_count: standings.len(),
            actual_count: placements.len(),
            detail: "placements slice length must match standings slice length".to_owned(),
        });
    }

    let mut entries: Vec<PodPlacementEntry> = standings
        .iter()
        .zip(placements.iter().copied())
        .map(|(s, placement)| PodPlacementEntry {
            player_id: s.player_id.clone(),
            profile: s.glicko.clone(),
            placement,
        })
        .collect();

    let rating_batch = update_commander_pod(&mut entries, config)?;
    let mut pip_deltas = Vec::with_capacity(standings.len());

    for ((standing, entry), &placement) in standings.iter_mut().zip(entries).zip(placements.iter())
    {
        standing.glicko = entry.profile;
        standing.glicko.sync_to_ladder(&mut standing.ladder);
        standing.matches_this_season = standing.matches_this_season.saturating_add(1);

        let bucket = usize::from(placement.saturating_sub(1)).min(3);
        standing.commander_placements[bucket] =
            standing.commander_placements[bucket].saturating_add(1);

        let pip_delta = match placement {
            1 => {
                let opp_mmr = standing.ladder.mmr;
                let d1 = record_match_result(&mut standing.ladder, opp_mmr, true);
                let d2 = record_match_result(&mut standing.ladder, opp_mmr, true);
                if d1.promoted || d2.promoted {
                    standing.demotion_protection_matches = DEFAULT_PROMOTION_SHIELD_MATCHES;
                }
                2_i8
            }
            2 => {
                let opp_mmr = standing.ladder.mmr;
                let d = record_match_result(&mut standing.ladder, opp_mmr, true);
                if d.promoted {
                    standing.demotion_protection_matches = DEFAULT_PROMOTION_SHIELD_MATCHES;
                }
                1_i8
            }
            3 => 0_i8,
            _ => {
                let prev_tier = standing.ladder.tier;
                let prev_div = standing.ladder.division;
                let prev_pips = standing.ladder.pips;
                if standing.demotion_protection_matches > 0
                    && prev_div == RankTier::FLOOR_DIVISION
                    && prev_pips == 0
                {
                    standing.demotion_protection_matches -= 1;
                } else {
                    let opp_mmr = standing.ladder.mmr;
                    let _ = record_match_result(&mut standing.ladder, opp_mmr, false);
                    let _ = prev_tier;
                }
                -1_i8
            }
        };
        // Re-sync MMR/RD from authoritative Glicko-2 pod computation.
        standing.glicko.sync_to_ladder(&mut standing.ladder);
        if standing.ladder.tier > standing.peak_tier {
            standing.peak_tier = standing.ladder.tier;
        }
        pip_deltas.push((standing.player_id.clone(), pip_delta));
    }

    Ok(CommanderSeasonPodReceipt {
        rating_batch,
        pip_deltas,
    })
}

/// Maps a tier to its soft-reset starting `(tier, division)`.
#[must_use]
pub const fn soft_reset_tier(tier: RankTier) -> (RankTier, u8) {
    match tier {
        RankTier::Mythic => (RankTier::Platinum, RankTier::FLOOR_DIVISION),
        RankTier::Diamond => (RankTier::Gold, RankTier::FLOOR_DIVISION),
        RankTier::Platinum => (RankTier::Silver, RankTier::FLOOR_DIVISION),
        RankTier::Gold => (RankTier::Bronze, 1),
        RankTier::Silver | RankTier::Bronze => (RankTier::Bronze, RankTier::FLOOR_DIVISION),
    }
}

/// Receipt emitted after rolling a standing into the next ranked season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonResetReceipt {
    /// Player identifier reset.
    pub player_id: String,
    /// Previous season ordinal.
    pub previous_season: u32,
    /// New active season ordinal.
    pub new_season: u32,
    /// Peak tier archived from the previous season.
    pub previous_peak_tier: RankTier,
    /// MMR prior to soft reset.
    pub old_mmr: i32,
    /// MMR after soft reset.
    pub new_mmr: i32,
    /// RD prior to soft reset.
    pub old_rd: u32,
    /// RD after soft reset.
    pub new_rd: u32,
    /// New starting tier after reset.
    pub new_tier: RankTier,
    /// New starting division after reset.
    pub new_division: u8,
}

/// Performs a soft competitive season reset compressing MMR toward `anchor_mmr`,
/// stepping down tier/division, boosting RD conservatively, and clearing seasonal grants.
pub fn soft_season_reset(
    standing: &mut SeasonStanding,
    next_season: u32,
    reset_config: &SeasonResetConfig,
    rating_config: &RatingConfig,
) -> Result<SeasonResetReceipt, RankedOpsError> {
    rating_config.validate()?;
    if next_season <= standing.season {
        return Err(RankedOpsError::InvalidSeasonTransition {
            current: standing.season,
            target: next_season,
        });
    }

    let previous_season = standing.season;
    let previous_peak_tier = standing.peak_tier;
    let old_mmr = standing.glicko.rating;
    let old_rd = standing.glicko.rd;

    let offset = i64::from(old_mmr) - i64::from(reset_config.anchor_mmr);
    let compressed = (offset * reset_config.retention_bps.clamp(0, 10_000)) / 10_000;
    let compressed_i32 =
        i32::try_from(compressed).unwrap_or(if compressed > 0 { i32::MAX } else { i32::MIN });
    let effective_floor = standing
        .glicko
        .rating_floor
        .clamp(rating_config.rating_floor, rating_config.rating_ceiling);
    let new_mmr = reset_config
        .anchor_mmr
        .saturating_add(compressed_i32)
        .clamp(effective_floor, rating_config.rating_ceiling);
    let new_rd = old_rd
        .saturating_add(reset_config.rd_boost)
        .clamp(rating_config.min_rd, MAX_RD);
    let (new_tier, new_division) = soft_reset_tier(standing.ladder.tier);

    standing.season = next_season;
    standing.glicko.rating = new_mmr;
    standing.glicko.rd = new_rd;
    standing.ladder.mmr = new_mmr;
    standing.ladder.rd = new_rd;
    standing.ladder.tier = new_tier;
    standing.ladder.division = new_division;
    standing.ladder.pips = 0;
    standing.peak_tier = new_tier;
    standing.demotion_protection_matches = 0;
    standing.matches_this_season = 0;
    standing.commander_placements = [0; 4];
    standing.claimed_reward_tiers.clear();

    Ok(SeasonResetReceipt {
        player_id: standing.player_id.clone(),
        previous_season,
        new_season: next_season,
        previous_peak_tier,
        old_mmr,
        new_mmr,
        old_rd,
        new_rd,
        new_tier,
        new_division,
    })
}

/// Receipt emitted by [`claim_season_rewards`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewardGrantReceipt {
    /// Player identifier receiving rewards.
    pub player_id: String,
    /// Season ordinal for the claim.
    pub season: u32,
    /// Newly granted reward tiers in ascending order.
    pub granted_tiers: Vec<RankTier>,
    /// Shards added during this call (`0` when already claimed).
    pub shards_granted: u32,
    /// Booster pack vouchers added during this call (`0` when already claimed).
    pub packs_granted: u32,
    /// Cosmetic identifiers newly unlocked during this call.
    pub unlocked_cosmetics: Vec<String>,
    /// `true` iff every eligible tier reward had already been granted.
    pub already_claimed: bool,
}

/// Idempotently grants end-of-season rewards for all tiers from `Bronze` through
/// `standing.peak_tier` and credits shards/cosmetics into `meta_profile`.
pub fn claim_season_rewards(
    standing: &mut SeasonStanding,
    meta_profile: &mut MetaProfile,
) -> RewardGrantReceipt {
    let mut granted_tiers = Vec::new();
    let mut shards_granted = 0_u32;
    let mut packs_granted = 0_u32;
    let mut unlocked_cosmetics = Vec::new();

    for tier in ALL_RANK_TIERS {
        if tier > standing.peak_tier {
            break;
        }
        if !standing.claimed_reward_tiers.insert(tier) {
            continue;
        }
        let grant = reward_for_tier(tier);
        shards_granted = shards_granted.saturating_add(grant.shards);
        packs_granted = packs_granted.saturating_add(grant.booster_packs);
        meta_profile.shards = meta_profile.shards.saturating_add(grant.shards);

        if let Some(cosmetic_id) = grant.cosmetic_id
            && let Some(item) = meta_profile.cosmetics.get_mut(&cosmetic_id)
            && !item.unlocked
        {
            item.unlocked = true;
            unlocked_cosmetics.push(cosmetic_id);
        }
        granted_tiers.push(tier);
    }

    standing.reward_shards_total = standing.reward_shards_total.saturating_add(shards_granted);
    standing.reward_packs_total = standing.reward_packs_total.saturating_add(packs_granted);
    meta_profile.ladder = standing.ladder.clone();

    let already_claimed = granted_tiers.is_empty();
    RewardGrantReceipt {
        player_id: standing.player_id.clone(),
        season: standing.season,
        granted_tiers,
        shards_granted,
        packs_granted,
        unlocked_cosmetics,
        already_claimed,
    }
}

/// Mythic cohort percentile entry computed from an explicit leaderboard slice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MythicCohortEntry {
    /// Player identifier.
    pub player_id: String,
    /// Player's current MMR.
    pub mmr: i32,
    /// Deterministic percentile rank (`1..=100`, higher is better).
    pub percentile: u8,
}

/// Computes bounded Mythic percentiles for all Mythic-tier standings in `standings`.
#[must_use]
pub fn compute_mythic_cohort_ranks(standings: &[SeasonStanding]) -> Vec<MythicCohortEntry> {
    let mythic_mmrs: Vec<i32> = standings
        .iter()
        .filter(|s| s.ladder.tier == RankTier::Mythic)
        .map(|s| s.ladder.mmr)
        .collect();

    standings
        .iter()
        .filter(|s| s.ladder.tier == RankTier::Mythic)
        .map(|s| MythicCohortEntry {
            player_id: s.player_id.clone(),
            mmr: s.ladder.mmr,
            percentile: calculate_mythic_percentage_in_cohort(s.ladder.mmr, &mythic_mmrs),
        })
        .collect()
}

/// Bridges ranked season standing, `ef-campaign-meta` milestone progress, and
/// `ef-playable-shell`'s checksummed [`SaveProfileV1`] persistence layer.
pub fn sync_standing_to_shell(
    standing: &SeasonStanding,
    campaign: &CampaignState,
    shell: &mut PlayableShell,
) -> Result<u64, RankedOpsError> {
    let campaign_bonus = MetaProfile::campaign_milestone_shards(campaign);
    shell.meta_profile.ladder = standing.ladder.clone();
    shell.meta_profile.shards = shell
        .meta_profile
        .shards
        .max(standing.reward_shards_total.saturating_add(campaign_bonus));
    for item in shell.meta_profile.cosmetics.values() {
        if item.unlocked {
            let _ = shell.profile.unlocked_cosmetics.insert(item.id.clone());
        }
    }
    let checksum = shell.sync_meta_save_into_profile()?;
    Ok(checksum)
}
