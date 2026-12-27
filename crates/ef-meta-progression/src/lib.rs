//! Ranked ladder, Roguelike Ascension A0–A20, cosmetics unlock ledger,
//! wildcard reward integration, and tamper-evident versioned saves.
#![forbid(unsafe_code)]

pub mod ascension;
pub mod cosmetics;
pub mod ladder;
pub mod save;
pub mod xp_level_and_unlock_tier_bounds;

use ef_mtg_deckbuilder::Rarity;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ascension::{AscensionModifiers, MAX_ASCENSION, unlock_next_ascension};
pub use cosmetics::{
    ActiveLoadout, AscensionRewardGrant, CosmeticItem, CosmeticKind, MetaProfile,
    default_cosmetic_catalog,
};
pub use ladder::{
    DEFAULT_MMR, LadderRating, MAX_MMR, MAX_RD, MIN_MMR, MIN_RD, RankTier, RatingDelta,
    calculate_mythic_percentage, calculate_mythic_percentage_in_cohort, expected_win_bps,
    record_match_result,
};
pub use save::{
    CURRENT_SAVE_SCHEMA_VERSION, MetaProfileV1, SAVE_SCHEMA_VERSION_V1, SAVE_SCHEMA_VERSION_V2,
    SaveEnvelope, compute_envelope_digest, decode_and_verify_meta_save, encode_meta_save,
    migrate_envelope_v1_to_v2, migrate_v1_to_v2,
};
pub use xp_level_and_unlock_tier_bounds::{
    BASE_XP_PER_LEVEL, DEFAULT_MAX_PROGRESSION_LEVEL, HARD_MAX_PROGRESSION_LEVEL,
    MAX_ASCENSION_BOUND, MAX_SINGLE_XP_AWARD, MIN_PROGRESSION_LEVEL, ProgressionXpState,
    UNLOCK_TIER_COUNT, UnlockTierClaimResult, XpBoundError, award_xp_bounded_pure,
    checked_add_xp_pure, claim_unlock_tier_idempotent_pure, clamp_max_progression_level_pure,
    cumulative_xp_for_level_pure, level_for_xp_pure,
};

/// Typed errors emitted by the meta-progression subsystem.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MetaProgressionError {
    /// Ascension level exceeded [`MAX_ASCENSION`].
    #[error("invalid ascension level {level}; maximum supported is {max}")]
    InvalidAscensionLevel {
        /// Supplied Ascension level.
        level: u8,
        /// Maximum supported Ascension level.
        max: u8,
    },

    /// Requested cosmetic identifier does not exist in the profile catalog.
    #[error("cosmetic `{cosmetic_id}` not found")]
    CosmeticNotFound {
        /// Missing cosmetic identifier.
        cosmetic_id: String,
    },

    /// Attempted to unlock a cosmetic that is already unlocked.
    #[error("cosmetic `{cosmetic_id}` is already unlocked")]
    CosmeticAlreadyUnlocked {
        /// Already-unlocked cosmetic identifier.
        cosmetic_id: String,
    },

    /// Attempted to equip a cosmetic that has not yet been unlocked.
    #[error("cosmetic `{cosmetic_id}` is locked and cannot be equipped")]
    CosmeticLocked {
        /// Locked cosmetic identifier.
        cosmetic_id: String,
    },

    /// Player does not hold enough shards to unlock the requested cosmetic.
    #[error("insufficient shards for `{cosmetic_id}`: need {needed}, available {available}")]
    InsufficientShards {
        /// Target cosmetic identifier.
        cosmetic_id: String,
        /// Required shard cost.
        needed: u32,
        /// Player's available shard balance.
        available: u32,
    },

    /// Envelope FNV-1a digest did not match the recomputed digest.
    #[error("save digest mismatch: expected {expected:#018x}, computed {actual:#018x}")]
    SaveDigestMismatch {
        /// Digest stored on the envelope.
        expected: u64,
        /// Digest recomputed from `schema_version` and `payload_json`.
        actual: u64,
    },

    /// Envelope carried an unsupported schema version.
    #[error("unsupported save schema version {version}")]
    UnsupportedSchemaVersion {
        /// Unrecognized schema version number.
        version: u32,
    },

    /// JSON serialization or deserialization failure.
    #[error("meta-progression serialization error: {0}")]
    Serialization(String),
}

