//! G147.17 E2E tests for `ef-gemology-catalog`: monotonic GemCAD/intaglio
//! upgrade scoring, strict input bounds, and learned-design permanence across
//! all extraction outcomes.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_gemology_catalog::{
    ExtractionDesignState, ExtractionOutcomeKind, IntaglioScoringError, IntaglioUpgradeInput,
    MAX_CARD_UPGRADE_POWER_BONUS, MAX_LIGHT_RETURN_BPS, MAX_REVERSE_INTAGLIO_RELIEF_UM,
    QualityTier, ReliefCarvingFace, merge_learned_designs_append_only, score_intaglio_upgrade,
    settle_extraction_preserving_designs_pure, verify_learned_design_permanence_pure,
};

#[test]
fn intaglio_upgrade_scoring_is_monotonic_and_strictly_bounded() {
    let low = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 4_000,
        reverse_intaglio_depth_um: 500,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Standard,
    })
    .expect("low score");
    let mid = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 7_500,
        reverse_intaglio_depth_um: 1_500,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Masterwork,
    })
    .expect("mid score");
    let high = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: MAX_LIGHT_RETURN_BPS,
        reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Heirloom,
    })
    .expect("high score");

    assert!(low.combined_score_bps <= mid.combined_score_bps);
    assert!(mid.combined_score_bps <= high.combined_score_bps);
    assert!(low.card_power_bonus <= mid.card_power_bonus);
    assert!(mid.card_power_bonus <= high.card_power_bonus);
    assert!(high.card_power_bonus <= MAX_CARD_UPGRADE_POWER_BONUS);

    // Table-surface carving weights light return higher than pavilion reverse.
    let table = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 9_000,
        reverse_intaglio_depth_um: 500,
        face: ReliefCarvingFace::TableSurface,
        tier: QualityTier::Fine,
    })
    .expect("table score");
    let reverse = score_intaglio_upgrade(IntaglioUpgradeInput {
        light_return_bps: 9_000,
        reverse_intaglio_depth_um: 500,
        face: ReliefCarvingFace::PavilionReverse,
        tier: QualityTier::Fine,
    })
    .expect("reverse score");
    assert!(table.combined_score_bps > reverse.combined_score_bps);

    assert!(matches!(
        score_intaglio_upgrade(IntaglioUpgradeInput {
            light_return_bps: MAX_LIGHT_RETURN_BPS + 1,
            reverse_intaglio_depth_um: 100,
            face: ReliefCarvingFace::PavilionReverse,
            tier: QualityTier::Standard,
        }),
        Err(IntaglioScoringError::LightReturnOutOfRange { .. })
    ));
    assert!(matches!(
        score_intaglio_upgrade(IntaglioUpgradeInput {
            light_return_bps: 5_000,
            reverse_intaglio_depth_um: MAX_REVERSE_INTAGLIO_RELIEF_UM + 1,
            face: ReliefCarvingFace::PavilionReverse,
            tier: QualityTier::Standard,
        }),
        Err(IntaglioScoringError::ReliefDepthOutOfRange { .. })
    ));
}

#[test]
fn learned_designs_never_drop_on_extraction_failure_or_loss() {
    let initial = ExtractionDesignState {
        learned_design_mask: 0b1011_0101,
        banked_shards: 250,
        pending_extraction_shards: 80,
        forfeited_shards: 0,
    };

    let safe =
        settle_extraction_preserving_designs_pure(initial, ExtractionOutcomeKind::ExtractedSafe);
    assert_eq!(safe.learned_design_mask, initial.learned_design_mask);
    assert_eq!(safe.banked_shards, 330);
    assert_eq!(safe.pending_extraction_shards, 0);
    assert_eq!(safe.forfeited_shards, 0);

    for failure in [
        ExtractionOutcomeKind::EliminatedInRaid,
        ExtractionOutcomeKind::BetrayedInRaid,
        ExtractionOutcomeKind::AbortedDisconnect,
    ] {
        let settled = settle_extraction_preserving_designs_pure(initial, failure);
        assert_eq!(settled.learned_design_mask, initial.learned_design_mask);
        assert_eq!(settled.banked_shards, initial.banked_shards);
        assert_eq!(settled.pending_extraction_shards, 0);
        assert_eq!(settled.forfeited_shards, 80);
    }

    assert!(verify_learned_design_permanence_pure(0b1101, 0b1111).is_ok());
    assert!(matches!(
        verify_learned_design_permanence_pure(0b1101, 0b1001),
        Err(IntaglioScoringError::LearnedDesignLossBlocked { .. })
    ));

    let before: BTreeSet<u64> = [10, 20, 30].into_iter().collect();
    let dropped: BTreeSet<u64> = [10, 30].into_iter().collect();
    let grown: BTreeSet<u64> = [10, 20, 30, 40].into_iter().collect();
    assert!(matches!(
        merge_learned_designs_append_only(&before, &dropped),
        Err(IntaglioScoringError::LearnedDesignIdDeletionBlocked { design_id: 20 })
    ));
    assert_eq!(
        merge_learned_designs_append_only(&before, &grown).expect("append only"),
        grown
    );
}
