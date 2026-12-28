//! Integration QA tests for `ef-deck-upgrade-advisor` covering upgrade
//! ranking, mana curve and shard-budget affordability filters, pip-to-source
//! fixing, Ante protection invariants, and deterministic advisor digests.

#![forbid(unsafe_code)]

use ef_deck_upgrade_advisor::{
    ADVISOR_BPS_SCALE, CURVE_BUCKET_COUNT, CardSlotAsset, ColorPipDemand,
    DEFAULT_COMMANDER_CURVE_TARGETS, DeckUpgradeAdvisor, GemCutTier, GemUpgradeCandidate,
    IntaglioVariant, LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT,
    MANA_CURVE_GEM_BOUNDS_KANI_HARNESS_COUNT, ProtectionClass, RISK_FLAG_ANTE_ENABLED,
    RISK_FLAG_WAGERED, UpgradeAdvisorShowcase, advise_lapidary_and_ante, assess_slot_ante_risk,
    audit_pip_to_source_ratios, bucket_mana_values, curve_gap_deficit_pure,
    evaluate_mana_base_fixing, evaluate_mana_curve_gaps, fnv1a_64_bytes,
    gem_upgrade_priority_bps_pure, pip_to_source_ratio_bps_pure, rank_gem_upgrade_priorities,
    recommend_lapidary_upgrades, showcase_deck_upgrade_advisor, showcase_deck_upgrade_advisor_json,
};

#[test]
fn upgrade_ranking_curve_gaps_and_budget_affordability_hold() {
    const {
        assert!(MANA_CURVE_GEM_BOUNDS_KANI_HARNESS_COUNT == 2);
        assert!(LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT == 2);
        assert!(CURVE_BUCKET_COUNT == 8);
    }

    let mvs = [0u32, 1, 2, 2, 3, 5, 7, u32::MAX];
    let buckets = bucket_mana_values(&mvs);
    let total: u16 = buckets.iter().sum();
    assert_eq!(total as usize, mvs.len());
    assert_eq!(buckets[7], 2);

    assert_eq!(curve_gap_deficit_pure(10, 6), 0);
    assert_eq!(curve_gap_deficit_pure(3, 8), 5);
    let report = evaluate_mana_curve_gaps(&mvs, DEFAULT_COMMANDER_CURVE_TARGETS);
    assert!(report.curve_health_bps <= ADVISOR_BPS_SCALE);
    assert!(report.within_deck_cap);

    let candidates = [
        GemUpgradeCandidate {
            slot_id: "s-max".to_owned(),
            card_name: "Maxed".to_owned(),
            cut_tier: GemCutTier::PeakOptical,
            intaglio: IntaglioVariant::EssexCrystal,
            is_commander: false,
            deck_role_weight_bps: 10_000,
        },
        GemUpgradeCandidate {
            slot_id: "s-low".to_owned(),
            card_name: "Low".to_owned(),
            cut_tier: GemCutTier::Ideal,
            intaglio: IntaglioVariant::FrontTable,
            is_commander: false,
            deck_role_weight_bps: 2_000,
        },
        GemUpgradeCandidate {
            slot_id: "s-cmd".to_owned(),
            card_name: "Commander".to_owned(),
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            is_commander: true,
            deck_role_weight_bps: 10_000,
        },
    ];
    let ranked = rank_gem_upgrade_priorities(&candidates);
    assert_eq!(ranked.len(), 2);
    assert!(ranked[0].priority_bps >= ranked[1].priority_bps);
    assert!(ranked[0].priority_bps <= ADVISOR_BPS_SCALE);
    assert_eq!(
        ranked[0].priority_bps,
        gem_upgrade_priority_bps_pure(GemCutTier::Unsocketed, IntaglioVariant::None, true, 10_000)
    );

    let slots = [
        CardSlotAsset {
            slot_id: "slot-a".to_owned(),
            card_name: "Commander".to_owned(),
            is_commander: true,
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::StarterBackup,
            value_shards: 0,
        },
        CardSlotAsset {
            slot_id: "slot-b".to_owned(),
            card_name: "Artifact".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Rough,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::TradableCardCopy,
            value_shards: 200,
        },
    ];
    for budget in [0u32, 40, 1_000] {
        for rec in recommend_lapidary_upgrades(&slots, budget) {
            assert_eq!(rec.affordable_now, rec.estimated_shard_cost <= budget);
        }
    }
}

