//! G146.43 E2E tests for `ef-deck-upgrade-advisor`.
//!
//! Covers legal-card/color-identity invariants on upgrade recommendations,
//! bounded pip-to-source ratios and mana-curve gap scoring, and unconditional
//! zero-risk protection for starters and learned designs.

#![forbid(unsafe_code)]

use ef_deck_upgrade_advisor::{
    ADVISOR_BPS_SCALE, CURVE_BUCKET_COUNT, ColorPipDemand, DEFAULT_COMMANDER_CURVE_TARGETS,
    DeckUpgradeAdvisor, GemCutTier, IntaglioVariant, ProtectionClass, RISK_FLAG_ANTE_ENABLED,
    RISK_FLAG_WAGERED, audit_pip_to_source_ratios, evaluate_mana_curve_gaps,
    gem_upgrade_priority_bps_pure, learned_design_loss_risk_bps, pip_to_source_ratio_bps_pure,
    starter_backup_loss_risk_bps,
};
use ef_decklist_import::import_decklist;

#[test]
fn advisor_recommendations_stay_legal_and_inside_commander_identity() {
    let raw = "\
Commander
1 Talrand, Sky Summoner

Deck
1 Sol Ring
1 Counterspell
20 Island
";
    let deck = import_decklist(raw, None).expect("import mono-blue deck");
    let advisor = DeckUpgradeAdvisor::default_commander();
    let report = advisor.advise(&deck);

    assert!(!report.ratio_audit.recommendations.is_empty());
    for rec in &report.ratio_audit.recommendations {
        let ci = rec.color_identity.to_ascii_uppercase();
        for ch in ci.chars() {
            assert!(
                matches!(ch, 'U' | 'C'),
                "off-color recommendation {} with CI {}",
                rec.card_name,
                rec.color_identity
            );
        }
        assert!(!rec.card_name.is_empty());
        assert!(rec.card_name.is_ascii());
    }
    assert_eq!(report.ratio_audit.color_identity, "U");
    assert_ne!(report.digest, 0);
}

#[test]
fn curve_gaps_pip_ratios_and_protection_risk_remain_strictly_bounded() {
    assert_eq!(pip_to_source_ratio_bps_pure(0, 0), ADVISOR_BPS_SCALE);
    assert_eq!(pip_to_source_ratio_bps_pure(10, 0), 0);
    assert_eq!(
        pip_to_source_ratio_bps_pure(10, u32::MAX),
        ADVISOR_BPS_SCALE
    );

    let ratios = audit_pip_to_source_ratios(&[
        ColorPipDemand {
            color: 'U',
            pip_count: 20,
            source_count: 5,
        },
        ColorPipDemand {
            color: 'W',
            pip_count: 10,
            source_count: 10,
        },
    ]);
    assert!(ratios[0].needs_source_fix);
    assert!(!ratios[1].needs_source_fix);

    let curve =
        evaluate_mana_curve_gaps(&[0, 1, 1, 2, 3, 7, 12, 99], DEFAULT_COMMANDER_CURVE_TARGETS);
    assert_eq!(curve.buckets.len(), CURVE_BUCKET_COUNT);
    assert_eq!(curve.buckets[CURVE_BUCKET_COUNT - 1].actual_count, 3);
    assert!(curve.curve_health_bps <= ADVISOR_BPS_SCALE);
    assert!(curve.within_deck_cap);

    assert_eq!(
        gem_upgrade_priority_bps_pure(
            GemCutTier::PeakOptical,
            IntaglioVariant::EssexCrystal,
            true,
            ADVISOR_BPS_SCALE
        ),
        0
    );
    assert!(
        gem_upgrade_priority_bps_pure(
            GemCutTier::Unsocketed,
            IntaglioVariant::None,
            true,
            ADVISOR_BPS_SCALE
        ) <= ADVISOR_BPS_SCALE
    );

    let flags = RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED;
    assert_eq!(
        starter_backup_loss_risk_bps(ADVISOR_BPS_SCALE, flags),
        (0, false, true)
    );
    assert_eq!(
        learned_design_loss_risk_bps(ADVISOR_BPS_SCALE, flags),
        (0, false, true)
    );
    assert!(ProtectionClass::StarterBackup.is_unloseable());
    assert!(ProtectionClass::LearnedGemDesign.is_unloseable());
}
