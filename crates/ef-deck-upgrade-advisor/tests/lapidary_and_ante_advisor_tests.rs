//! Integration tests for Lapidary gem-socket upgrades, mana-base fixing
//! diagnostics, and unloseable starter/learned-design Ante risk scoring.

use ef_deck_upgrade_advisor::{
    CardSlotAsset, ColorPipDemand, FixingStatus, GemCutTier, IntaglioVariant,
    LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT, ProtectionClass, RISK_FLAG_ANTE_ENABLED,
    RISK_FLAG_WAGERED, advise_lapidary_and_ante, assess_slot_ante_risk, evaluate_mana_base_fixing,
    learned_design_loss_risk_bps, recommend_lapidary_upgrades, starter_backup_loss_risk_bps,
};

fn slot(
    id: &str,
    name: &str,
    is_commander: bool,
    cut_tier: GemCutTier,
    intaglio: IntaglioVariant,
    protection: ProtectionClass,
    value_shards: u32,
) -> CardSlotAsset {
    CardSlotAsset {
        slot_id: id.to_owned(),
        card_name: name.to_owned(),
        is_commander,
        cut_tier,
        intaglio,
        protection,
        value_shards,
    }
}

#[test]
fn starter_backups_and_learned_designs_never_report_loss_risk() {
    assert_eq!(LAPIDARY_ANTE_ADVISOR_KANI_HARNESS_COUNT, 2);

    let starter = slot(
        "cmd",
        "Starter Commander",
        true,
        GemCutTier::Standard,
        IntaglioVariant::FrontTable,
        ProtectionClass::StarterBackup,
        500,
    );
    let design = slot(
        "design-1",
        "Masterwork Emerald Cut",
        false,
        GemCutTier::PeakOptical,
        IntaglioVariant::EssexCrystal,
        ProtectionClass::LearnedGemDesign,
        900,
    );
    let raw = slot(
        "raw-1",
        "Uncut Ruby",
        false,
        GemCutTier::Rough,
        IntaglioVariant::None,
        ProtectionClass::ConsumableRawMaterial,
        200,
    );
    let tradable = slot(
        "card-1",
        "High-Value Staple",
        false,
        GemCutTier::Ideal,
        IntaglioVariant::ReversePavilion,
        ProtectionClass::TradableCardCopy,
        400,
    );

    let hostile_flags = RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED;
    let s_risk = assess_slot_ante_risk(&starter, 10_000, hostile_flags);
    let d_risk = assess_slot_ante_risk(&design, 10_000, hostile_flags);
    let r_risk = assess_slot_ante_risk(&raw, 6_000, hostile_flags);
    let t_risk = assess_slot_ante_risk(&tradable, 6_000, hostile_flags);

    assert_eq!(s_risk.loss_risk_bps, 0);
    assert!(!s_risk.at_risk);
    assert!(s_risk.retained_on_loss);

    assert_eq!(d_risk.loss_risk_bps, 0);
    assert!(!d_risk.at_risk);
    assert!(d_risk.retained_on_loss);

    assert!(r_risk.at_risk && r_risk.loss_risk_bps == 6_000);
    assert!(t_risk.at_risk && t_risk.loss_risk_bps == 6_000);

    // Kani helper sweep.
    for heat in [0, 1, 5_000, 10_000, u16::MAX] {
        for flags in [0, RISK_FLAG_ANTE_ENABLED, RISK_FLAG_WAGERED, hostile_flags] {
            assert_eq!(starter_backup_loss_risk_bps(heat, flags), (0, false, true));
            assert_eq!(learned_design_loss_risk_bps(heat, flags), (0, false, true));
        }
    }
}

#[test]
fn lapidary_upgrades_prioritize_commander_and_unsocketed_slots() {
    let slots = vec![
        slot(
            "slot-02",
            "Filler Artifact",
            false,
            GemCutTier::Ideal,
            IntaglioVariant::ReversePavilion,
            ProtectionClass::TradableCardCopy,
            100,
        ),
        slot(
            "slot-01",
            "Commander",
            true,
            GemCutTier::Unsocketed,
            IntaglioVariant::None,
            ProtectionClass::StarterBackup,
            0,
        ),
        slot(
            "slot-03",
            "Completed Design",
            false,
            GemCutTier::PeakOptical,
            IntaglioVariant::EssexCrystal,
            ProtectionClass::LearnedGemDesign,
            300,
        ),
    ];

    let recs = recommend_lapidary_upgrades(&slots, 40);
    assert_eq!(recs.len(), 2, "completed slot must be omitted");
    assert_eq!(recs[0].slot_id, "slot-01");
    assert_eq!(recs[0].target_cut, Some(GemCutTier::Standard));
    assert!(recs[0].affordable_now);
    assert!(!recs[1].affordable_now);
}

#[test]
fn mana_base_fixing_flags_deficits_and_overweighted_colors() {
    let demands = [
        ColorPipDemand {
            color: 'W',
            pip_count: 20,
            source_count: 20,
        },
        ColorPipDemand {
            color: 'U',
            pip_count: 20,
            source_count: 6,
        },
        ColorPipDemand {
            color: 'B',
            pip_count: 10,
            source_count: 24,
        },
    ];
    let report = evaluate_mana_base_fixing(&demands);
    assert_eq!(report.rows.len(), 3);
    assert_eq!(report.deficit_color_count, 1);
    assert_eq!(report.rows[0].status, FixingStatus::Balanced);
    assert_eq!(report.rows[1].status, FixingStatus::UnderSupported);
    assert_eq!(report.rows[2].status, FixingStatus::OverWeighted);
}

#[test]
fn combined_advisor_report_is_deterministic() {
    let slots = vec![
        slot(
            "cmd",
            "Stelle, Trailblazer",
            true,
            GemCutTier::Standard,
            IntaglioVariant::FrontTable,
            ProtectionClass::StarterBackup,
            0,
        ),
        slot(
            "raw",
            "Sapphire Geode",
            false,
            GemCutTier::Rough,
            IntaglioVariant::None,
            ProtectionClass::ConsumableRawMaterial,
            250,
        ),
    ];
    let demands = [
        ColorPipDemand {
            color: 'U',
            pip_count: 15,
            source_count: 15,
        },
        ColorPipDemand {
            color: 'R',
            pip_count: 15,
            source_count: 15,
        },
    ];
    let a = advise_lapidary_and_ante(&slots, &demands, 100, 4_000, RISK_FLAG_ANTE_ENABLED);
    let b = advise_lapidary_and_ante(&slots, &demands, 100, 4_000, RISK_FLAG_ANTE_ENABLED);
    assert_eq!(a, b);
    assert_eq!(a.ante_risk.protected_count, 1);
    assert_eq!(a.ante_risk.at_risk_count, 1);
    assert_eq!(a.mana_fixing.balance_score_bps, 10_000);
}
