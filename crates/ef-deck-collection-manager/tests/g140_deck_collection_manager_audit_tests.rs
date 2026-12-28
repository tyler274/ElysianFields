#![forbid(unsafe_code)]
//! Regression tests for `ef-deck-collection-manager` audit findings.

use ef_deck_collection_manager::{
    Collection, DeckCard, DeckCollectionManager, DeckDraft, ShoppingListFormat, VaultDeck,
    check_ownership_gap, export_shopping_list,
};

#[test]
fn vault_deck_and_collection_counts_saturate_instead_of_overflowing() {
    let deck = VaultDeck {
        id: "deck-overflow".to_string(),
        name: "Extreme Quantities".to_string(),
        format: "commander".to_string(),
        description: String::new(),
        commanders: vec![DeckCard::new("Cmdr", u32::MAX, 4)],
        mainboard: vec![
            DeckCard::land("Forest", u32::MAX, [], true),
            DeckCard::land("Island", 10, [], true),
        ],
        sideboard: vec![DeckCard::new("Side", 5, 2)],
        tags: Default::default(),
        favorite: false,
        revision: 1,
        updated_seq: 1,
    };
    assert_eq!(deck.playable_card_count(), u32::MAX);
    assert_eq!(deck.total_card_count(), u32::MAX);
    assert_eq!(deck.land_count(), u32::MAX);

    let mut collection = Collection::new();
    collection.set_owned("Forest", u32::MAX, None);
    collection.set_owned("Island", 42, None);
    assert_eq!(collection.total_copies(), u32::MAX);
}

#[test]
fn csv_shopping_list_escapes_carriage_returns() {
    let deck = VaultDeck {
        id: "deck-csv".to_string(),
        name: "CSV Test".to_string(),
        format: "commander".to_string(),
        description: String::new(),
        commanders: vec![DeckCard::new("Line\rBreak", 1, 3)],
        mainboard: Vec::new(),
        sideboard: Vec::new(),
        tags: Default::default(),
        favorite: false,
        revision: 1,
        updated_seq: 1,
    };
    let report = check_ownership_gap(&deck, &Collection::new());
    let csv = export_shopping_list(&report, ShoppingListFormat::Csv);
    assert!(csv.contains("\"Line\rBreak\""));
}

#[test]
fn from_json_advances_next_deck_seq_past_existing_deck_ids() {
    let stale_json = r#"{
        "decks": {
            "deck-0001": {
                "id": "deck-0001",
                "name": "Existing Starter",
                "format": "commander",
                "description": "",
                "commanders": [],
                "mainboard": [],
                "sideboard": [],
                "tags": [],
                "favorite": false,
                "revision": 1,
                "updated_seq": 1
            }
        },
        "collection": { "entries": {} },
        "next_deck_seq": 1,
        "revision": 1
    }"#;
    let mut manager = DeckCollectionManager::from_json(stale_json).expect("deserializes");
    let created_id = manager
        .create_deck(DeckDraft::commander("New Deck"))
        .expect("creates new deck")
        .id
        .clone();
    assert_eq!(created_id, "deck-0002");
    assert_eq!(manager.deck_count(), 2);
    assert_eq!(
        manager
            .get_deck("deck-0001")
            .expect("original preserved")
            .name,
        "Existing Starter"
    );
}
