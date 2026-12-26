//! Deterministic showcase runner and JSON exporter for `ef-ranked-season-ops`.

use std::collections::BTreeSet;

use ef_campaign_meta::{CampaignState, TrailblazerAspect, WorldArc};
use ef_meta_progression::{MetaProfile, RankTier};
use ef_playable_shell::{PlayableShell, RenderBudgetTier, fnv1a_64_digest};
use serde::{Deserialize, Serialize};

use crate::error::RankedOpsError;
use crate::ladder::{
    SeasonResetConfig, SeasonStanding, apply_commander_pod_placements, apply_ranked_match,
    claim_season_rewards, compute_mythic_cohort_ranks, soft_season_reset, sync_standing_to_shell,
};
use crate::matchmaker::{MatchmakerConfig, MatchmakerQueue, QueueEntry, QueueFormat, RegionCode};
use crate::rating::{MatchOutcome, RatingConfig, apply_rd_inactivity_decay};
use crate::telemetry::{
    MatchTelemetryRecord, SeasonTelemetryReport, TelemetryThresholds, rollup_season_telemetry,
};

/// Consolidated deterministic showcase report emitted by [`run_ranked_season_ops_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedSeasonOpsReport {
    /// Active season exercised before soft reset.
    pub season: u32,
    /// Number of 1v1 rated matches simulated in the showcase.
    pub matches_1v1_simulated: u32,
    /// Final MMR of the showcase climber before season reset.
    pub climber_peak_mmr: i32,
    /// Peak tier achieved during the showcase climb.
    pub climber_peak_tier: RankTier,
    /// Number of RD inactivity decay checks applied cleanly.
    pub rd_after_inactivity: u32,
    /// Commander 4-player zero-sum placement delta sum (always `0`).
    pub commander_zero_sum_total: i32,
    /// `true` iff promotion shield prevented a tier-floor drop on loss.
    pub promotion_shield_verified: bool,
    /// Shards granted on the first reward claim.
    pub reward_shards_first_claim: u32,
    /// Shards granted on the second (idempotent) reward claim (always `0`).
    pub reward_shards_duplicate_claim: u32,
    /// MMR after soft season rollover to Season 2.
    pub post_reset_mmr: i32,
    /// Tier after soft season rollover to Season 2.
    pub post_reset_tier: RankTier,
    /// FNV-1a 64-bit checksum of the synced `ef-playable-shell` save profile.
    pub shell_save_checksum: u64,
    /// Authoritative session sync checkpoint checksum for the matched 4p Commander pod.
    pub commander_pod_sync_checksum: Option<u64>,
    /// Number of Mythic cohort entries ranked.
    pub mythic_cohort_size: usize,
    /// Matches formed by the widening queue matcher.
    pub queue_matches_formed: usize,
    /// Offline telemetry rollup snapshot.
    pub telemetry: SeasonTelemetryReport,
    /// `true` iff every verification invariant passed.
    pub all_checks_passed: bool,
    /// Deterministic FNV-1a 64-bit digest covering key report metrics.
    pub report_digest: u64,
}

