//! Clean-room E2E tests for Arena deckbuilder UI legality badges, closed privacy,
//! color-identity conflict chips, and permanent design retention markers.

#![forbid(unsafe_code)]

use ef_arena_deckbuilder_ui::{
    CardProvenance, DestructiveCardAction, FormatId, LearnedDesignEntry, MaterialStorageZone,
    RawMaterialLot, Rule0OverridePayload, analyze_color_identity_conflicts,
    build_deckbuilder_badges_snapshot, is_starter_protected_at_risk,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::{Color, ColorIdentity};

#[test]
fn g148_deckbuilder_ui_legality_privacy_and_ci_conflict_chips() {
    let payload = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
    let prov = vec![
        ("Island".to_owned(), CardProvenance::SoulboundStarter),
        ("Plains".to_owned(), CardProvenance::SoulboundStarter),
        ("Arcane Signet".to_owned(), CardProvenance::Standard),
    ];
    let designs = vec![LearnedDesignEntry {
        design_id: "intaglio-1".to_owned(),
        name: "Reverse Pavilion Star".to_owned(),
        is_master_intaglio_schematic: true,
        is_permanent: true,
    }];
    let lots = vec![RawMaterialLot {
        lot_id: "lot-7".to_owned(),
        mineral_name: "Sapphire".to_owned(),
        quantity: 3,
        storage_zone: MaterialStorageZone::RaidSatchel,
    }];

    let cmd_ci =
        ColorIdentity::from_color(Color::White).union(ColorIdentity::from_color(Color::Blue));
    let deck_cis = vec![
        ("Island".to_owned(), ColorIdentity::from_color(Color::Blue)),
        ("Plains".to_owned(), ColorIdentity::from_color(Color::White)),
        ("Bolt".to_owned(), ColorIdentity::from_color(Color::Red)),
        ("Doom".to_owned(), ColorIdentity::from_color(Color::Black)),
    ];

    let snap_closed = build_deckbuilder_badges_snapshot(
        "uw-starter",
        &payload,
        DecklistVisibility::Closed,
        &prov,
        &designs,
        &lots,
        cmd_ci,
        &deck_cis,
    );
    assert!(!snap_closed.privacy_badge.exposes_mainboard_to_opponents);
    assert!(!snap_closed.privacy_badge.exposes_sideboard_to_opponents);
    assert!(snap_closed.starter_protection.locked_against_ante);
    assert!(
        snap_closed
            .starter_protection
            .locked_against_extraction_loss
    );
    assert!(snap_closed.design_retention_badges[0].is_permanent);
    assert!(!snap_closed.design_retention_badges[0].at_risk_on_defeat);
    assert!(snap_closed.material_risk_badges[0].at_risk_in_raid);
    assert_eq!(snap_closed.ci_conflicts.len(), 2);

    let snap_open = build_deckbuilder_badges_snapshot(
        "uw-starter",
        &payload,
        DecklistVisibility::Open,
        &prov,
        &designs,
        &lots,
        cmd_ci,
        &deck_cis,
    );
    assert!(snap_open.privacy_badge.exposes_mainboard_to_opponents);

    // Every badge text stays pure ASCII.
    assert!(snap_closed.privacy_badge.label.is_ascii());
    assert!(snap_closed.starter_protection.badge_text.is_ascii());
    let (conflicts, chips) = analyze_color_identity_conflicts(cmd_ci, &deck_cis);
    assert_eq!(conflicts.len(), 2);
    assert!(chips.iter().all(|c| c.label.is_ascii()));
}

#[test]
fn g148_soulbound_starter_immune_across_all_destructive_actions() {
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
}
