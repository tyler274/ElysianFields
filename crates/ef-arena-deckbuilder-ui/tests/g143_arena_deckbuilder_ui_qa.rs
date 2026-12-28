//! G143.17 QA suite for `ef-arena-deckbuilder-ui`:
//! - Rule-0 privacy & custom banlist/format override badges
//! - Soulbound starter-deck unconditional protection badges
//! - Pure-integer WUBRG color-identity violation explanations & banlist precedence
//! - Exact hypergeometric opening-hand odds bounds (`0..=10_000` bps) & determinism
//! - Showcase ASCII cleanliness and digest parity

#![forbid(unsafe_code)]

use ef_arena_deckbuilder_ui::{
    BanlistPolicy, BanlistResolutionKind, CardProvenance, ColorIdentityPolicy, CommanderTaxPolicy,
    CustomBanlistBadgeKind, DestructiveCardAction, FormatId, LEGALITY_EXPLAINER_BPS_FULL,
    MAX_EXACT_DECK_SIZE, Rule0OverridePayload, WUBRG_ALL_MASK, build_mana_curve_and_odds,
    build_rule0_privacy_and_override_badges, evaluate_starter_deck_protection_badge,
    explain_wubrg_violation, hypergeometric_exact_bps, is_starter_protected_at_risk,
    offending_wubrg_mask_pure, resolve_banlist_badge, resolve_banlist_kind_pure,
    run_arena_deckbuilder_ui_showcase, wubrg_pips_from_mask,
};
use ef_mtg_deckbuilder::DecklistVisibility;

#[test]
fn rule0_privacy_and_custom_banlist_badges_distinguish_closed_vs_open() {
    let mut payload = Rule0OverridePayload::from_format_defaults(FormatId::Commander);
    payload.banlist_policy = BanlistPolicy::Disabled;
    payload.color_identity_policy = ColorIdentityPolicy::Ignored;
    payload.commander_tax_policy = CommanderTaxPolicy::Free;
    payload.house_banned_cards.insert("sol ring".to_owned());
    payload
        .house_restricted_cards
        .insert("mana vault".to_owned());
    payload.unbanned_cards.insert("black lotus".to_owned());

    let (closed_privacy, closed_badges) =
        build_rule0_privacy_and_override_badges(&payload, DecklistVisibility::Closed);
    assert!(!closed_privacy.exposes_mainboard_to_opponents);
    assert!(!closed_privacy.exposes_sideboard_to_opponents);
    assert!(closed_privacy.label.is_ascii());

    let (open_privacy, open_badges) =
        build_rule0_privacy_and_override_badges(&payload, DecklistVisibility::Open);
    assert!(open_privacy.exposes_mainboard_to_opponents);
    assert!(open_privacy.exposes_sideboard_to_opponents);
    assert_eq!(closed_badges, open_badges);
    assert_eq!(closed_badges.len(), 6);

    for expected_kind in [
        CustomBanlistBadgeKind::GlobalBanlistDisabled,
        CustomBanlistBadgeKind::ColorIdentityIgnored,
        CustomBanlistBadgeKind::FreeCommanderTax,
        CustomBanlistBadgeKind::HouseBanned,
        CustomBanlistBadgeKind::HouseRestricted,
        CustomBanlistBadgeKind::HouseUnbanned,
    ] {
        assert!(closed_badges.iter().any(|b| b.kind == expected_kind));
    }
    assert!(closed_badges.iter().all(|b| b.label.is_ascii()));
}

#[test]
fn starter_deck_protection_badges_block_ante_and_extraction_loss() {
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

    let cards = vec![
        ("Plains".to_owned(), CardProvenance::SoulboundStarter),
        ("Sol Ring".to_owned(), CardProvenance::SoulboundStarter),
    ];
    let badge = evaluate_starter_deck_protection_badge("starter-wu", &cards);
    assert_eq!(badge.protected_card_count, 2);
    assert_eq!(badge.non_starter_card_count, 0);
    assert!(badge.locked_against_ante);
    assert!(badge.locked_against_extraction_loss);
    assert!(badge.badge_text.is_ascii());

    let empty = evaluate_starter_deck_protection_badge("custom-deck", &[]);
    assert_eq!(empty.protected_card_count, 0);
    assert!(!empty.locked_against_ante);
    assert!(!empty.locked_against_extraction_loss);
}