/// Deterministic summary emitted by [`evaluate_meta_progression_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaProgressionReport {
    /// Final ranked ladder snapshot after the showcase series.
    pub final_ladder: LadderRating,
    /// Total ranked matches simulated in the showcase.
    pub matches_played: u32,
    /// Mythic percentage (`1..=100`) if the profile reached Mythic.
    pub mythic_percent: Option<u8>,
    /// Maximum Ascension level unlocked in the showcase.
    pub max_ascension_unlocked: u8,
    /// Snapshot of maximum-tier (`A20`) cumulative Ascension modifiers.
    pub a20_modifiers: AscensionModifiers,
    /// Cosmetic shard balance remaining after unlock.
    pub remaining_shards: u32,
    /// Number of unlocked cosmetics inside the showcase profile.
    pub unlocked_cosmetics_count: usize,
    /// Total wildcards accumulated across all rarities.
    pub wildcard_total: u32,
    /// Schema version of the encoded save envelope.
    pub save_schema_version: u32,
    /// FNV-1a integrity digest of the encoded save envelope.
    pub save_digest: u64,
    /// Whether decoding and verifying the envelope matched the original profile.
    pub save_roundtrip_verified: bool,
}

/// Runs a deterministic headless showcase spanning ranked ladder updates,
/// Ascension progression, cosmetic unlock, wildcard rewards, and save verification.
#[must_use]
pub fn evaluate_meta_progression_showcase() -> MetaProgressionReport {
    let mut profile = MetaProfile::with_starting_shards("showcase-trailblazer", 500);
    profile.ladder = LadderRating::at_tier_floor(RankTier::Diamond, 1980, 120);

    // Win 20 consecutive Diamond matches against equal-or-stronger opponents to reach Mythic.
    for match_idx in 0..20i32 {
        let opponent = 1980 + (match_idx * 10);
        let _ = record_match_result(&mut profile.ladder, opponent, true);
    }

    // Climb Ascension A0 -> A3 with reward grants.
    for cleared in 0..3u8 {
        let _ = profile.grant_ascension_clear_rewards(cleared);
    }
    profile.grant_wildcard_reward(Rarity::Mythic, 1);

    // Unlock and equip a cosmetic from the default catalog.
    let _ = profile.unlock_cosmetic("sleeve-express-ticket");
    let _ = profile.equip_cosmetic("sleeve-express-ticket");

    let (save_schema_version, save_digest, save_roundtrip_verified) =
        match encode_meta_save(&profile) {
            Ok(envelope) => {
                let verified = decode_and_verify_meta_save(&envelope)
                    .map(|decoded| decoded == profile)
                    .unwrap_or(false);
                (envelope.schema_version, envelope.digest, verified)
            }
            Err(_) => (CURRENT_SAVE_SCHEMA_VERSION, 0, false),
        };

    let unlocked_cosmetics_count = profile.unlocked_cosmetics().len();

    MetaProgressionReport {
        mythic_percent: profile.ladder.mythic_percent(),
        matches_played: profile.ladder.total_matches(),
        final_ladder: profile.ladder,
        max_ascension_unlocked: profile.max_ascension,
        a20_modifiers: AscensionModifiers::for_level(MAX_ASCENSION),
        remaining_shards: profile.shards,
        unlocked_cosmetics_count,
        wildcard_total: profile.wildcards.balances.total(),
        save_schema_version,
        save_digest,
        save_roundtrip_verified,
    }
}

#[cfg(test)]
mod tests {
    use ef_campaign_meta::{CampaignState, WorldArc};
    use ef_mtg_deckbuilder::WildcardBalances;

    use super::*;

    #[test]
    fn ladder_win_increases_mmr_and_lowers_rd() {
        let mut rating = LadderRating::new();
        let delta = record_match_result(&mut rating, 1000, true);
        assert!(delta.mmr_delta > 0);
        assert_eq!(rating.mmr, delta.new_mmr);
        assert!(delta.new_rd < delta.old_rd);
        assert_eq!(rating.wins, 1);
        assert_eq!(rating.losses, 0);
        assert_eq!(rating.pips, 1);
        assert!(!delta.demotion_shield_triggered);
    }

