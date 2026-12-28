use ef_arena_deckbuilder_ui::rule0_privacy_and_protection_badges::{
    color_identity_to_mask, model_learned_designs_retained, model_starter_card_at_risk,
};
use ef_arena_deckbuilder_ui::{
    BadgeTone, CardProvenance, CustomBanlistBadgeKind, DestructiveCardAction, FormatId,
    LearnedDesignEntry, LobbyRole, MaterialStorageZone, RawMaterialLot, Rule0EditorState,
    analyze_color_identity_conflicts, build_deckbuilder_badges_snapshot,
    build_design_and_material_badges, build_rule0_privacy_and_override_badges,
    evaluate_starter_deck_protection_badge, is_starter_protected_at_risk,
};
use ef_mtg_deckbuilder::DecklistVisibility;
use ef_mtg_rules::{Color, ColorIdentity};

#[test]
fn rule0_privacy_and_custom_banlist_override_badges() {
    let editor = Rule0EditorState::new("lobby-01", FormatId::Commander, LobbyRole::Admin);
    let mut payload = editor.overrides.clone();
    let _ = payload.house_banned_cards.insert("sol ring".to_owned());
    let _ = payload
        .house_restricted_cards
        .insert("mana vault".to_owned());
    let _ = payload.unbanned_cards.insert("braids".to_owned());

    let (closed_badge, overrides) =
        build_rule0_privacy_and_override_badges(&payload, DecklistVisibility::Closed);
    assert_eq!(closed_badge.visibility, DecklistVisibility::Closed);
    assert!(!closed_badge.exposes_mainboard_to_opponents);
    assert!(!closed_badge.exposes_sideboard_to_opponents);
    assert_eq!(closed_badge.tone, BadgeTone::Green);

    assert!(
        overrides
            .iter()
            .any(|b| b.kind == CustomBanlistBadgeKind::HouseBanned && b.tone == BadgeTone::Red)
    );
    assert!(
        overrides.iter().any(
            |b| b.kind == CustomBanlistBadgeKind::HouseRestricted && b.tone == BadgeTone::Amber
        )
    );
    assert!(
        overrides
            .iter()
            .any(|b| b.kind == CustomBanlistBadgeKind::HouseUnbanned && b.tone == BadgeTone::Teal)
    );

    let (open_badge, _) =
        build_rule0_privacy_and_override_badges(&payload, DecklistVisibility::Open);
    assert!(open_badge.exposes_mainboard_to_opponents);
    assert!(open_badge.exposes_sideboard_to_opponents);
    assert_eq!(open_badge.tone, BadgeTone::Teal);
}

#[test]
fn starter_deck_protection_and_learned_design_retention_markers() {
    let cards = vec![
        ("Plains".to_owned(), CardProvenance::SoulboundStarter),
        ("Command Tower".to_owned(), CardProvenance::SoulboundStarter),
        ("Mythic Trade".to_owned(), CardProvenance::Standard),
    ];
    let badge = evaluate_starter_deck_protection_badge("starter-01", &cards);
    assert_eq!(badge.protected_card_count, 2);
    assert_eq!(badge.non_starter_card_count, 1);
    assert!(badge.locked_against_ante);
    assert!(badge.locked_against_extraction_loss);
    assert_eq!(badge.tone, BadgeTone::Teal);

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

    let designs = vec![LearnedDesignEntry {
        design_id: "essex-01".to_owned(),
        name: "Essex Rose Cut".to_owned(),
        is_master_intaglio_schematic: true,
        is_permanent: true,
    }];
    let lots = vec![
        RawMaterialLot {
            lot_id: "lot-raid".to_owned(),
            mineral_name: "Rough Ruby".to_owned(),
            quantity: 3,
            storage_zone: MaterialStorageZone::RaidSatchel,
        },
        RawMaterialLot {
            lot_id: "lot-safe".to_owned(),
            mineral_name: "Rough Diamond".to_owned(),
            quantity: 1,
            storage_zone: MaterialStorageZone::SafePocket,
        },
        RawMaterialLot {
            lot_id: "lot-vault".to_owned(),
            mineral_name: "Rough Sapphire".to_owned(),
            quantity: 5,
            storage_zone: MaterialStorageZone::SecuredVault,
        },
    ];

    let (design_badges, mat_badges) = build_design_and_material_badges(&designs, &lots);
    assert_eq!(design_badges.len(), 1);
    assert!(design_badges[0].is_permanent);
    assert!(!design_badges[0].at_risk_on_defeat);
    assert_eq!(design_badges[0].tone, BadgeTone::Green);

    let raid = mat_badges
        .iter()
        .find(|m| m.lot_id == "lot-raid")
        .expect("raid");
    assert!(raid.at_risk_in_raid);
    assert_eq!(raid.tone, BadgeTone::Amber);
    let safe = mat_badges
        .iter()
        .find(|m| m.lot_id == "lot-safe")
        .expect("safe");
    assert!(!safe.at_risk_in_raid);
    let vault = mat_badges
        .iter()
        .find(|m| m.lot_id == "lot-vault")
        .expect("vault");
    assert!(!vault.at_risk_in_raid);
}

