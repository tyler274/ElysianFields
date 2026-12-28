#![forbid(unsafe_code)]
//! G146 starter-deck immunity, learned-design permanence, and Ante escrow
//! conservation E2E suite for `ef-lapidary-extraction`.

use ef_lapidary_extraction::{
    CardProvenance, IntaglioEscrowError, can_forfeit_deck_pure, is_card_stakeable_pure,
    validate_ante_stake_card,
};

#[test]
fn g146_starter_cards_and_floor_are_strictly_protected_from_ante_and_forfeit() {
    assert!(!is_card_stakeable_pure(CardProvenance::SoulboundStarter));
    assert!(is_card_stakeable_pure(CardProvenance::EarnedTradable));
    assert!(is_card_stakeable_pure(CardProvenance::ForgedVariant));
    assert!(matches!(
        validate_ante_stake_card(7, CardProvenance::SoulboundStarter, 1),
        Err(IntaglioEscrowError::StarterCardProtected { card_id: 7 })
    ));
    assert!(matches!(
        validate_ante_stake_card(8, CardProvenance::ForgedVariant, 0),
        Err(IntaglioEscrowError::StarterDeckFloorBreached { remaining_decks: 0 })
    ));
    assert!(validate_ante_stake_card(8, CardProvenance::ForgedVariant, 1).is_ok());

    assert!(!can_forfeit_deck_pure(true, 2));
    assert!(!can_forfeit_deck_pure(false, 0));
    assert!(can_forfeit_deck_pure(false, 1));
}
