//! E2E audit tests for `ef-gemology-catalog`: optical/reverse-intaglio scoring
//! invariants and unconditional append-only learned design permanence across raid wipes.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, IntaglioScoringError, IntaglioUpgradeInput,
    MAX_CARD_UPGRADE_POWER_BONUS, MAX_COMBINED_SCORE_BPS, MAX_REVERSE_INTAGLIO_RELIEF_UM,
    QualityTier, ReliefCarvingFace, merge_learned_designs_append_only, score_intaglio_upgrade,
    settle_extraction_preserving_designs_pure, verify_learned_design_permanence_pure,
};

#[test]
fn intaglio_upgrade_scoring_respects_bounds_and_reverse_relief_bonus() {
    let table_score = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 8_500,
        reverse_intaglio_depth_um: 1_500,
        face: ReliefCarvingFace::TableSurface,
        tier: QualityTier::Masterwork,
    })
    .expect("table score");

    let reverse_score = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 8_500,
        reverse_intaglio_depth_um: 1_500,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Masterwork,
    })
    .expect("reverse score");

    assert!(table_score.combined_score_bps <= MAX_COMBINED_SCORE_BPS);
    assert!(reverse_score.combined_score_bps <= MAX_COMBINED_SCORE_BPS);
    assert!(table_score.card_power_bonus <= MAX_CARD_UPGRADE_POWER_BONUS);
    assert!(reverse_score.card_power_bonus <= MAX_CARD_UPGRADE_POWER_BONUS);

    let over_depth = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 8_000,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM + 1,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Fine,
    });
    assert!(over_depth.is_err());
}

#[test]
fn extraction_losses_never_erase_learned_designs_or_banked_shards() {
    let initial = ExtractionDesignState {
        learned_design_mask: 0b1011,
        banked_shards: 500,
        pending_extraction_shards: 120,
        forfeited_shards: 0,
    };

    for loss in [
        ExtractionOutcomeKind::EliminatedInRaid,
        ExtractionOutcomeKind::BetrayedInRaid,
        ExtractionOutcomeKind::AbortedDisconnect,
    ] {
        let after = settle_extraction_preserving_designs_pure(initial, loss);
        assert_eq!(after.learned_design_mask, 0b1011);
        assert_eq!(after.banked_shards, 500);
        assert_eq!(after.pending_extraction_shards, 0);
        assert_eq!(after.forfeited_shards, 120);
        assert_eq!(
            verify_learned_design_permanence_pure(
                initial.learned_design_mask,
                after.learned_design_mask,
            ),
            Ok(0b1011)
        );
    }

    let safe =
        settle_extraction_preserving_designs_pure(initial, ExtractionOutcomeKind::ExtractedSafe);
    assert_eq!(safe.learned_design_mask, 0b1011);
    assert_eq!(safe.banked_shards, 620);
    assert_eq!(safe.pending_extraction_shards, 0);

    // Attempting to clear a learned design bit or delete an ID MUST fail closed.
    assert_eq!(
        verify_learned_design_permanence_pure(0b1011, 0b0011),
        Err(IntaglioScoringError::LearnedDesignLossBlocked { lost_bits: 0b1000 })
    );
    let before_ids: BTreeSet<u64> = [1, 2, 7].into_iter().collect();
    let bad_after: BTreeSet<u64> = [1, 7].into_iter().collect();
    assert_eq!(
        merge_learned_designs_append_only(&before_ids, &bad_after),
        Err(IntaglioScoringError::LearnedDesignIdDeletionBlocked { design_id: 2 })
    );
}
