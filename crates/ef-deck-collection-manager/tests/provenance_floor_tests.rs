use ef_deck_collection_manager::{
    Collection, CollectionCardProvenance, CollectionTransferAction, DeckCard,
    DeckCollectionManager, DeckDraft, StarterDeckFloorError,
};

fn build_starter_deck(
    mgr: &mut DeckCollectionManager,
    name: &str,
) -> ef_deck_collection_manager::VaultDeck {
    let mut draft = DeckDraft::commander(name);
    draft
        .commanders
        .push(DeckCard::new("Starter Captain", 1, 3));
    draft.mainboard.push(DeckCard::land("Plains", 10, [], true));
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    mgr.create_deck(draft).expect("create starter deck").clone()
}

#[test]
fn soulbound_starter_cards_are_immune_to_all_transfer_actions() {
    let p = CollectionCardProvenance::SoulboundStarter;
    assert!(p.is_soulbound());
    assert!(!p.is_transferable());
    assert!(!p.is_forged());
    for action in [
        CollectionTransferAction::AnteWager,
        CollectionTransferAction::Trade,
        CollectionTransferAction::Theft,
        CollectionTransferAction::BetrayalDrop,
        CollectionTransferAction::RaidWipeDrop,
        CollectionTransferAction::Sacrifice,
    ] {
        assert!(!p.allows_action(action));
    }

    assert!(CollectionCardProvenance::EarnedTradable.is_transferable());
    assert!(CollectionCardProvenance::ForgedVariant.is_forged());
    assert!(CollectionCardProvenance::ForgedVariant.is_transferable());
}

#[test]
fn collection_floor_protects_last_legal_starter_deck_and_sticky_soulbound() {
    let mut mgr = DeckCollectionManager::new();
    let starter = build_starter_deck(&mut mgr, "Core Starter");

    let mut collection = Collection::new();
    collection.add_copies_with_provenance(
        "Starter Captain",
        1,
        CollectionCardProvenance::SoulboundStarter,
    );
    collection.add_copies_with_provenance("Plains", 10, CollectionCardProvenance::SoulboundStarter);
    collection.add_copies_with_provenance("Sol Ring", 1, CollectionCardProvenance::EarnedTradable);
    collection.add_copies_with_provenance(
        "Extra Relic",
        1,
        CollectionCardProvenance::ForgedVariant,
    );

    assert_eq!(
        collection.legal_starter_deck_count(std::slice::from_ref(&starter)),
        1
    );

    // Sticky soulbound tag cannot be downgraded.
    collection.set_provenance("Starter Captain", CollectionCardProvenance::EarnedTradable);
    assert_eq!(
        collection.provenance("Starter Captain"),
        CollectionCardProvenance::SoulboundStarter
    );

    // Soulbound card can never be staked or traded.
    assert_eq!(
        collection.can_stake_or_trade("Starter Captain", 1, std::slice::from_ref(&starter)),
        Err(StarterDeckFloorError::SoulboundCardProtected {
            card_name: "Starter Captain".to_owned(),
        })
    );

    // Even an EarnedTradable card cannot be staked if removing it drops legal starter decks to 0.
    assert_eq!(
        collection.can_stake_or_trade("Sol Ring", 1, std::slice::from_ref(&starter)),
        Err(StarterDeckFloorError::FloorViolation {
            remaining_legal_starter_decks: 0,
        })
    );

    // Extra card outside the starter deck is safe to stake/trade.
    assert_eq!(
        collection.can_stake_or_trade("Extra Relic", 1, std::slice::from_ref(&starter)),
        Ok(())
    );

    // Earning a duplicate Sol Ring makes 1 copy tradable while keeping 1 legal starter deck intact.
    collection.add_copies_with_provenance("Sol Ring", 1, CollectionCardProvenance::EarnedTradable);
    assert_eq!(
        collection.can_stake_or_trade("Sol Ring", 1, std::slice::from_ref(&starter)),
        Ok(())
    );
    assert_eq!(
        collection.can_stake_or_trade("Sol Ring", 2, &[starter]),
        Err(StarterDeckFloorError::FloorViolation {
            remaining_legal_starter_decks: 0,
        })
    );
}