    #[test]
    fn ladder_loss_triggers_demotion_shield_at_tier_floor() {
        let mut gold_floor = LadderRating::at_tier_floor(RankTier::Gold, 1450, 120);
        let delta = record_match_result(&mut gold_floor, 1450, false);
        assert_eq!(gold_floor.tier, RankTier::Gold);
        assert_eq!(gold_floor.division, RankTier::FLOOR_DIVISION);
        assert_eq!(gold_floor.pips, 0);
        assert!(delta.demotion_shield_triggered);
        assert!(!delta.demoted);
        assert!(delta.mmr_delta < 0);
    }

    #[test]
    fn ladder_demotes_division_within_tier_when_above_floor() {
        let mut silver_3 = LadderRating {
            mmr: 1280,
            rd: 100,
            wins: 5,
            losses: 2,
            tier: RankTier::Silver,
            division: 3,
            pips: 0,
        };
        let delta = record_match_result(&mut silver_3, 1280, false);
        assert_eq!(silver_3.tier, RankTier::Silver);
        assert_eq!(silver_3.division, 4);
        assert_eq!(silver_3.pips, RankTier::PIPS_PER_DIVISION - 1);
        assert!(delta.demoted);
        assert!(!delta.demotion_shield_triggered);
    }

    #[test]
    fn ladder_promotes_into_mythic_and_reports_percentage() {
        let mut rating = LadderRating {
            mmr: 1990,
            rd: 80,
            wins: 40,
            losses: 20,
            tier: RankTier::Diamond,
            division: 1,
            pips: RankTier::PIPS_PER_DIVISION - 1,
        };
        let delta = record_match_result(&mut rating, 2100, true);
        assert!(delta.promoted);
        assert_eq!(rating.tier, RankTier::Mythic);
        assert_eq!(rating.division, 1);
        assert_eq!(rating.pips, 0);
        let pct = delta.mythic_percent.expect("mythic percentile present");
        assert!((1..=100).contains(&pct));

        // Losses in Mythic activate the Mythic floor shield while lowering MMR.
        let loss = record_match_result(&mut rating, 1900, false);
        assert_eq!(rating.tier, RankTier::Mythic);
        assert!(loss.demotion_shield_triggered);
        assert!(loss.new_mmr < loss.old_mmr);
    }

    #[test]
    fn expected_win_bps_is_symmetric_and_monotonic() {
        assert_eq!(expected_win_bps(0), 5000);
        for diff in [50, 100, 200, 400, 600, 800] {
            let hi = expected_win_bps(diff);
            let lo = expected_win_bps(-diff);
            assert_eq!(hi + lo, 10_000, "symmetry failed for diff={diff}");
            assert!(hi > 5000);
        }
        assert!(expected_win_bps(400) > expected_win_bps(200));
        assert!(expected_win_bps(200) > expected_win_bps(50));
    }

    #[test]
    fn mythic_percentage_cohort_computation_is_bounded() {
        let cohort = [1800, 1900, 2000, 2100, 2200];
        assert_eq!(calculate_mythic_percentage_in_cohort(1700, &cohort), 1);
        assert_eq!(calculate_mythic_percentage_in_cohort(2000, &cohort), 60);
        assert_eq!(calculate_mythic_percentage_in_cohort(2500, &cohort), 100);
        assert_eq!(
            calculate_mythic_percentage_in_cohort(2000, &[]),
            calculate_mythic_percentage(2000)
        );
    }

    #[test]
    fn ascension_modifiers_are_cumulative_and_monotonic() {
        let a0 = AscensionModifiers::for_level(0);
        assert_eq!(a0.enemy_hp_pct, 100);
        assert_eq!(a0.elite_frequency_pct, 100);
        assert_eq!(a0.shop_cost_pct, 100);
        assert!(!a0.extra_boss_phase);
        assert_eq!(a0.curio_curse_risk, 0);
        assert!(a0.unlocked_labels().is_empty());

        let mut prev = a0;
        for lvl in 1..=MAX_ASCENSION {
            let cur = AscensionModifiers::try_for_level(lvl).expect("valid level");
            assert!(cur.enemy_hp_pct >= prev.enemy_hp_pct);
            assert!(cur.elite_frequency_pct >= prev.elite_frequency_pct);
            assert!(cur.shop_cost_pct >= prev.shop_cost_pct);
            assert!(cur.curio_curse_risk >= prev.curio_curse_risk);
            assert!(cur.extra_boss_phase || !prev.extra_boss_phase);
            prev = cur;
        }

        let a20 = AscensionModifiers::for_level(MAX_ASCENSION);
        assert!(a20.enemy_hp_pct > 140);
        assert!(a20.elite_frequency_pct > 130);
        assert!(a20.shop_cost_pct > 125);
        assert!(a20.extra_boss_phase);
        assert!(a20.has_curio_curse_risk());
        assert_eq!(a20.unlocked_labels().len(), 5);
        assert_eq!(
            AscensionModifiers::try_for_level(MAX_ASCENSION + 1),
            Err(MetaProgressionError::InvalidAscensionLevel {
                level: 21,
                max: MAX_ASCENSION,
            })
        );
    }

