#![forbid(unsafe_code)]

use ef_deck_upgrade_advisor::{
    ADVISOR_BPS_SCALE, CURVE_BUCKET_COUNT, CardSlotAsset, ColorPipDemand,
    DEFAULT_COMMANDER_CURVE_TARGETS, DeckUpgradeAdvisor, GemCutTier, GemUpgradeCandidate,
    IntaglioVariant, ProtectionClass, RISK_FLAG_ANTE_ENABLED, RISK_FLAG_WAGERED,
    advise_lapidary_and_ante, assess_slot_ante_risk, bucket_mana_values, curve_bucket_index_pure,
    curve_gap_deficit_pure, evaluate_mana_curve_gaps, learned_design_loss_risk_bps,
    pip_to_source_ratio_bps_pure, rank_gem_upgrade_priorities, score_curve_health_bps_pure,
    showcase_deck_upgrade_advisor, showcase_deck_upgrade_advisor_json,
    starter_backup_loss_risk_bps,
};

#[test]
fn g143_curve_buckets_and_pip_to_source_ratio_bounds() {
    assert_eq!(pip_to_source_ratio_bps_pure(0, 0), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 0), 0);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 5), 5_000);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 25), ADVISOR_BPS_SCALE);

    assert_eq!(curve_bucket_index_pure(0), 0);
    assert_eq!(curve_bucket_index_pure(6), 6);
    assert_eq!(curve_bucket_index_pure(7), CURVE_BUCKET_COUNT - 1);
    assert_eq!(curve_bucket_index_pure(u32::MAX), CURVE_BUCKET_COUNT - 1);
    assert_eq!(curve_gap_deficit_pure(10, 6), 0);
    assert_eq!(curve_gap_deficit_pure(4, 9), 5);

    let counts = bucket_mana_values(&[0, 1, 2, 2, 7, 12]);
    assert_eq!(counts, [1, 1, 2, 0, 0, 0, 0, 2]);
    assert_eq!(
        score_curve_health_bps_pure(&counts, &[0; CURVE_BUCKET_COUNT]),
        ADVISOR_BPS_SCALE
    );
    assert_eq!(
        score_curve_health_bps_pure(
            &DEFAULT_COMMANDER_CURVE_TARGETS,
            &DEFAULT_COMMANDER_CURVE_TARGETS
        ),
        ADVISOR_BPS_SCALE
    );

    let report_a = evaluate_mana_curve_gaps(&[1, 2, 2, 3, 4, 8], DEFAULT_COMMANDER_CURVE_TARGETS);
    let report_b = evaluate_mana_curve_gaps(&[1, 2, 2, 3, 4, 8], DEFAULT_COMMANDER_CURVE_TARGETS);
    assert_eq!(report_a.digest, report_b.digest);
    assert!(report_a.within_deck_cap);
    assert!(report_a.curve_health_bps <= ADVISOR_BPS_SCALE);
    assert_eq!(report_a.total_cards_counted, 6);
}

#[test]
fn g143_rank_gem_upgrade_priorities_deterministic_ordering() {
    let candidates = vec![
        GemUpgradeCandidate {
            slot_id: "slot-maxed".to_owned(),
            card_name: "Already Peak".to_owned(),
            cut_tier: GemCutTier::PeakOptical,
            intaglio: IntaglioVariant::EssexCrystal,
            is_commander: true,
            deck_role_weight_bps: 10_000,
        },
        GemUpgradeCandidate {
            slot_id: "slot-z".to_owned(),
            card_name: "Tie Z".to_owned(),
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            is_commander: false,
            deck_role_weight_bps: 5_000,
        },
        GemUpgradeCandidate {
            slot_id: "slot-a".to_owned(),
            card_name: "Tie A".to_owned(),
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            is_commander: false,
            deck_role_weight_bps: 5_000,
        },
        GemUpgradeCandidate {
            slot_id: "commander".to_owned(),
            card_name: "Top Commander".to_owned(),
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            is_commander: true,
            deck_role_weight_bps: 8_000,
        },
    ];

    let ranked_a = rank_gem_upgrade_priorities(&candidates);
    let mut reversed = candidates;
    reversed.reverse();
    let ranked_b = rank_gem_upgrade_priorities(&reversed);

    assert_eq!(ranked_a, ranked_b);
    // Maxed slot must be omitted.
    assert_eq!(ranked_a.len(), 3);
    assert!(ranked_a.iter().all(|r| r.slot_id != "slot-maxed"));
    assert_eq!(ranked_a[0].slot_id, "commander");
    // Equal priority slots break ties deterministically by slot_id ascending.
    assert_eq!(ranked_a[1].slot_id, "slot-a");
    assert_eq!(ranked_a[2].slot_id, "slot-z");
    assert!(ranked_a.iter().all(|r| r.priority_bps <= ADVISOR_BPS_SCALE));
}

