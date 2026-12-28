#![forbid(unsafe_code)]
//! Integration tests for WUBRG color-identity violation cards, banlist vs.
//! lobby-admin override badges, mana-curve distribution, and exact integer
//! hypergeometric opening-hand odds.

use ef_arena_deckbuilder_ui::{
    BadgeTone, BanlistResolutionKind, DEFAULT_OPENING_HAND_SIZE, LEGALITY_EXPLAINER_BPS_FULL,
    LEGALITY_EXPLAINER_KANI_HARNESS_COUNT, build_mana_curve_and_odds, explain_wubrg_violation,
    hypergeometric_exact_bps, resolve_banlist_badge,
};

#[test]
fn wubrg_violation_card_and_banlist_override_badges_are_exact() {
    assert_eq!(LEGALITY_EXPLAINER_KANI_HARNESS_COUNT, 2);

    // Commander is W/B (0b00101); card is U/B/R (0b01110) -> offending U, R.
    assert!(explain_wubrg_violation("Legal Spell", 0b00101, 0b00100).is_none());
    let card = explain_wubrg_violation("Prism Burst", 0b00101, 0b01110)
        .expect("off-identity card produces explanation");
    assert_eq!(card.offending_pips, vec!['U', 'R']);
    assert_eq!(card.tone, BadgeTone::Red);
    assert!(card.explanation.contains("U, R"));

    let std_ban = resolve_banlist_badge("Black Lotus", true, false, false);
    assert_eq!(std_ban.kind, BanlistResolutionKind::StandardBanned);
    assert_eq!(std_ban.tone, BadgeTone::Red);

    let unban = resolve_banlist_badge("Primeval Titan", true, true, false);
    assert_eq!(unban.kind, BanlistResolutionKind::LobbyAdminUnbanned);
    assert_eq!(unban.tone, BadgeTone::Teal);

    let extra_ban = resolve_banlist_badge("Sol Ring", false, true, true);
    assert_eq!(extra_ban.kind, BanlistResolutionKind::LobbyAdminExtraBanned);
    assert_eq!(extra_ban.tone, BadgeTone::Amber);

    let legal = resolve_banlist_badge("Cultivate", false, false, false);
    assert_eq!(legal.kind, BanlistResolutionKind::Legal);
    assert_eq!(legal.tone, BadgeTone::Green);
}

#[test]
fn mana_curve_and_hypergeometric_opening_hand_odds_are_exact_and_bounded() {
    // 62 nonland cards + 37 lands = 99-card Commander main deck.
    let mut nonlands = vec![1_u8; 10];
    nonlands.extend(vec![2_u8; 18]);
    nonlands.extend(vec![3_u8; 14]);
    nonlands.extend(vec![4_u8; 10]);
    nonlands.extend(vec![5_u8; 5]);
    nonlands.extend(vec![6_u8; 3]);
    nonlands.extend(vec![8_u8; 2]);

    let (curve, odds) = build_mana_curve_and_odds(&nonlands, 37, DEFAULT_OPENING_HAND_SIZE);
    assert_eq!(curve.nonland_total, 62);
    assert_eq!(curve.land_total, 37);
    assert_eq!(curve.total_cards, 99);
    assert_eq!(curve.buckets, [0, 10, 18, 14, 10, 5, 3, 2]);
    assert!(curve.avg_mv_hundredths > 250 && curve.avg_mv_hundredths < 350);

    // For 37 lands in 99 cards drawing 7: exact probabilities stay in 0..=10_000 bps.
    let sum_bps: u32 = (0..=7)
        .map(|k| u32::from(hypergeometric_exact_bps(99, 37, 7, k)))
        .sum();
    assert!((9_990..=10_000).contains(&sum_bps));
    assert_eq!(odds.deck_size, 99);
    assert_eq!(odds.digest_hex.len(), 16);
    assert!(odds.exact_two_to_four_lands_bps > 6_500);
    assert!(odds.at_least_two_lands_bps >= odds.at_least_three_lands_bps);
    assert!(odds.exact_zero_lands_bps < 500);
    assert_eq!(
        hypergeometric_exact_bps(60, 60, 7, 7),
        LEGALITY_EXPLAINER_BPS_FULL
    );
    assert_eq!(
        hypergeometric_exact_bps(60, 0, 7, 0),
        LEGALITY_EXPLAINER_BPS_FULL
    );
}
