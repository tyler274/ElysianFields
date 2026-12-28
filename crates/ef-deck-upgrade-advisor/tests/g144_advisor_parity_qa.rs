#![forbid(unsafe_code)]

//! G144 QA verifying deterministic advisor ranking/diff digests, zero-risk
//! starter/learned-design protection under Ante flags, and pure-ASCII showcase JSON.

use ef_deck_upgrade_advisor::{
    CardSlotAsset, ColorPipDemand, GemCutTier, IntaglioVariant, ProtectionClass,
    RISK_FLAG_ANTE_ENABLED, RISK_FLAG_WAGERED, advise_lapidary_and_ante,
    learned_design_loss_risk_bps, showcase_deck_upgrade_advisor,
    showcase_deck_upgrade_advisor_json, starter_backup_loss_risk_bps,
};

#[test]
fn advisor_lapidary_ante_report_keeps_starters_and_designs_zero_risk_deterministically() {
    let flags = RISK_FLAG_ANTE_ENABLED | RISK_FLAG_WAGERED;
    assert_eq!(
        starter_backup_loss_risk_bps(10_000, flags),
        (0, false, true)
    );
    assert_eq!(
        learned_design_loss_risk_bps(10_000, flags),
        (0, false, true)
    );

    let slots = vec![
        CardSlotAsset {
            slot_id: "slot-starter".to_owned(),
            card_name: "Starter Backup".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::Standard,
            intaglio: IntaglioVariant::FrontTable,
            protection: ProtectionClass::StarterBackup,
            value_shards: 100,
        },
        CardSlotAsset {
            slot_id: "slot-design".to_owned(),
            card_name: "Learned Design".to_owned(),
            is_commander: false,
            cut_tier: GemCutTier::PeakOptical,
            intaglio: IntaglioVariant::EssexCrystal,
            protection: ProtectionClass::LearnedGemDesign,
            value_shards: 250,
        },
        CardSlotAsset {
            slot_id: "slot-cmdr".to_owned(),
            card_name: "Commander Slot".to_owned(),
            is_commander: true,
            cut_tier: GemCutTier::Unsocketed,
            intaglio: IntaglioVariant::None,
            protection: ProtectionClass::TradableCardCopy,
            value_shards: 400,
        },
    ];
    let demands = vec![ColorPipDemand {
        color: 'U',
        pip_count: 12,
        source_count: 12,
    }];

    let rep_a = advise_lapidary_and_ante(&slots, &demands, 500, 5_000, flags);
    let mut rev_slots = slots;
    rev_slots.reverse();
    let rep_b = advise_lapidary_and_ante(&rev_slots, &demands, 500, 5_000, flags);
    assert_eq!(rep_a.digest, rep_b.digest);
    assert_eq!(rep_a.ante_risk.protected_count, 2);
    assert_eq!(rep_a.ante_risk.at_risk_count, 1);
    assert_ne!(rep_a.digest, 0);
}

#[test]
fn advisor_showcase_is_deterministic_and_pure_ascii() {
    let s1 = showcase_deck_upgrade_advisor();
    let s2 = showcase_deck_upgrade_advisor();
    assert_eq!(s1, s2);
    let json = showcase_deck_upgrade_advisor_json();
    assert!(json.is_ascii());
}
