//! G144.20 QA suite for `ef-arena-deckbuilder-ui`.
//!
//! Covers closed-by-default Rule-0 privacy badges, soulbound starter-deck Ante
//! and extraction protection, permanent learned gem-design retention markers,
//! and Commander color-identity conflict chips with pure-ASCII text.

#![forbid(unsafe_code)]

use ef_arena_deckbuilder_ui::{
    CardProvenance, DestructiveCardAction, FormatId, LearnedDesignEntry, MaterialStorageZone,
    RawMaterialLot, Rule0OverridePayload, analyze_color_identity_conflicts,
    build_deckbuilder_badges_snapshot, is_starter_protected_at_risk,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::{Color, ColorIdentity};

#[test]
fn starter_protection_privacy_badges_and_ci_conflicts_stay_sound_and_ascii() {
    for action in [
        DestructiveCardAction::AnteWager,
        DestructiveCardAction::Salvage,
        DestructiveCardAction::RaidDrop,
        DestructiveCardAction::ReplaceWithUnsecured,
    ] {
        assert!(!is_starter_protected_at_risk(
            CardProvenance::SoulboundStarter,
            action
        ));
    }

    let payload = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
    let prov = vec![
        ("Plains".to_owned(), CardProvenance::SoulboundStarter),
        ("Sol Ring".to_owned(), CardProvenance::Standard),
    ];
    let designs = vec![LearnedDesignEntry {
        design_id: "gem-1".to_owned(),
        name: "Round Brilliant".to_owned(),
        is_master_intaglio_schematic: false,
        is_permanent: true,
    }];
    let lots = vec![RawMaterialLot {
        lot_id: "lot-1".to_owned(),
        mineral_name: "Quartz".to_owned(),
        quantity: 2,
        storage_zone: MaterialStorageZone::RaidSatchel,
    }];
    let cmd_ci = ColorIdentity::from_color(Color::White);
    let deck_cis = vec![
        ("Plains".to_owned(), ColorIdentity::from_color(Color::White)),
        (
            "Counterspell".to_owned(),
            ColorIdentity::from_color(Color::Blue),
        ),
    ];

    let snap = build_deckbuilder_badges_snapshot(
        "starter-1",
        &payload,
        DecklistVisibility::Closed,
        &prov,
        &designs,
        &lots,
        cmd_ci,
        &deck_cis,
    );
    assert!(!snap.privacy_badge.exposes_mainboard_to_opponents);
    assert!(!snap.privacy_badge.exposes_sideboard_to_opponents);
    assert!(snap.starter_protection.locked_against_ante);
    assert!(snap.starter_protection.locked_against_extraction_loss);
    assert!(snap.design_retention_badges[0].is_permanent);
    assert!(!snap.design_retention_badges[0].at_risk_on_defeat);
    assert!(snap.material_risk_badges[0].at_risk_in_raid);
    assert_eq!(snap.ci_conflicts.len(), 1);
    assert_eq!(snap.ci_conflicts[0].card_name, "Counterspell");
    assert!(snap.privacy_badge.label.is_ascii());
    assert!(snap.starter_protection.badge_text.is_ascii());

    let (conflicts, chips) = analyze_color_identity_conflicts(cmd_ci, &deck_cis);
    assert_eq!(conflicts.len(), 1);
    assert!(chips.iter().all(|c| c.label.is_ascii()));
}