#[test]
fn g143_unloseable_starter_and_learned_design_zero_risk() {
    let flags = RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED;
    assert_eq!(
        starter_backup_loss_risk_bps(u16::MAX, flags),
        (0, false, true)
    );
    assert_eq!(
        learned_design_loss_risk_bps(u16::MAX, flags),
        (0, false, true)
    );

    let slots = vec![
        CardSlotAsset {
            slot_id: "starter-01".to_owned(),
            card_name: "Starter Backup Sol Ring".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::StarterBackup,
            value_shards: 500,
        },
        CardSlotAsset {
            slot_id: "design-01".to_owned(),
            card_name: "Master Pavilion Facet".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Ideal,
            intaglio: IntaglioVariant::ReversePavilion,
            protection: ProtectionClass::LearnedGemDesign,
            value_shards: 900,
        },
        CardSlotAsset {
            slot_id: "raw-01".to_owned(),
            card_name: "Raw Stellar Shard".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::ConsumableRawMaterial,
            value_shards: 200,
        },
        CardSlotAsset {
            slot_id: "tradable-01".to_owned(),
            card_name: "Tradable Fetch Land".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Rough,
            intaglio: IntaglioVariant::FrontTable,
            protection: ProtectionClass::TradableCardCopy,
            value_shards: 400,
        },
    ];

    for slot in &slots[..2] {
        let risk = assess_slot_ante_risk(slot, u16::MAX, flags);
        assert_eq!(risk.loss_risk_bps, 0);
        assert_eq!(risk.expected_shard_exposure, 0);
        assert!(!risk.at_risk);
        assert!(risk.retained_on_loss);
        assert!(risk.badge.is_ascii());
    }

    let tradable_safe = assess_slot_ante_risk(&slots[3], 8_000, 0);
    assert_eq!(tradable_safe.loss_risk_bps, 0);
    assert!(tradable_safe.retained_on_loss);

    let report = advise_lapidary_and_ante(
        &slots,
        &[
            ColorPipDemand {
                color: 'U',
                pip_count: 20,
                source_count: 8,
            },
            ColorPipDemand {
                color: 'B',
                pip_count: 10,
                source_count: 12,
            },
        ],
        100,
        8_000,
        flags,
    );
    assert_eq!(report.ante_risk.protected_count, 2);
    assert_eq!(report.ante_risk.at_risk_count, 2);
    assert!(report.ante_risk.total_exposure_shards > 0);
    assert!(report.mana_fixing.balance_score_bps <= ADVISOR_BPS_SCALE);
}

#[test]
fn g143_advisor_diff_and_showcase_determinism() {
    let advisor = DeckUpgradeAdvisor::default_commander();
    let old_raw = "Commander\n1 Yorion, Sky Nomad\n\nDeck\n1 Sol Ring\n10 Plains\n8 Island\n";
    let new_raw =
        "Commander\n1 Yorion, Sky Nomad\n\nDeck\n1 Sol Ring\n1 Arcane Signet\n9 Plains\n8 Island\n";
    let diff = advisor
        .diff_raw_decklists(old_raw, new_raw, None)
        .expect("diff parses");
    assert_eq!(diff.added.len(), 1);
    assert!(diff.digest != 0);

    let s1 = showcase_deck_upgrade_advisor();
    let s2 = showcase_deck_upgrade_advisor();
    assert_eq!(s1, s2);
    let j1 = showcase_deck_upgrade_advisor_json();
    let j2 = showcase_deck_upgrade_advisor_json();
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.is_empty());
}