/// Runs a deterministic end-to-end showcase spanning Glicko-2 ratings, Commander 4p
/// conservation, promotion protection, soft season resets, idempotent reward grants,
/// `ef-playable-shell` / `ef-campaign-meta` save sync, `ef-net-session-sync` pod
/// matchmaking, and offline telemetry rollups.
pub fn run_ranked_season_ops_showcase() -> Result<RankedSeasonOpsReport, RankedOpsError> {
    let rating_cfg = RatingConfig::default();
    let reset_cfg = SeasonResetConfig::default();

    let mut climber = SeasonStanding::seeded("stelle", 1, RankTier::Diamond, 1980, 120);
    let mut rival = SeasonStanding::seeded("dan-heng", 1, RankTier::Diamond, 1990, 110);
    let mut mythic_peer = SeasonStanding::seeded("himeko", 1, RankTier::Mythic, 2120, 75);
    mythic_peer.ladder.tier = RankTier::Mythic;

    // 1. Climb 1v1 until climber hits Mythic (or up to 25 matches).
    let mut matches_1v1_simulated = 0_u32;
    for idx in 0..25 {
        rival.glicko.rating = 1970 + idx * 8;
        rival.ladder.mmr = rival.glicko.rating;
        let _ = apply_ranked_match(&mut climber, &mut rival, MatchOutcome::Win, &rating_cfg)?;
        matches_1v1_simulated += 1;
        if climber.ladder.tier == RankTier::Mythic {
            break;
        }
    }
    let climber_peak_mmr = climber.glicko.rating;
    let climber_peak_tier = climber.ladder.tier;

    // 2. Verify promotion shield holds tier on immediate loss at floor.
    let mut shield_target = SeasonStanding::seeded("march-7th", 1, RankTier::Gold, 1400, 100);
    shield_target.demotion_protection_matches = 2;
    let shield_receipt = apply_ranked_match(
        &mut shield_target,
        &mut rival,
        MatchOutcome::Loss,
        &rating_cfg,
    )?;
    let promotion_shield_verified =
        shield_receipt.promotion_shield_consumed && shield_target.ladder.tier == RankTier::Gold;

    // 3. Apply inactivity RD decay.
    let rd_decay = apply_rd_inactivity_decay(&mut climber.glicko, 4, &rating_cfg)?;
    let rd_after_inactivity = rd_decay.new_rd;

    // 4. Evaluate 4p Commander pod with zero-sum conservation.
    let mut pod = vec![
        SeasonStanding::seeded("stelle", 1, RankTier::Platinum, 1650, 100),
        SeasonStanding::seeded("march-7th", 1, RankTier::Platinum, 1640, 100),
        SeasonStanding::seeded("dan-heng", 1, RankTier::Platinum, 1660, 100),
        SeasonStanding::seeded("welt", 1, RankTier::Platinum, 1655, 100),
    ];
    let pod_receipt = apply_commander_pod_placements(&mut pod, &[1, 2, 3, 4], &rating_cfg)?;
    let commander_zero_sum_total = pod_receipt.rating_batch.zero_sum_placement_total;

    // 5. Mythic cohort percentile calculation.
    let cohort = compute_mythic_cohort_ranks(&[climber.clone(), mythic_peer]);
    let mythic_cohort_size = cohort.len();

    // 6. Claim season rewards twice to verify idempotency.
    let mut meta_profile = MetaProfile::with_starting_shards("stelle", 100);
    let first_claim = claim_season_rewards(&mut climber, &mut meta_profile);
    let second_claim = claim_season_rewards(&mut climber, &mut meta_profile);
    let reward_shards_first_claim = first_claim.shards_granted;
    let reward_shards_duplicate_claim = second_claim.shards_granted;

    // 7. Soft reset into Season 2.
    let reset = soft_season_reset(&mut climber, 2, &reset_cfg, &rating_cfg)?;
    let post_reset_mmr = reset.new_mmr;
    let post_reset_tier = reset.new_tier;

    // 8. Bridge standing + campaign state into ef-playable-shell checksummed save.
    let mut shell = PlayableShell::new("stelle-ranked", RenderBudgetTier::Desktop)?;
    shell.meta_profile = meta_profile;
    let campaign = CampaignState {
        completed_chapters: ["ch-01".to_owned()].into_iter().collect(),
        completed_worlds: [WorldArc::HertaSpaceStation].into_iter().collect(),
        unlocked_aspects: BTreeSet::new(),
        current_world: WorldArc::JariloVI,
        active_aspect: TrailblazerAspect::Destruction,
        total_stage3d_acts_unlocked: 1,
    };
    let shell_save_checksum = sync_standing_to_shell(&climber, &campaign, &mut shell)?;

    // 9. Matchmaking widening queue + 4p pod authoritative sync check.
    let mut queue = MatchmakerQueue::new(MatchmakerConfig::default());
    for (id, rating, ping_ms) in [
        ("p1", 1500, 35),
        ("p2", 1680, 48),
        ("p3", 1520, 40),
        ("p4", 1620, 52),
    ] {
        queue.enqueue(QueueEntry {
            player_id: id.to_owned(),
            party_id: None,
            party_size: 1,
            rating,
            rd: 90,
            region: RegionCode::NaEast,
            ping_ms,
            wait_secs: 0,
            format: QueueFormat::CommanderPod4p,
            recent_opponents: BTreeSet::new(),
        })?;
    }
    let early = queue.tick_match_commander_pod()?;
    let early_empty = early.formed_matches.is_empty();
    queue.advance_wait(30);
    let widened = queue.tick_match_commander_pod()?;
    let queue_matches_formed = widened.formed_matches.len();
    let commander_pod_sync_checksum = widened
        .formed_matches
        .first()
        .and_then(|m| m.sync_checkpoint_checksum);

    // 10. Offline season telemetry rollup (balanced cohort).
    let records = build_showcase_telemetry_records();
    let telemetry = rollup_season_telemetry(1, &records, &TelemetryThresholds::default())?;

    let all_checks_passed = climber_peak_tier == RankTier::Mythic
        && promotion_shield_verified
        && commander_zero_sum_total == 0
        && reward_shards_first_claim > 0
        && reward_shards_duplicate_claim == 0
        && shell_save_checksum != 0
        && early_empty
        && queue_matches_formed == 1
        && commander_pod_sync_checksum.is_some()
        && telemetry.healthy;

    let digest_payload = format!(
        "s1:{matches_1v1_simulated}:{climber_peak_mmr}:{commander_zero_sum_total}:{reward_shards_first_claim}:{post_reset_mmr}:{shell_save_checksum}:{queue_matches_formed}:{}:{all_checks_passed}",
        telemetry.total_matches
    );
    let report_digest = fnv1a_64_digest(digest_payload.as_bytes());

    Ok(RankedSeasonOpsReport {
        season: 1,
        matches_1v1_simulated,
        climber_peak_mmr,
        climber_peak_tier,
        rd_after_inactivity,
        commander_zero_sum_total,
        promotion_shield_verified,
        reward_shards_first_claim,
        reward_shards_duplicate_claim,
        post_reset_mmr,
        post_reset_tier,
        shell_save_checksum,
        commander_pod_sync_checksum,
        mythic_cohort_size,
        queue_matches_formed,
        telemetry,
        all_checks_passed,
        report_digest,
    })
}