#[test]
fn color_identity_conflicts_filter_chips_and_deterministic_snapshot() {
    let cmdr_ci =
        ColorIdentity::from_color(Color::White).union(ColorIdentity::from_color(Color::Green));
    assert_eq!(color_identity_to_mask(cmdr_ci), 0b10001);

    let blue_ci = ColorIdentity::from_color(Color::Blue);
    let grixis_ci =
        ColorIdentity::from_color(Color::Blue).union(ColorIdentity::from_color(Color::Red));

    let deck_cis = vec![
        ("Plains".to_owned(), ColorIdentity::EMPTY),
        ("Counterspell".to_owned(), blue_ci),
        ("Izzet Charm".to_owned(), grixis_ci),
    ];

    let (conflicts, chips) = analyze_color_identity_conflicts(cmdr_ci, &deck_cis);
    assert_eq!(conflicts.len(), 2);
    assert_eq!(conflicts[0].card_name, "Counterspell");
    assert_eq!(conflicts[0].offending_labels, vec!["U"]);
    assert_eq!(conflicts[1].card_name, "Izzet Charm");
    assert_eq!(conflicts[1].offending_labels, vec!["U", "R"]);

    assert_eq!(chips[0].chip_id, "ci_all");
    assert_eq!(chips[0].conflict_count, 2);
    assert!(
        chips
            .iter()
            .any(|c| c.chip_id == "ci_u" && c.conflict_count == 2)
    );
    assert!(
        chips
            .iter()
            .any(|c| c.chip_id == "ci_r" && c.conflict_count == 1)
    );

    let payload =
        Rule0EditorState::new("lobby-01", FormatId::Commander, LobbyRole::Admin).overrides;
    let s1 = build_deckbuilder_badges_snapshot(
        "starter-01",
        &payload,
        DecklistVisibility::Closed,
        &[("Plains".to_owned(), CardProvenance::SoulboundStarter)],
        &[],
        &[],
        cmdr_ci,
        &deck_cis,
    );
    let s2 = build_deckbuilder_badges_snapshot(
        "starter-01",
        &payload,
        DecklistVisibility::Closed,
        &[("Plains".to_owned(), CardProvenance::SoulboundStarter)],
        &[],
        &[],
        cmdr_ci,
        &deck_cis,
    );
    assert_eq!(s1, s2);
    assert_ne!(s1.fnv1a_digest, 0);
}

#[test]
fn pure_formal_models_hold_over_boundary_cases() {
    for action in 0u8..8 {
        assert!(!model_starter_card_at_risk(0, action));
        assert!(model_starter_card_at_risk(1, action));
        assert!(model_starter_card_at_risk(2, action));
    }
    for initial in [0u16, 0b101, 0x0F0F, 0xFFFF] {
        for learned in [0u16, 0b10, 0x00FF, 0xFF00] {
            let after = model_learned_designs_retained(initial, learned, 2);
            assert_eq!(after & initial, initial);
            assert!(after.count_ones() >= initial.count_ones());
        }
    }
}