#[test]
fn pip_source_ratio_fixing_and_ante_protection_invariants() {
    let demands = [
        ColorPipDemand {
            color: 'W',
            pip_count: 14,
            source_count: 14,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 20,
            source_count: 5,
        },
        ColorPipDemand {
            color: 'G',
            pip_count: 0,
            source_count: 8,
        },
    ];
    let ratios = audit_pip_to_source_ratios(&demands);
    assert_eq!(ratios.len(), 3);
    for (r, d) in ratios.iter().zip(demands.iter()) {
        assert_eq!(
            r.ratio_bps,
            pip_to_source_ratio_bps_pure(d.pip_count, d.source_count)
        );
        assert!(r.ratio_bps <= ADVISOR_BPS_SCALE);
    }
    let fixing = evaluate_mana_base_fixing(&demands);
    assert!(fixing.balance_score_bps <= ADVISOR_BPS_SCALE);

    let slots = [
        CardSlotAsset {
            slot_id: "st".to_owned(),
            card_name: "Starter".to_owned(),
            is_commander: true,
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            protection: ProtectionClass::StarterBackup,
            value_shards: 100,
        },
        CardSlotAsset {
            slot_id: "ld".to_owned(),
            card_name: "Learned Design".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::PeakOptical,
            intaglio: IntaglioVariant::EssexCrystal,
            protection: ProtectionClass::LearnedGemDesign,
            value_shards: 500,
        },
        CardSlotAsset {
            slot_id: "tr".to_owned(),
            card_name: "Tradable".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Rough,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::TradableCardCopy,
            value_shards: 250,
        },
    ];
    let flags = RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED;
    assert_eq!(
        assess_slot_ante_risk(&slots[0], 10_000, flags).loss_risk_bps,
        0
    );
    assert_eq!(
        assess_slot_ante_risk(&slots[1], 10_000, flags).loss_risk_bps,
        0
    );
    assert!(assess_slot_ante_risk(&slots[2], 5_000, flags).at_risk);

    let a = advise_lapidary_and_ante(&slots, &demands, 100, 5_000, flags);
    let b = advise_lapidary_and_ante(&slots, &demands, 100, 5_000, flags);
    assert_eq!(a, b);
    assert_eq!(
        a.ante_risk.protected_count + a.ante_risk.at_risk_count,
        slots.len()
    );
}

#[test]
fn advisor_showcase_diff_and_digest_determinism() {
    assert_eq!(fnv1a_64_bytes(b"advisor-qa"), fnv1a_64_bytes(b"advisor-qa"));
    assert_ne!(fnv1a_64_bytes(b"advisor-qa"), fnv1a_64_bytes(b"advisor-qb"));

    let advisor = DeckUpgradeAdvisor::default_commander();
    let old_raw = "Commander\n1 Sol Ring\n1 Arcane Signet\n35 Island\n";
    let new_raw = "Commander\n1 Sol Ring\n1 Command Tower\n35 Island\n";
    let d1 = advisor
        .diff_raw_decklists(old_raw, new_raw, None)
        .expect("diff A");
    let d2 = advisor
        .diff_raw_decklists(old_raw, new_raw, None)
        .expect("diff B");
    assert_eq!(d1.digest, d2.digest);

    let s1 = showcase_deck_upgrade_advisor();
    let s2 = showcase_deck_upgrade_advisor();
    assert_eq!(s1, s2);
    let json = showcase_deck_upgrade_advisor_json();
    assert!(json.is_ascii());
    let decoded: UpgradeAdvisorShowcase =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, s1);
}
