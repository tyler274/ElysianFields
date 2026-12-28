//! E2E tests for `ef-deck-collection-manager`: Ante wager eligibility, soulbound
//! starter-deck floor protection, learned design permanence, and showcase determinism.

#![forbid(unsafe_code)]

use ef_deck_collection_manager::{
    AnteWagerEligibility, CollectionCardProvenance, MIN_LEGAL_STARTER_DECK_FLOOR,
    check_ante_wager_eligibility, showcase_deck_collection_manager,
};

#[test]
fn collection_ante_eligibility_protects_starters_designs_and_floor() {
    // Learned designs are NEVER wagerable under any provenance or deck count.
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, true, 5),
        AnteWagerEligibility::BlockedPermanentDesign
    );
    // Soulbound starter cards are ALWAYS blocked.
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::SoulboundStarter, false, 5),
        AnteWagerEligibility::BlockedSoulboundStarter
    );
    // Tradable cards are blocked if starter-deck floor would drop below minimum.
    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::EarnedTradable,
            false,
            MIN_LEGAL_STARTER_DECK_FLOOR - 1,
        ),
        AnteWagerEligibility::BlockedStarterFloor
    );
    // Tradable non-design card with starter floor satisfied is eligible under unanimous opt-in.
    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::EarnedTradable,
            false,
            MIN_LEGAL_STARTER_DECK_FLOOR,
        ),
        AnteWagerEligibility::Eligible
    );

    let report_a = showcase_deck_collection_manager();
    let report_b = showcase_deck_collection_manager();
    assert_eq!(report_a, report_b);
}
