#![forbid(unsafe_code)]
//! Integration tests for pure-integer GemCAD + reverse-intaglio scoring,
//! bounded card upgrade power bonus, and learned-design permanence guards.

use std::collections::BTreeSet;

use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, INTAGLIO_SCORING_KANI_HARNESS_COUNT,
    IntaglioScoringError, IntaglioUpgradeInput, MAX_CARD_UPGRADE_POWER_BONUS,
    MAX_COMBINED_SCORE_BPS, MAX_LIGHT_RETURN_BPS, MAX_REVERSE_INTAGLIO_RELIEF_UM, QualityTier,
    ReliefCarvingFace, bounded_upgrade_power_bonus_pure, compute_combined_intaglio_score_bps_pure,
    merge_learned_designs_append_only, relief_depth_to_bps_pure, score_intaglio_upgrade,
    settle_extraction_preserving_designs_pure, verify_learned_design_permanence_pure,
};

#[test]
fn gemcad_and_reverse_intaglio_scoring_endpoints_bounds_and_errors() {
    assert_eq!(INTAGLIO_SCORING_KANI_HARNESS_COUNT, 2);
    assert_eq!(relief_depth_to_bps_pure(0), Ok(0));
    assert_eq!(
        relief_depth_to_bps_pure(MAX_REVERSE_INTAGLIO_RELIEF_UM),
        Ok(MAX_COMBINED_SCORE_BPS)
    );
    assert_eq!(
        relief_depth_to_bps_pure(MAX_REVERSE_INTAGLIO_RELIEF_UM + 1),
        Err(IntaglioScoringError::ReliefDepthOutOfRange {
            depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM + 1
        })
    );
    assert_eq!(
        compute_combined_intaglio_score_bps_pure(
            MAX_LIGHT_RETURN_BPS + 1,
            1_000,
            ReliefCarvingFace::PavilionReverse
        ),
        Err(IntaglioScoringError::LightReturnOutOfRange {
            bps: MAX_LIGHT_RETURN_BPS + 1
        })
    );

    let low = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 2_000,
        reverse_intaglio_depth_um: 500,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Standard,
    })
    .expect("valid low input");
    let high = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: MAX_LIGHT_RETURN_BPS,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Heirloom,
    })
    .expect("valid heirloom max input");

    assert!(high.combined_score_bps > low.combined_score_bps);
    assert_eq!(high.combined_score_bps, MAX_COMBINED_SCORE_BPS);
    assert_eq!(high.card_power_bonus, MAX_CARD_UPGRADE_POWER_BONUS);
    assert!(high.card_power_bonus >= low.card_power_bonus);

    // Table surface weights light-return more heavily than pavilion reverse.
    let reverse_score =
        compute_combined_intaglio_score_bps_pure(4_000, 2_500, ReliefCarvingFace::PavilionReverse)
            .expect("reverse score");
    let table_score =
        compute_combined_intaglio_score_bps_pure(4_000, 2_500, ReliefCarvingFace::TableSurface)
            .expect("table score");
    assert!(reverse_score > table_score);
    assert_eq!(
        bounded_upgrade_power_bonus_pure(u16::MAX, QualityTier::Heirloom),
        MAX_CARD_UPGRADE_POWER_BONUS
    );
}

#[test]
fn learned_designs_survive_all_extraction_loss_outcomes_and_block_deletions() {
    let initial = ExtractionDesignState {
        learned_design_mask: (1_u64 << 2) | (1_u64 << 19) | (1_u64 << 63),
        banked_shards: 400,
        pending_extraction_shards: 125,
        forfeited_shards: 30,
    };

    for outcome in [
        ExtractionOutcomeKind::ExtractedSafe,
        ExtractionOutcomeKind::EliminatedInRaid,
        ExtractionOutcomeKind::BetrayedInRaid,
        ExtractionOutcomeKind::AbortedDisconnect,
    ] {
        let after = settle_extraction_preserving_designs_pure(initial, outcome);
        assert_eq!(after.learned_design_mask, initial.learned_design_mask);
        assert_eq!(
            verify_learned_design_permanence_pure(
                initial.learned_design_mask,
                after.learned_design_mask
            ),
            Ok(initial.learned_design_mask)
        );
        assert_eq!(after.pending_extraction_shards, 0);
        if outcome == ExtractionOutcomeKind::ExtractedSafe {
            assert_eq!(after.banked_shards, 525);
            assert_eq!(after.forfeited_shards, 30);
        } else {
            assert_eq!(after.banked_shards, 400);
            assert_eq!(after.forfeited_shards, 155);
        }
    }

    assert_eq!(
        verify_learned_design_permanence_pure(0b1011, 0b1001),
        Err(IntaglioScoringError::LearnedDesignLossBlocked { lost_bits: 0b0010 })
    );

    let before = BTreeSet::from([10_u64, 20_u64]);
    let shrinking = BTreeSet::from([10_u64, 30_u64]);
    assert_eq!(
        merge_learned_designs_append_only(&before, &shrinking),
        Err(IntaglioScoringError::LearnedDesignIdDeletionBlocked { design_id: 20 })
    );
    let growing = BTreeSet::from([10_u64, 20_u64, 30_u64]);
    assert_eq!(
        merge_learned_designs_append_only(&before, &growing),
        Ok(growing)
    );
}
