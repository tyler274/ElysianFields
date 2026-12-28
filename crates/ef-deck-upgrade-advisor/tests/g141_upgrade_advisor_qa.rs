#![forbid(unsafe_code)]

use ef_deck_upgrade_advisor::{
    ADVISOR_BPS_SCALE, AdvisorError, CURVE_BUCKET_COUNT, CardSlotAsset, ColorPipDemand,
    DEFAULT_COMMANDER_CURVE_TARGETS, DeckUpgradeAdvisor, FixingStatus, GemCutTier,
    GemUpgradeCandidate, IntaglioVariant, MAX_CURVE_CARD_COUNT, ProtectionClass,
    RISK_FLAG_ANTE_ENABLED, RISK_FLAG_WAGERED, advise_lapidary_and_ante, assess_slot_ante_risk,
    audit_pip_to_source_ratios, curve_bucket_index_pure, curve_gap_deficit_pure,
    evaluate_mana_base_fixing, evaluate_mana_curve_gaps, gem_upgrade_priority_bps_pure,
    learned_design_loss_risk_bps, pip_to_source_ratio_bps_pure, rank_gem_upgrade_priorities,
    score_curve_health_bps_pure, showcase_deck_upgrade_advisor, showcase_deck_upgrade_advisor_json,
    starter_backup_loss_risk_bps,
};
use ef_decklist_import::{DecklistFormat, import_decklist};

const AZORIUS_DECK: &str = "\
Commander
1 Yorion, Sky Nomad

Deck
1 Sol Ring
1 Swords to Plowshares
1 Path to Exile
1 Command Tower
12 Plains
8 Island
";

const ATRAXA_SKEWED_DECK: &str = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Command Tower
1 Counterspell
1 Brainstorm
1 Ponder
1 Mystical Tutor
1 Rhystic Study
1 Mystic Remora
1 Cultivate
14 Plains
";

#[test]
fn upgrade_recommendations_are_ci_legal_and_mana_audit_handles_rainbow_and_missing_colors() {
    let advisor = DeckUpgradeAdvisor::default_commander();
    let azorius =
        import_decklist(AZORIUS_DECK, Some(DecklistFormat::MtgaText)).expect("azorius deck parses");

    let advice = advisor.advise(&azorius);
    assert!(!advice.ratio_audit.recommendations.is_empty());
    assert_eq!(advice.ratio_audit.color_identity, "WU");

    for rec in &advice.ratio_audit.recommendations {
        assert!(
            rec.color_identity
                .chars()
                .all(|ch| matches!(ch, 'W' | 'U' | 'C')),
            "recommendation '{}' ({}) violates Azorius CI",
            rec.card_name,
            rec.color_identity
        );
    }

    // Skewed 4-color deck with only Plains + Command Tower:
    // - Command Tower (rainbow) must NOT report out-of-CI colors like R.
    // - Missing U/B/G dedicated sources should surface missing_color_source or skew findings.
    let skewed = import_decklist(ATRAXA_SKEWED_DECK, Some(DecklistFormat::MtgaText))
        .expect("skewed Atraxa deck parses");
    let mana_report = advisor.audit_mana_base(&skewed);
    assert!(!mana_report.findings.is_empty());
    let has_missing_or_skew = mana_report
        .findings
        .iter()
        .any(|f| f.code == "missing_color_source" || f.code.starts_with("mana_skew_"));
    assert!(
        has_missing_or_skew,
        "expected missing_color_source or mana_skew_* finding"
    );
    // Ensure rainbow producer filtering never leaks Red into a WUBG Atraxa deck.
    assert!(
        !mana_report.color_identity.contains('R'),
        "Atraxa CI must not contain R, got {}",
        mana_report.color_identity
    );
}

