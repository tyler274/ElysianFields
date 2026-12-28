//! Integration tests for pip-to-source ratio bounds, Commander mana-curve gap
//! scoring, and lapidary gem-upgrade priority ranking.

use ef_deck_upgrade_advisor::{
    ADVISOR_BPS_SCALE, CURVE_BUCKET_COUNT, ColorPipDemand, DEFAULT_COMMANDER_CURVE_TARGETS,
    GemCutTier, GemUpgradeCandidate, IntaglioVariant, audit_pip_to_source_ratios,
    curve_bucket_index_pure, evaluate_mana_curve_gaps, gem_upgrade_priority_bps_pure,
    pip_to_source_ratio_bps_pure, rank_gem_upgrade_priorities, score_curve_health_bps_pure,
};

#[test]
fn pip_to_source_ratio_handles_zero_floors_and_caps() {
    assert_eq!(pip_to_source_ratio_bps_pure(0, 0), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(0, 5), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 0), 0);
    assert_eq!(pip_to_source_ratio_bps_pure(20, 5), 2_500);
    assert_eq!(pip_to_source_ratio_bps_pure(12, 12), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(8, 20), ADVISOR_BPS_SCALE);

    let report = audit_pip_to_source_ratios(&[
        ColorPipDemand {
            color: 'W',
            pip_count: 10,
            source_count: 10,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 20,
            source_count: 4,
        },
        ColorPipDemand {
            color: 'B',
            pip_count: 5,
            source_count: 0,
        },
    ]);
    assert!(!report[0].needs_source_fix);
    assert!(report[1].needs_source_fix);
    assert_eq!(report[1].ratio_bps, 2_000);
    assert!(report[2].needs_source_fix);
    assert_eq!(report[2].ratio_bps, 0);
}

#[test]
fn mana_curve_gaps_and_buckets_are_deterministic_and_bounded() {
    assert_eq!(curve_bucket_index_pure(0), 0);
    assert_eq!(curve_bucket_index_pure(6), 6);
    assert_eq!(curve_bucket_index_pure(7), 7);
    assert_eq!(curve_bucket_index_pure(99), 7);
    assert_eq!(CURVE_BUCKET_COUNT, 8);

    // Build exact target curve first -> 10_000 bps health, 0 deficit.
    let mut exact = Vec::new();
    for (mv, &count) in DEFAULT_COMMANDER_CURVE_TARGETS.iter().enumerate() {
        for _ in 0..count {
            exact.push(mv as u32);
        }
    }
    let perfect = evaluate_mana_curve_gaps(&exact, DEFAULT_COMMANDER_CURVE_TARGETS);
    assert_eq!(perfect.curve_health_bps, ADVISOR_BPS_SCALE);
    assert_eq!(perfect.total_deficit, 0);
    assert!(perfect.within_deck_cap);

    // Missing early curve slots lowers health deterministically.
    let top_heavy = vec![5, 6, 7, 8, 9, 10];
    let r1 = evaluate_mana_curve_gaps(&top_heavy, DEFAULT_COMMANDER_CURVE_TARGETS);
    let r2 = evaluate_mana_curve_gaps(&top_heavy, DEFAULT_COMMANDER_CURVE_TARGETS);
    assert_eq!(r1.digest, r2.digest);
    assert!(r1.total_deficit > 0);
    assert!(r1.curve_health_bps < ADVISOR_BPS_SCALE);
    assert_eq!(r1.buckets[7].actual_count, 4);

    // Zero target edge case returns 10_000 bps safely.
    assert_eq!(
        score_curve_health_bps_pure(&[0; CURVE_BUCKET_COUNT], &[0; CURVE_BUCKET_COUNT]),
        ADVISOR_BPS_SCALE
    );
}

#[test]
fn gem_upgrade_priority_ranks_commander_and_omits_maxed_slots() {
    assert_eq!(
        gem_upgrade_priority_bps_pure(
            GemCutTier::PeakOptical,
            IntaglioVariant::EssexCrystal,
            true,
            10_000,
        ),
        0
    );

    let candidates = vec![
        GemUpgradeCandidate {
            slot_id: "slot-03".to_owned(),
            card_name: "Utility Rock".to_owned(),
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            is_commander: false,
            deck_role_weight_bps: 4_000,
        },
        GemUpgradeCandidate {
            slot_id: "slot-01".to_owned(),
            card_name: "Maxed Signet".to_owned(),
            cut_tier: GemCutTier::PeakOptical,
            intaglio: IntaglioVariant::EssexCrystal,
            is_commander: false,
            deck_role_weight_bps: 10_000,
        },
        GemUpgradeCandidate {
            slot_id: "cmdr".to_owned(),
            card_name: "Deck Commander".to_owned(),
            cut_tier: GemCutTier::Rough,
            intaglio: IntaglioVariant::None,
            is_commander: true,
            deck_role_weight_bps: 9_000,
        },
        GemUpgradeCandidate {
            slot_id: "slot-02".to_owned(),
            card_name: "Ramp Staple".to_owned(),
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            is_commander: false,
            deck_role_weight_bps: 4_000,
        },
    ];

    let ranked = rank_gem_upgrade_priorities(&candidates);
    assert_eq!(ranked.len(), 3);
    assert_eq!(ranked[0].slot_id, "cmdr");
    assert!(ranked[0].priority_bps <= ADVISOR_BPS_SCALE);
    assert!(ranked[0].priority_bps > ranked[1].priority_bps);
    // Deterministic slot_id tie-break for identical priority scores.
    assert_eq!(ranked[1].priority_bps, ranked[2].priority_bps);
    assert_eq!(ranked[1].slot_id, "slot-02");
    assert_eq!(ranked[2].slot_id, "slot-03");
}
