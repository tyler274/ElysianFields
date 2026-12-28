#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-mtg-deckbuilder`:
//! Closed/Open decklist privacy enforcement, Partner 5-bit WUBRG color-identity
//! union legality, and Rule-0 decklist parsing/validation invariants.

use ef_mtg_deckbuilder::{
    DecklistViewerRole, DecklistVisibility, WUBRG_CI_B, WUBRG_CI_G, WUBRG_CI_MASK, WUBRG_CI_R,
    WUBRG_CI_U, WUBRG_CI_W, can_read_decklist, partner_ci_union,
};

#[test]
fn closed_decklist_privacy_allows_only_owner_and_host_validator() {
    for role in [
        DecklistViewerRole::Owner,
        DecklistViewerRole::HostValidator,
        DecklistViewerRole::Opponent,
        DecklistViewerRole::Spectator,
    ] {
        assert!(can_read_decklist(DecklistVisibility::Open, role));
        let closed_ok = can_read_decklist(DecklistVisibility::Closed, role);
        let expected = matches!(
            role,
            DecklistViewerRole::Owner | DecklistViewerRole::HostValidator
        );
        assert_eq!(closed_ok, expected, "role {role:?} under Closed");
    }
}

#[test]
fn partner_color_identity_union_is_symmetric_and_masked() {
    let wu = WUBRG_CI_W | WUBRG_CI_U;
    let br = WUBRG_CI_B | WUBRG_CI_R;
    assert_eq!(partner_ci_union(wu, Some(br)), wu | br);
    assert_eq!(partner_ci_union(br, Some(wu)), wu | br);
    assert_eq!(partner_ci_union(WUBRG_CI_G, None), WUBRG_CI_G);
    assert_eq!(partner_ci_union(0xFF, Some(0xFF)), WUBRG_CI_MASK);
}