#[test]
fn mana_curve_pip_ratio_and_gem_upgrade_bounds_hold_at_extremes() {
    // Pip-to-source zero & overflow edges.
    assert_eq!(pip_to_source_ratio_bps_pure(0, 0), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(0, u32::MAX), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 0), 0);
    assert_eq!(pip_to_source_ratio_bps_pure(u32::MAX, 0), 0);
    assert_eq!(
        pip_to_source_ratio_bps_pure(u32::MAX, u32::MAX),
        ADVISOR_BPS_SCALE
    );
    assert_eq!(pip_to_source_ratio_bps_pure(20, 10), 5_000);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 20), ADVISOR_BPS_SCALE);

    // Curve bucket clamping for 0..=7+ and u32::MAX.
    for mv in 0u32..7 {
        assert_eq!(curve_bucket_index_pure(mv), mv as usize);
    }
    assert_eq!(curve_bucket_index_pure(7), CURVE_BUCKET_COUNT - 1);
    assert_eq!(curve_bucket_index_pure(999), CURVE_BUCKET_COUNT - 1);
    assert_eq!(curve_bucket_index_pure(u32::MAX), CURVE_BUCKET_COUNT - 1);

    assert_eq!(curve_gap_deficit_pure(10, 4), 0);
    assert_eq!(curve_gap_deficit_pure(4, 10), 6);
    assert_eq!(curve_gap_deficit_pure(0, u16::MAX), u16::MAX);

    // Health score edges: zero target -> 10_000, maxed actual -> 10_000, empty actual -> 0.
    assert_eq!(
        score_curve_health_bps_pure(&[0; CURVE_BUCKET_COUNT], &[0; CURVE_BUCKET_COUNT]),
        ADVISOR_BPS_SCALE
    );
    assert_eq!(
        score_curve_health_bps_pure(
            &[u16::MAX; CURVE_BUCKET_COUNT],
            &[u16::MAX; CURVE_BUCKET_COUNT]
        ),
        ADVISOR_BPS_SCALE
    );
    assert_eq!(
        score_curve_health_bps_pure(&[0; CURVE_BUCKET_COUNT], &DEFAULT_COMMANDER_CURVE_TARGETS),
        0
    );

    let mvs = [0u32, 1, 1, 2, 2, 2, 3, 4, 7, 12];
    let gap_a = evaluate_mana_curve_gaps(&mvs, DEFAULT_COMMANDER_CURVE_TARGETS);
    let gap_b = evaluate_mana_curve_gaps(&mvs, DEFAULT_COMMANDER_CURVE_TARGETS);
    assert_eq!(gap_a, gap_b);
    assert!(gap_a.within_deck_cap);
    assert_eq!(gap_a.total_cards_counted, 10);
    assert!(gap_a.curve_health_bps <= ADVISOR_BPS_SCALE);
    assert_eq!(gap_a.buckets[7].actual_count, 2); // 7 and 12 collapse into 7+ bucket

    let over_cap: Vec<u32> = vec![2; usize::from(MAX_CURVE_CARD_COUNT) + 1];
    let over_report = evaluate_mana_curve_gaps(&over_cap, DEFAULT_COMMANDER_CURVE_TARGETS);
    assert!(!over_report.within_deck_cap);

    // Pip-to-source audit helper flags low-coverage colors cleanly.
    let pip_entries = audit_pip_to_source_ratios(&[
        ColorPipDemand {
            color: 'W',
            pip_count: 20,
            source_count: 5,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 0,
            source_count: 0,
        },
    ]);
    assert_eq!(pip_entries[0].ratio_bps, 2_500);
    assert!(pip_entries[0].needs_source_fix);
    assert_eq!(pip_entries[1].ratio_bps, ADVISOR_BPS_SCALE);
    assert!(!pip_entries[1].needs_source_fix);

    // Exhaustive cut x intaglio x role bounds; maxed slot always scores 0 and is omitted.
    let cuts = [
        GemCutTier::Unsocketed,
        GemCutTier::Rough,
        GemCutTier::Standard,
        GemCutTier::Ideal,
        GemCutTier::PeakOptical,
    ];
    let intaglios = [
        IntaglioVariant::None,
        IntaglioVariant::FrontTable,
        IntaglioVariant::ReversePavilion,
        IntaglioVariant::EssexCrystal,
    ];
    for cut in cuts {
        for intaglio in intaglios {
            for is_cmd in [false, true] {
                for role in [0u16, 5_000, ADVISOR_BPS_SCALE, u16::MAX] {
                    let score = gem_upgrade_priority_bps_pure(cut, intaglio, is_cmd, role);
                    assert!(score <= ADVISOR_BPS_SCALE);
                    if cut == GemCutTier::PeakOptical && intaglio == IntaglioVariant::EssexCrystal {
                        assert_eq!(score, 0);
                    }
                }
            }
        }
    }

    let ranked = rank_gem_upgrade_priorities(&[
        GemUpgradeCandidate {
            slot_id: "maxed".to_owned(),
            card_name: "Sol Ring".to_owned(),
            cut_tier: GemCutTier::PeakOptical,
            intaglio: IntaglioVariant::EssexCrystal,
            is_commander: false,
            deck_role_weight_bps: ADVISOR_BPS_SCALE,
        },
        GemUpgradeCandidate {
            slot_id: "cmd".to_owned(),
            card_name: "Giada, Font of Hope".to_owned(),
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            is_commander: true,
            deck_role_weight_bps: 8_000,
        },
        GemUpgradeCandidate {
            slot_id: "mid".to_owned(),
            card_name: "Swords to Plowshares".to_owned(),
            cut_tier: GemCutTier::Ideal,
            intaglio: IntaglioVariant::FrontTable,
            is_commander: false,
            deck_role_weight_bps: 4_000,
        },
    ]);
    assert_eq!(ranked.len(), 2);
    assert!(ranked.iter().all(|r| r.slot_id != "maxed"));
    assert_eq!(ranked[0].slot_id, "cmd");
    assert!(ranked[0].priority_bps >= ranked[1].priority_bps);
}