    #[test]
    fn unlock_next_ascension_advances_once_and_clamps_at_max() {
        assert_eq!(unlock_next_ascension(0, 0), 1);
        assert_eq!(unlock_next_ascension(5, 2), 5);
        assert_eq!(unlock_next_ascension(5, 5), 6);
        assert_eq!(unlock_next_ascension(5, 9), 6);
        assert_eq!(
            unlock_next_ascension(MAX_ASCENSION, MAX_ASCENSION),
            MAX_ASCENSION
        );
        assert_eq!(unlock_next_ascension(25, 25), MAX_ASCENSION);
    }

    #[test]
    fn cosmetic_unlock_is_atomic_and_rejects_double_unlock() {
        let mut profile = MetaProfile::with_starting_shards("trailblazer", 250);
        assert_eq!(
            profile.unlock_cosmetic("style-astral-parallax"),
            Err(MetaProgressionError::InsufficientShards {
                cosmetic_id: "style-astral-parallax".to_owned(),
                needed: 400,
                available: 250,
            })
        );
        assert_eq!(profile.shards, 250);

        let unlocked = profile
            .unlock_cosmetic("sleeve-express-ticket")
            .expect("unlock succeeds");
        assert!(unlocked.unlocked);
        assert_eq!(profile.shards, 50);

        assert_eq!(
            profile.unlock_cosmetic("sleeve-express-ticket"),
            Err(MetaProgressionError::CosmeticAlreadyUnlocked {
                cosmetic_id: "sleeve-express-ticket".to_owned(),
            })
        );
        assert_eq!(profile.shards, 50);

        assert_eq!(
            profile.equip_cosmetic("playmat-parlor-car"),
            Err(MetaProgressionError::CosmeticLocked {
                cosmetic_id: "playmat-parlor-car".to_owned(),
            })
        );
        profile
            .equip_cosmetic("sleeve-express-ticket")
            .expect("equip unlocked sleeve");
        assert_eq!(
            profile.loadout.get(CosmeticKind::Sleeve),
            Some("sleeve-express-ticket")
        );
    }

    #[test]
    fn wildcard_and_campaign_rewards_integrate_cleanly() {
        let mut profile = MetaProfile::new("trailblazer");
        let g0 = profile.grant_ascension_clear_rewards(0);
        assert_eq!(g0.new_max_ascension, 1);
        assert_eq!(g0.wildcard_rarity, Rarity::Uncommon);
        assert_eq!(profile.wildcards.balance(Rarity::Uncommon), 2);

        profile.max_ascension = 15;
        let g15 = profile.grant_ascension_clear_rewards(15);
        assert_eq!(g15.new_max_ascension, 16);
        assert_eq!(g15.wildcard_rarity, Rarity::Mythic);
        assert_eq!(profile.wildcards.balance(Rarity::Mythic), 1);

        let campaign = CampaignState {
            completed_chapters: ["ch-01".to_owned(), "ch-02".to_owned()]
                .into_iter()
                .collect(),
            completed_worlds: [WorldArc::HertaSpaceStation].into_iter().collect(),
            unlocked_aspects: std::collections::BTreeSet::new(),
            current_world: WorldArc::JariloVI,
            active_aspect: ef_campaign_meta::TrailblazerAspect::Destruction,
            total_stage3d_acts_unlocked: 2,
        };
        assert_eq!(MetaProfile::campaign_milestone_shards(&campaign), 280);
    }

