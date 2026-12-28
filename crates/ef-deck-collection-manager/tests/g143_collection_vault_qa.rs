//! G143.7 QA suite for `ef-deck-collection-manager`.
//!
//! Covers collection vault JSON persistence round-trips, duplicate-protection
//! vault progress conservation, wildcard crafting balance invariants, starter
//! deck floor enforcement, and deterministic digests.

#![forbid(unsafe_code)]

use ef_deck_collection_manager::{
    COMMANDER_SINGLETON_CAP, CONSTRUCTED_PLAYSET_CAP, CardRarityTier, Collection,
    CollectionCardProvenance, DeckCapMode, DeckCard, DeckCollectionManager, DeckDraft,
    StarterDeckFloorError, VAULT_PROGRESS_MYTHIC, VAULT_PROGRESS_RARE, VaultDeck, WildcardBalances,
    WildcardCraftError, apply_copy_with_vault_pure, can_stake_or_trade, craft_with_wildcards,
};

#[test]
fn duplicate_protection_and_wildcard_crafting_conserve_balances() {
    // Constructed cap = 4: adding 3 to 3 yields (4, 2 excess, +2*rare progress).
    let (owned, excess, vault) =
        apply_copy_with_vault_pure(3, 3, CONSTRUCTED_PLAYSET_CAP, 10, VAULT_PROGRESS_RARE);
    assert_eq!(owned, 4);
    assert_eq!(excess, 2);
    assert_eq!(vault, 10 + 2 * VAULT_PROGRESS_RARE);

    // Commander singleton cap = 1: adding 2 to 1 yields (1, 2 excess, +2*mythic progress).
    let (owned_cmd, excess_cmd, vault_cmd) =
        apply_copy_with_vault_pure(1, 2, COMMANDER_SINGLETON_CAP, 0, VAULT_PROGRESS_MYTHIC);
    assert_eq!(owned_cmd, 1);
    assert_eq!(excess_cmd, 2);
    assert_eq!(vault_cmd, 2 * VAULT_PROGRESS_MYTHIC);

    // Wildcard crafting fails closed on insufficient balance and copy cap.
    let mut empty = WildcardBalances::default();
    assert!(matches!(
        craft_with_wildcards(
            &mut empty,
            CardRarityTier::Rare,
            100,
            0,
            1,
            DeckCapMode::ConstructedPlayset
        ),
        Err(WildcardCraftError::InsufficientWildcards { .. })
    ));

    let mut balances = WildcardBalances {
        common: 2,
        uncommon: 1,
        rare: 1,
        mythic: 0,
    };
    let (after_owned, after_bal) = craft_with_wildcards(
        &mut balances,
        CardRarityTier::Rare,
        101,
        0,
        1,
        DeckCapMode::CommanderSingleton,
    )
    .expect("craft rare");
    assert_eq!(after_bal.rare, 0);
    assert_eq!(after_owned, 1);

    let mut cap_bal = WildcardBalances {
        common: 0,
        uncommon: 0,
        rare: 2,
        mythic: 0,
    };
    assert!(matches!(
        craft_with_wildcards(
            &mut cap_bal,
            CardRarityTier::Rare,
            101,
            1,
            1,
            DeckCapMode::CommanderSingleton
        ),
        Err(WildcardCraftError::PlaysetCapExceeded { .. })
    ));
    // Failed craft must not mutate balances.
    assert_eq!(cap_bal.rare, 2);
}

#[test]
fn vault_persistence_roundtrip_digest_and_starter_provenance_lock() {
    let mut manager = DeckCollectionManager::new();
    let id = manager
        .create_deck(DeckDraft::commander("Vault Audit"))
        .expect("create deck")
        .id
        .clone();
    manager.set_collection_card("Sol Ring", 2, None);
    let before_digest = manager.digest();

    let json = manager.to_json().expect("serialize vault");
    let restored = DeckCollectionManager::from_json(&json).expect("deserialize vault");
    assert_eq!(restored.digest(), before_digest);
    assert_eq!(restored.deck_count(), 1);
    assert_eq!(
        restored.get_deck(&id).expect("deck exists").name,
        "Vault Audit"
    );

    // Malformed JSON fails closed.
    assert!(DeckCollectionManager::from_json("{not json").is_err());

    // Starter deck provenance forbids staking/trading and guards the 1-deck floor.
    let starter = VaultDeck {
        id: "starter-1".to_owned(),
        name: "Starter".to_owned(),
        format: "commander".to_owned(),
        description: String::new(),
        commanders: vec![DeckCard::new("Cmdr", 1, 3)],
        mainboard: vec![DeckCard::new("Sol Ring", 1, 2)],
        sideboard: Vec::new(),
        tags: Default::default(),
        favorite: false,
        revision: 1,
        updated_seq: 1,
    };
    let mut col = Collection::new();
    col.set_owned("Cmdr", 1, None);
    col.set_owned("Sol Ring", 1, None);

    assert!(matches!(
        can_stake_or_trade(
            &col,
            "Sol Ring",
            1,
            CollectionCardProvenance::SoulboundStarter,
            std::slice::from_ref(&starter)
        ),
        Err(StarterDeckFloorError::SoulboundCardProtected { .. })
    ));
    assert!(matches!(
        can_stake_or_trade(
            &col,
            "Sol Ring",
            1,
            CollectionCardProvenance::EarnedTradable,
            std::slice::from_ref(&starter)
        ),
        Err(StarterDeckFloorError::FloorViolation { .. })
    ));

    // Owning a spare copy preserves the starter floor and permits transfer.
    col.set_owned("Sol Ring", 2, None);
    assert!(
        can_stake_or_trade(
            &col,
            "Sol Ring",
            1,
            CollectionCardProvenance::EarnedTradable,
            &[starter]
        )
        .is_ok()
    );
}
