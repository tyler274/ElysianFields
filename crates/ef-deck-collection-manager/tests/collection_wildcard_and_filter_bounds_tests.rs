#![forbid(unsafe_code)]
//! Integration tests for playset/singleton caps, duplicate-protection vault
//! progress, wildcard crafting conservation, and deterministic filter bounds.

use ef_deck_collection_manager::{
    COLLECTION_WILDCARD_KANI_HARNESS_COUNT, COMMANDER_SINGLETON_CAP, CONSTRUCTED_PLAYSET_CAP,
    CardRarityTier, CollectionSearchFilter, DeckCapMode, FilterableCardRecord,
    VAULT_PROGRESS_MYTHIC, VAULT_PROGRESS_RARE, WildcardBalances, WildcardCraftError,
    apply_copy_with_vault_pure, craft_with_wildcards, filter_collection_records,
};

#[test]
fn playset_caps_duplicate_vault_progress_and_wildcard_conservation() {
    assert_eq!(COLLECTION_WILDCARD_KANI_HARNESS_COUNT, 2);

    // 4-copy constructed playset overflow routes to vault progress.
    let (owned, dup, vault) = apply_copy_with_vault_pure(
        3,
        3,
        CONSTRUCTED_PLAYSET_CAP,
        100,
        CardRarityTier::Rare.vault_progress_per_dup(),
    );
    assert_eq!(owned, 4);
    assert_eq!(dup, 2);
    assert_eq!(vault, 100 + 2 * VAULT_PROGRESS_RARE);

    // 1-copy Commander singleton overflow routes to vault progress.
    let (cmd_owned, cmd_dup, cmd_vault) = apply_copy_with_vault_pure(
        1,
        1,
        COMMANDER_SINGLETON_CAP,
        0,
        CardRarityTier::Mythic.vault_progress_per_dup(),
    );
    assert_eq!(cmd_owned, 1);
    assert_eq!(cmd_dup, 1);
    assert_eq!(cmd_vault, VAULT_PROGRESS_MYTHIC);

    let mut balances = WildcardBalances {
        common: 10,
        uncommon: 6,
        rare: 1,
        mythic: 2,
    };
    let before = balances.total();
    let (new_owned, after) = craft_with_wildcards(
        &mut balances,
        CardRarityTier::Uncommon,
        101,
        2,
        2,
        DeckCapMode::ConstructedPlayset,
    )
    .expect("valid wildcard craft");
    assert_eq!(new_owned, 4);
    assert_eq!(after.uncommon, 4);
    assert_eq!(after.total() + 2, before);

    // Insufficient wildcards fail closed with zero mutation.
    let snapshot = balances;
    assert_eq!(
        craft_with_wildcards(
            &mut balances,
            CardRarityTier::Rare,
            102,
            0,
            2,
            DeckCapMode::ConstructedPlayset
        ),
        Err(WildcardCraftError::InsufficientWildcards {
            rarity: CardRarityTier::Rare,
            available: 1,
            required: 2,
        })
    );
    assert_eq!(balances, snapshot);

    // Commander singleton cap blocks crafting a second copy.
    assert_eq!(
        craft_with_wildcards(
            &mut balances,
            CardRarityTier::Mythic,
            103,
            1,
            1,
            DeckCapMode::CommanderSingleton
        ),
        Err(WildcardCraftError::PlaysetCapExceeded {
            card_id: 103,
            owned: 1,
            requested: 1,
            cap: 1,
        })
    );
}

#[test]
fn deterministic_search_filter_enforces_mv_ci_rarity_and_set_bounds() {
    let records = vec![
        FilterableCardRecord {
            card_id: 30,
            mana_value: 2,
            color_identity_mask: 0b00010, // U
            rarity: CardRarityTier::Rare,
            set_code: "HSR1".to_owned(),
        },
        FilterableCardRecord {
            card_id: 10,
            mana_value: 3,
            color_identity_mask: 0b00011, // W/U
            rarity: CardRarityTier::Rare,
            set_code: "hsr1".to_owned(),
        },
        FilterableCardRecord {
            card_id: 20,
            mana_value: 2,
            color_identity_mask: 0b01000, // R (off-color)
            rarity: CardRarityTier::Rare,
            set_code: "HSR1".to_owned(),
        },
        FilterableCardRecord {
            card_id: 40,
            mana_value: 5,
            color_identity_mask: 0b00001, // W (mv too high)
            rarity: CardRarityTier::Rare,
            set_code: "HSR1".to_owned(),
        },
    ];

    let filter = CollectionSearchFilter {
        min_mv: 1,
        max_mv: 3,
        allowed_ci_mask: 0b00011, // W/U
        rarity: Some(CardRarityTier::Rare),
        set_code: Some("HSR1".to_owned()),
    };
    assert_eq!(
        filter_collection_records(&records, &filter),
        Ok(vec![10, 30])
    );

    let bad_ci = CollectionSearchFilter {
        allowed_ci_mask: 0b10_0000,
        ..filter.clone()
    };
    assert_eq!(
        filter_collection_records(&records, &bad_ci),
        Err(WildcardCraftError::InvalidColorIdentityMask { mask: 0b10_0000 })
    );

    let bad_mv = CollectionSearchFilter {
        min_mv: 5,
        max_mv: 2,
        ..filter.clone()
    };
    assert_eq!(
        filter_collection_records(&records, &bad_mv),
        Err(WildcardCraftError::InvalidManaValueRange {
            min_mv: 5,
            max_mv: 2,
        })
    );

    let bad_set = CollectionSearchFilter {
        set_code: Some("TOOLONGSET".to_owned()),
        ..filter
    };
    assert_eq!(
        filter_collection_records(&records, &bad_set),
        Err(WildcardCraftError::InvalidSetCodeLength { len: 10 })
    );
}