    #[test]
    fn save_envelope_roundtrip_and_tamper_rejection() {
        let mut profile = MetaProfile::with_starting_shards("tester", 500);
        let _ = profile.unlock_cosmetic("playmat-parlor-car");
        let _ = profile.equip_cosmetic("playmat-parlor-car");
        profile.grant_wildcard_reward(Rarity::Rare, 3);
        let _ = record_match_result(&mut profile.ladder, 1050, true);

        let envelope = encode_meta_save(&profile).expect("encode save");
        assert_eq!(envelope.schema_version, SAVE_SCHEMA_VERSION_V2);
        let decoded = decode_and_verify_meta_save(&envelope).expect("verify decode");
        assert_eq!(decoded, profile);

        // Tamper with payload JSON.
        let mut tampered_payload = envelope.clone();
        tampered_payload.payload_json = tampered_payload
            .payload_json
            .replace("\"shards\":150", "\"shards\":99999");
        assert!(matches!(
            decode_and_verify_meta_save(&tampered_payload),
            Err(MetaProgressionError::SaveDigestMismatch { .. })
        ));

        // Tamper with schema_version.
        let mut tampered_version = envelope;
        tampered_version.schema_version = 99;
        assert!(matches!(
            decode_and_verify_meta_save(&tampered_version),
            Err(MetaProgressionError::SaveDigestMismatch { .. })
        ));
    }

    #[test]
    fn save_migration_v1_to_v2_preserves_progression() {
        let v1 = MetaProfileV1 {
            player_id: "legacy-ace".to_owned(),
            shards: 720,
            mmr: 1850,
            wins: 64,
            losses: 31,
            max_ascension: 12,
            unlocked_cosmetic_ids: vec![
                "sleeve-express-ticket".to_owned(),
                "retired-founder-badge".to_owned(),
            ],
            wildcards: WildcardBalances::new(4, 3, 2, 1),
        };
        let payload_json = serde_json::to_string(&v1).expect("serialize v1");
        let v1_env = SaveEnvelope {
            schema_version: SAVE_SCHEMA_VERSION_V1,
            digest: compute_envelope_digest(SAVE_SCHEMA_VERSION_V1, &payload_json),
            payload_json,
        };

        let migrated_v2 = migrate_envelope_v1_to_v2(&v1_env).expect("migrate envelope");
        assert_eq!(migrated_v2.schema_version, SAVE_SCHEMA_VERSION_V2);

        let profile = decode_and_verify_meta_save(&migrated_v2).expect("decode migrated");
        assert_eq!(profile.player_id, "legacy-ace");
        assert_eq!(profile.shards, 720);
        assert_eq!(profile.ladder.mmr, 1850);
        assert_eq!(profile.ladder.tier, RankTier::Diamond);
        assert_eq!(profile.ladder.wins, 64);
        assert_eq!(profile.ladder.losses, 31);
        assert_eq!(profile.max_ascension, 12);
        assert_eq!(
            profile.wildcards.balances,
            WildcardBalances::new(4, 3, 2, 1)
        );
        assert!(profile.cosmetics["sleeve-express-ticket"].unlocked);
        assert!(profile.cosmetics["retired-founder-badge"].unlocked);
        assert!(!profile.cosmetics["playmat-parlor-car"].unlocked);
    }

    #[test]
    fn save_rejects_unsupported_schema_version_even_with_valid_digest() {
        let payload_json = "{}".to_owned();
        let envelope = SaveEnvelope {
            schema_version: 42,
            digest: compute_envelope_digest(42, &payload_json),
            payload_json,
        };
        assert_eq!(
            decode_and_verify_meta_save(&envelope),
            Err(MetaProgressionError::UnsupportedSchemaVersion { version: 42 })
        );
    }

    #[test]
    fn showcase_report_is_deterministic_and_verified() {
        let a = evaluate_meta_progression_showcase();
        let b = evaluate_meta_progression_showcase();
        assert_eq!(a, b);
        assert_eq!(a.final_ladder.tier, RankTier::Mythic);
        assert!(a.mythic_percent.is_some());
        assert_eq!(a.max_ascension_unlocked, 3);
        assert_eq!(a.unlocked_cosmetics_count, 1);
        assert!(a.save_roundtrip_verified);
        assert_eq!(a.save_schema_version, SAVE_SCHEMA_VERSION_V2);
        assert!(a.wildcard_total > 0);
    }
}