/// Serializes [`run_ranked_season_ops_showcase`] as pretty-printed JSON.
pub fn run_ranked_season_ops_showcase_json() -> Result<String, RankedOpsError> {
    let report = run_ranked_season_ops_showcase()?;
    serde_json::to_string_pretty(&report)
        .map_err(|err| RankedOpsError::Serialization(err.to_string()))
}

fn build_showcase_telemetry_records() -> Vec<MatchTelemetryRecord> {
    let matchups = [
        ("UW Control", "UW", "BR Midrange", "BR", false, 18, 42, 620),
        ("BR Midrange", "BR", "RG Aggro", "RG", false, 24, 38, 480),
        ("RG Aggro", "RG", "UW Control", "UW", false, 15, 51, 390),
        ("UW Control", "UW", "RG Aggro", "RG", false, 31, 44, 540),
        ("BR Midrange", "BR", "UW Control", "UW", false, 22, 47, 510),
        ("RG Aggro", "RG", "BR Midrange", "BR", false, 19, 36, 430),
        ("UG Tempo", "UG", "UW Control", "UW", false, 27, 49, 495),
        ("UW Control", "UW", "UG Tempo", "UG", false, 21, 40, 560),
        ("BR Midrange", "BR", "UG Tempo", "UG", false, 28, 45, 505),
        ("UG Tempo", "UG", "BR Midrange", "BR", false, 20, 41, 460),
        ("RG Aggro", "RG", "UG Tempo", "UG", false, 17, 53, 415),
        ("UG Tempo", "UG", "RG Aggro", "RG", false, 26, 39, 475),
        ("UW Control", "UW", "UW Control", "UW", true, 33, 46, 710),
    ];

    matchups
        .iter()
        .enumerate()
        .map(
            |(idx, &(w_arch, w_col, l_arch, l_col, mirror, wait, ping, dur))| {
                MatchTelemetryRecord {
                    match_id: format!("tel-{idx:03}"),
                    format: QueueFormat::Standard1v1,
                    queue_wait_secs: wait,
                    winner_archetype: w_arch.to_owned(),
                    loser_archetype: l_arch.to_owned(),
                    winner_colors: w_col.to_owned(),
                    loser_colors: l_col.to_owned(),
                    mirror_match: mirror,
                    duration_secs: dur,
                    latency_ms: ping,
                }
            },
        )
        .collect()
}
