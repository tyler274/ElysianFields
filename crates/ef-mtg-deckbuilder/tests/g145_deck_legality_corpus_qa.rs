#![forbid(unsafe_code)]

use ef_mtg_deckbuilder::{
    CardBanMembership, DecklistViewerRole, DecklistVisibility, WUBRG_CI_B, WUBRG_CI_R, WUBRG_CI_U,
    WUBRG_CI_W, can_read_decklist, is_card_ci_legal, is_card_effectively_banned_pure,
    partner_ci_union,
};

#[test]
fn closed_and_open_decklist_privacy_separates_owner_host_opponent_and_spectator() {
    assert!(can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::Owner
    ));
    assert!(can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::HostValidator
    ));
    assert!(!can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::Opponent
    ));
    assert!(!can_read_decklist(
        DecklistVisibility::Closed,
        DecklistViewerRole::Spectator
    ));

    for role in 0..4u8 {
        assert!(can_read_decklist(
            DecklistVisibility::Open,
            DecklistViewerRole::from_u8_mod(role)
        ));
    }
}

#[test]
fn partner_color_identity_and_rule0_banlist_override_behave_deterministically() {
    let union = partner_ci_union(WUBRG_CI_W | WUBRG_CI_U, Some(WUBRG_CI_R));
    assert_eq!(union, WUBRG_CI_W | WUBRG_CI_U | WUBRG_CI_R);
    assert!(is_card_ci_legal(WUBRG_CI_W | WUBRG_CI_R, union));
    assert!(!is_card_ci_legal(WUBRG_CI_B, union));

    assert!(is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: true,
        disable_standard_banlist: false,
        in_unban_allowlist: false,
        in_extra_banlist: false,
    }));
    assert!(!is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: true,
        disable_standard_banlist: false,
        in_unban_allowlist: true,
        in_extra_banlist: false,
    }));
    assert!(is_card_effectively_banned_pure(CardBanMembership {
        in_standard_banlist: false,
        disable_standard_banlist: true,
        in_unban_allowlist: true,
        in_extra_banlist: true,
    }));
}
