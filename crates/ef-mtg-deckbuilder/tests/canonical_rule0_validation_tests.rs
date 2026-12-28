//! Integration tests for canonical Rule-0 validation, privacy projection,
//! Partner/Background CI union, and Ante starter-deck exemption.

use ef_mtg_deckbuilder::{
    AnteRulesetMode, CanonicalPairKind, CanonicalRule0Input, DecklistViewerRole,
    DecklistVisibility, Rule0CardSpec, WUBRG_CI_B, WUBRG_CI_G, WUBRG_CI_R, WUBRG_CI_U, WUBRG_CI_W,
    can_read_decklist, evaluate_ante_starter_exemption, is_card_ci_legal, partner_ci_union,
    validate_canonical_rule0,
};

fn sample_input(
    visibility: DecklistVisibility,
    viewer: DecklistViewerRole,
    is_starter: bool,
) -> CanonicalRule0Input {
    CanonicalRule0Input {
        visibility,
        viewer,
        pair_kind: CanonicalPairKind::ChooseABackground,
        primary_commander_ci: WUBRG_CI_U,
        secondary_commander_ci: Some(WUBRG_CI_B),
        ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
        is_starter_deck: is_starter,
        deck_cards: vec![
            Rule0CardSpec {
                name: "CANARY_DIMIR_STAPLE".to_string(),
                color_identity_mask: WUBRG_CI_U | WUBRG_CI_B,
            },
            Rule0CardSpec {
                name: "CANARY_OFFCOLOR_BOLT".to_string(),
                color_identity_mask: WUBRG_CI_R,
            },
        ],
    }
}

#[test]
fn closed_visibility_redacts_cards_and_violation_names_from_opponents_and_spectators() {
    let canaries = &["CANARY_DIMIR_STAPLE", "CANARY_OFFCOLOR_BOLT"];

    let owner = validate_canonical_rule0(&sample_input(
        DecklistVisibility::Closed,
        DecklistViewerRole::Owner,
        true,
    ));
    assert!(!owner.cards_redacted);
    assert_eq!(owner.ci_violation_count, 1);
    assert!(!owner.is_legal);
    assert_eq!(owner.visible_violation_names, vec!["CANARY_OFFCOLOR_BOLT"]);

    let host = validate_canonical_rule0(&sample_input(
        DecklistVisibility::Closed,
        DecklistViewerRole::HostValidator,
        true,
    ));
    assert!(!host.cards_redacted);
    assert_eq!(host.ci_violation_count, 1);

    for viewer in [DecklistViewerRole::Opponent, DecklistViewerRole::Spectator] {
        let res = validate_canonical_rule0(&sample_input(DecklistVisibility::Closed, viewer, true));
        assert!(res.cards_redacted);
        assert_eq!(res.total_card_count, 2);
        assert_eq!(res.ci_violation_count, 1);
        assert!(!res.leaks_any_canary(canaries));
        assert!(!can_read_decklist(DecklistVisibility::Closed, viewer));
    }

    // Open visibility allows everyone to inspect.
    let open_spec = validate_canonical_rule0(&sample_input(
        DecklistVisibility::Open,
        DecklistViewerRole::Spectator,
        false,
    ));
    assert!(!open_spec.cards_redacted);
    assert_eq!(open_spec.visible_card_names.len(), 2);
}

#[test]
fn partner_ci_union_is_symmetric_and_starter_exemption_holds() {
    for a in [0u8, WUBRG_CI_W, WUBRG_CI_U | WUBRG_CI_R, WUBRG_CI_G] {
        for b in [0u8, WUBRG_CI_B, WUBRG_CI_W | WUBRG_CI_G] {
            let ab = partner_ci_union(a, Some(b));
            let ba = partner_ci_union(b, Some(a));
            assert_eq!(ab, ba);
            assert!(is_card_ci_legal(a, ab));
            assert!(is_card_ci_legal(b, ab));
        }
    }

    let starter = evaluate_ante_starter_exemption(AnteRulesetMode::EnabledUnanimousOnly, true);
    assert!(starter.wager_exempt);
    assert!(!starter.can_be_lost_in_ante);
    assert_eq!(starter.learned_designs_at_risk, 0);

    let optional = evaluate_ante_starter_exemption(AnteRulesetMode::EnabledUnanimousOnly, false);
    assert!(!optional.wager_exempt);
    assert!(optional.can_be_lost_in_ante);
    assert_eq!(optional.learned_designs_at_risk, 0);

    // Deterministic digest check.
    let a = validate_canonical_rule0(&sample_input(
        DecklistVisibility::Closed,
        DecklistViewerRole::Opponent,
        true,
    ));
    let b = validate_canonical_rule0(&sample_input(
        DecklistVisibility::Closed,
        DecklistViewerRole::Opponent,
        true,
    ));
    assert_eq!(a.digest_fnv1a64, b.digest_fnv1a64);
}