#[test]
fn unloseable_protection_classes_have_zero_risk_under_max_heat_and_ante_flags() {
    let flags_all = RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED;
    for heat in [0u16, 5_000, ADVISOR_BPS_SCALE, u16::MAX] {
        for flags in [0u8, RISK_FLAG_ANTE_ENABLED, RISK_FLAG_WAGERED, flags_all] {
            assert_eq!(starter_backup_loss_risk_bps(heat, flags), (0, false, true));
            assert_eq!(learned_design_loss_risk_bps(heat, flags), (0, false, true));
        }
    }

    let slots = vec![
        CardSlotAsset {
            slot_id: "starter-01".to_owned(),
            card_name: "Starter Plains".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Rough,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::StarterBackup,
            value_shards: 500,
        },
        CardSlotAsset {
            slot_id: "design-01".to_owned(),
            card_name: "Essex Rose Cut".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Ideal,
            intaglio: IntaglioVariant::ReversePavilion,
            protection: ProtectionClass::LearnedGemDesign,
            value_shards: 1_200,
        },
        CardSlotAsset {
            slot_id: "tradable-01".to_owned(),
            card_name: "Rhystic Study".to_owned(),
            is_commander: true,
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            protection: ProtectionClass::TradableCardCopy,
            value_shards: 1_000,
        },
        CardSlotAsset {
            slot_id: "raw-01".to_owned(),
            card_name: "Uncut Sapphire".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::ConsumableRawMaterial,
            value_shards: 400,
        },
    ];

    for slot in &slots[..2] {
        let risk = assess_slot_ante_risk(slot, u16::MAX, flags_all);
        assert_eq!(risk.loss_risk_bps, 0);
        assert_eq!(risk.expected_shard_exposure, 0);
        assert!(!risk.at_risk);
        assert!(risk.retained_on_loss);
    }

    // Tradable copy is safe when Ante is disabled, at risk when Ante is enabled.
    let safe_tradable = assess_slot_ante_risk(&slots[2], ADVISOR_BPS_SCALE, 0);
    assert_eq!(safe_tradable.loss_risk_bps, 0);
    assert!(!safe_tradable.at_risk);

    let risked_tradable = assess_slot_ante_risk(&slots[2], ADVISOR_BPS_SCALE, flags_all);
    assert_eq!(risked_tradable.loss_risk_bps, ADVISOR_BPS_SCALE);
    assert_eq!(risked_tradable.expected_shard_exposure, 1_000);
    assert!(risked_tradable.at_risk);

    let demands = vec![
        ColorPipDemand {
            color: 'W',
            pip_count: 50,
            source_count: 10,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 10,
            source_count: 30,
        },
        ColorPipDemand {
            color: 'B',
            pip_count: 40,
            source_count: 22,
        },
    ];
    let fixing = evaluate_mana_base_fixing(&demands);
    assert_eq!(fixing.rows[0].status, FixingStatus::UnderSupported);
    assert_eq!(fixing.rows[1].status, FixingStatus::OverWeighted);
    assert_eq!(fixing.rows[2].status, FixingStatus::Balanced);
    assert_eq!(fixing.deficit_color_count, 1);

    let report_a = advise_lapidary_and_ante(&slots, &demands, 30, ADVISOR_BPS_SCALE, flags_all);
    let report_b = advise_lapidary_and_ante(&slots, &demands, 30, ADVISOR_BPS_SCALE, flags_all);
    assert_eq!(report_a, report_b);
    assert_eq!(report_a.ante_risk.protected_count, 2);
    assert_eq!(report_a.ante_risk.at_risk_count, 2);
    assert_eq!(report_a.ante_risk.total_exposure_shards, 1_400);
}

#[test]
fn advisor_diff_showcase_determinism_and_malformed_raw_import_rejection() {
    let advisor = DeckUpgradeAdvisor::default_commander();
    let old =
        import_decklist(AZORIUS_DECK, Some(DecklistFormat::MtgaText)).expect("old deck parses");
    let new = import_decklist(ATRAXA_SKEWED_DECK, Some(DecklistFormat::MtgaText))
        .expect("new deck parses");

    let diff_a = advisor.diff_decklists(&old, &new);
    let diff_b = advisor.diff_decklists(&old, &new);
    assert_eq!(diff_a, diff_b);
    assert!(diff_a.commander_changed);

    let raw_diff = advisor
        .diff_raw_decklists(
            AZORIUS_DECK,
            ATRAXA_SKEWED_DECK,
            Some(DecklistFormat::MtgaText),
        )
        .expect("raw diff parses");
    assert_eq!(raw_diff.digest, diff_a.digest);

    let rev_a = advisor.compare_and_advise(&old, &new);
    let rev_b = advisor.compare_and_advise(&old, &new);
    assert_eq!(rev_a.digest, rev_b.digest);

    // Showcase helper and JSON output are deterministic and non-empty.
    let s1 = showcase_deck_upgrade_advisor();
    let s2 = showcase_deck_upgrade_advisor();
    assert_eq!(s1, s2);
    assert!(s1.catalog_size > 0);
    assert!(s1.commander_changed);
    assert_eq!(
        showcase_deck_upgrade_advisor_json(),
        showcase_deck_upgrade_advisor_json()
    );

    // Empty / whitespace-only raw decklist fails closed via AdvisorError::Import.
    let err = advisor
        .diff_raw_decklists("   \n\t  ", AZORIUS_DECK, Some(DecklistFormat::MtgaText))
        .expect_err("empty raw decklist rejected");
    assert!(matches!(err, AdvisorError::Import(_)));
}