#[test]
fn wubrg_explainer_and_banlist_precedence_are_pure_ascii_and_exact() {
    // WU (0b00011) commander vs UBR (0b01110) card -> offending BR (0b01100)
    assert_eq!(offending_wubrg_mask_pure(0b0_0011, 0b0_1110), 0b0_1100);
    assert_eq!(wubrg_pips_from_mask(0b0_1100), vec!['B', 'R']);
    assert!(explain_wubrg_violation("Plains", 0b0_0011, 0b0_0001).is_none());

    let card = explain_wubrg_violation("Chaos Orb", 0b0_0011, 0b0_1110)
        .expect("off-color card produces violation card");
    assert_eq!(card.offending_pips, vec!['B', 'R']);
    assert!(card.explanation.is_ascii());
    assert!(card.explanation.contains("B, R"));
    assert_eq!(card.card_ci_mask & !WUBRG_ALL_MASK, 0);

    // Extra ban overrides standard ban + admin unban.
    assert_eq!(
        resolve_banlist_kind_pure(true, true, true),
        BanlistResolutionKind::LobbyAdminExtraBanned
    );
    assert_eq!(
        resolve_banlist_kind_pure(true, true, false),
        BanlistResolutionKind::LobbyAdminUnbanned
    );
    assert_eq!(
        resolve_banlist_kind_pure(true, false, false),
        BanlistResolutionKind::StandardBanned
    );
    assert_eq!(
        resolve_banlist_kind_pure(false, false, false),
        BanlistResolutionKind::Legal
    );

    let badge = resolve_banlist_badge("Sol Ring", true, true, false);
    assert_eq!(badge.kind, BanlistResolutionKind::LobbyAdminUnbanned);
    assert_eq!(badge.label, "ADMIN UNBAN");
    assert!(badge.explanation.is_ascii());
}

#[test]
fn mana_curve_and_hypergeometric_odds_are_bounded_and_deterministic() {
    let nonland_mvs = [0_u8, 1, 1, 2, 2, 2, 3, 4, 7, 12];
    let (curve_a, odds_a) = build_mana_curve_and_odds(&nonland_mvs, 38, 7);
    let (curve_b, odds_b) = build_mana_curve_and_odds(&nonland_mvs, 38, 7);
    assert_eq!(curve_a, curve_b);
    assert_eq!(odds_a, odds_b);
    assert_eq!(curve_a.nonland_total, 10);
    assert_eq!(curve_a.land_total, 38);
    assert_eq!(curve_a.total_cards, 48);
    assert_eq!(curve_a.buckets[7], 2); // 7 and 12 clamp to 7+
    assert!(odds_a.exact_zero_lands_bps <= LEGALITY_EXPLAINER_BPS_FULL);
    assert!(odds_a.exact_two_to_four_lands_bps <= LEGALITY_EXPLAINER_BPS_FULL);
    assert!(odds_a.at_least_two_lands_bps >= odds_a.at_least_three_lands_bps);
    assert_eq!(odds_a.digest_hex.len(), 16);

    // Exact boundary cases: zero lands always hits 0 lands at 100%; oversized deck stays bounded.
    assert_eq!(
        hypergeometric_exact_bps(60, 0, 7, 0),
        LEGALITY_EXPLAINER_BPS_FULL
    );
    assert_eq!(
        hypergeometric_exact_bps(60, 60, 7, 7),
        LEGALITY_EXPLAINER_BPS_FULL
    );
    assert_eq!(hypergeometric_exact_bps(60, 0, 7, 1), 0);
    assert!(
        hypergeometric_exact_bps(MAX_EXACT_DECK_SIZE + 20, 40, 7, 2) <= LEGALITY_EXPLAINER_BPS_FULL
    );
}

#[test]
fn deckbuilder_ui_showcase_is_deterministic_and_ascii_clean() {
    let report_a = run_arena_deckbuilder_ui_showcase();
    let report_b = run_arena_deckbuilder_ui_showcase();
    assert_eq!(report_a, report_b);
    assert!(report_a.all_checks_passed);
    assert!(report_a.catalog_card_count > 0);
}
