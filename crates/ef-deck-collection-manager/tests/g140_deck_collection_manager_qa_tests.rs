#![forbid(unsafe_code)]

use ef_deck_collection_manager::{
    AnteWagerEligibility, COMMANDER_SINGLETON_CAP, CONSTRUCTED_PLAYSET_CAP, CardRarityTier,
    Collection, CollectionCardProvenance, CollectionSearchFilter, CollectionTransferAction,
    DeckCapMode, DeckCard, DeckCollectionManager, DeckDraft, FilterableCardRecord,
    MAX_FILTER_MANA_VALUE, MAX_FILTER_SET_CODE_LEN, MIN_LEGAL_STARTER_DECK_FLOOR, ShowcaseReport,
    StarterDeckFloorError, StarterDeckRecord, StarterVault, VAULT_PROGRESS_COMMON,
    VAULT_PROGRESS_MYTHIC, VaultCheckoutError, WUBRG_CI_MASK_MAX, WildcardBalances,
    WildcardCraftError, apply_copy_with_vault_pure, check_ante_wager_eligibility,
    craft_with_wildcards, filter_collection_records, showcase_deck_collection_manager,
    showcase_deck_collection_manager_json,
};

#[test]
fn collection_ownership_caps_wildcard_conservation_and_filter_bounds() {
    let (owned_c, dup_c, vault_c) = apply_copy_with_vault_pure(
        3,
        4,
        CONSTRUCTED_PLAYSET_CAP,
        0,
        CardRarityTier::Common.vault_progress_per_dup(),
    );
    assert_eq!(owned_c, CONSTRUCTED_PLAYSET_CAP);
    assert_eq!(dup_c, 3);
    assert_eq!(vault_c, 3 * VAULT_PROGRESS_COMMON);

    let (owned_s, dup_s, vault_s) = apply_copy_with_vault_pure(
        1,
        2,
        COMMANDER_SINGLETON_CAP,
        10,
        CardRarityTier::Mythic.vault_progress_per_dup(),
    );
    assert_eq!(owned_s, COMMANDER_SINGLETON_CAP);
    assert_eq!(dup_s, 2);
    assert_eq!(vault_s, 10 + 2 * VAULT_PROGRESS_MYTHIC);

    let mut balances = WildcardBalances {
        common: 8,
        uncommon: 4,
        rare: 1,
        mythic: 2,
    };
    let total_before = balances.total();
    let (after_owned, after_bal) = craft_with_wildcards(
        &mut balances,
        CardRarityTier::Common,
        10,
        2,
        2,
        DeckCapMode::ConstructedPlayset,
    )
    .expect("valid craft within playset cap");
    assert_eq!(after_owned, 4);
    assert_eq!(after_bal.common, 6);
    assert_eq!(after_bal.total() + 2, total_before);

    let snap = balances;
    assert_eq!(
        craft_with_wildcards(
            &mut balances,
            CardRarityTier::Mythic,
            11,
            1,
            1,
            DeckCapMode::CommanderSingleton,
        ),
        Err(WildcardCraftError::PlaysetCapExceeded {
            card_id: 11,
            owned: 1,
            requested: 1,
            cap: COMMANDER_SINGLETON_CAP,
        })
    );
    assert_eq!(balances, snap);

    assert_eq!(
        craft_with_wildcards(
            &mut balances,
            CardRarityTier::Rare,
            12,
            0,
            2,
            DeckCapMode::ConstructedPlayset,
        ),
        Err(WildcardCraftError::InsufficientWildcards {
            rarity: CardRarityTier::Rare,
            available: 1,
            required: 2,
        })
    );
    assert_eq!(balances, snap);

    let records = vec![
        FilterableCardRecord {
            card_id: 1,
            mana_value: 2,
            color_identity_mask: 0b00_0011,
            rarity: CardRarityTier::Rare,
            set_code: "SET".to_owned(),
        },
        FilterableCardRecord {
            card_id: 2,
            mana_value: 4,
            color_identity_mask: 0b00_0100,
            rarity: CardRarityTier::Rare,
            set_code: "SET".to_owned(),
        },
        FilterableCardRecord {
            card_id: 3,
            mana_value: 1,
            color_identity_mask: 0b00_0001,
            rarity: CardRarityTier::Rare,
            set_code: "set".to_owned(),
        },
    ];
    let ok_filter = CollectionSearchFilter {
        min_mv: 1,
        max_mv: 3,
        allowed_ci_mask: 0b00_0011,
        rarity: Some(CardRarityTier::Rare),
        set_code: Some("SET".to_owned()),
    };
    assert_eq!(
        filter_collection_records(&records, &ok_filter),
        Ok(vec![1, 3])
    );

    let bad_ci = CollectionSearchFilter {
        allowed_ci_mask: WUBRG_CI_MASK_MAX + 1,
        ..ok_filter.clone()
    };
    assert_eq!(
        filter_collection_records(&records, &bad_ci),
        Err(WildcardCraftError::InvalidColorIdentityMask {
            mask: WUBRG_CI_MASK_MAX + 1,
        })
    );

    let bad_mv = CollectionSearchFilter {
        min_mv: MAX_FILTER_MANA_VALUE + 1,
        max_mv: MAX_FILTER_MANA_VALUE + 2,
        ..ok_filter.clone()
    };
    assert!(matches!(
        filter_collection_records(&records, &bad_mv),
        Err(WildcardCraftError::InvalidManaValueRange { .. })
    ));

    let bad_len = CollectionSearchFilter {
        set_code: Some("X".repeat(MAX_FILTER_SET_CODE_LEN + 1)),
        ..ok_filter.clone()
    };
    assert!(matches!(
        filter_collection_records(&records, &bad_len),
        Err(WildcardCraftError::InvalidSetCodeLength { .. })
    ));

    let bad_ascii = CollectionSearchFilter {
        set_code: Some("A\u{00e9}".to_owned()),
        ..ok_filter
    };
    assert_eq!(
        filter_collection_records(&records, &bad_ascii),
        Err(WildcardCraftError::SetCodeNotAscii)
    );
}

#[test]
fn starter_deck_non_loss_floor_sticky_soulbound_and_vault_immutability() {
    let mut mgr = DeckCollectionManager::new();
    let mut draft = DeckDraft::commander("Core Vanguard");
    draft.commanders.push(DeckCard::new("Vanguard Lead", 1, 3));
    draft.mainboard.push(DeckCard::land("Plains", 12, [], true));
    draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
    let starter = mgr.create_deck(draft).expect("create starter").clone();

    let mut collection = Collection::new();
    collection.add_copies_with_provenance(
        "Vanguard Lead",
        1,
        CollectionCardProvenance::SoulboundStarter,
    );
    collection.add_copies_with_provenance("Plains", 12, CollectionCardProvenance::SoulboundStarter);
    collection.add_copies_with_provenance("Sol Ring", 1, CollectionCardProvenance::EarnedTradable);

    for action in [
        CollectionTransferAction::AnteWager,
        CollectionTransferAction::Trade,
        CollectionTransferAction::Theft,
        CollectionTransferAction::BetrayalDrop,
        CollectionTransferAction::RaidWipeDrop,
        CollectionTransferAction::Sacrifice,
    ] {
        assert!(!CollectionCardProvenance::SoulboundStarter.allows_action(action));
    }

    collection.set_provenance("Vanguard Lead", CollectionCardProvenance::EarnedTradable);
    assert_eq!(
        collection.provenance("Vanguard Lead"),
        CollectionCardProvenance::SoulboundStarter
    );

    assert_eq!(
        collection.can_stake_or_trade("Vanguard Lead", 1, std::slice::from_ref(&starter)),
        Err(StarterDeckFloorError::SoulboundCardProtected {
            card_name: "Vanguard Lead".to_owned(),
        })
    );
    assert_eq!(
        collection.can_stake_or_trade("Sol Ring", 1, std::slice::from_ref(&starter)),
        Err(StarterDeckFloorError::FloorViolation {
            remaining_legal_starter_decks: 0,
        })
    );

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

    let mut vault = StarterVault::default();
    assert!(!vault.meets_playable_floor());
    assert!(vault.register_starter(StarterDeckRecord {
        deck_id: "starter-wu-01".to_owned(),
        name: "Azure Ward".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    assert!(vault.meets_playable_floor());
    assert_eq!(vault.len(), 1);
    assert_eq!(
        vault.attempt_remove_starter("starter-wu-01"),
        Err(VaultCheckoutError::StarterVaultImmutable {
            deck_id: "starter-wu-01".to_owned(),
        })
    );

    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::EarnedTradable,
            true,
            MIN_LEGAL_STARTER_DECK_FLOOR + 1,
        ),
        AnteWagerEligibility::BlockedPermanentDesign
    );
    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::SoulboundStarter,
            false,
            MIN_LEGAL_STARTER_DECK_FLOOR + 1,
        ),
        AnteWagerEligibility::BlockedSoulboundStarter
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, false, 0),
        AnteWagerEligibility::BlockedStarterFloor
    );
    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::EarnedTradable,
            false,
            MIN_LEGAL_STARTER_DECK_FLOOR,
        ),
        AnteWagerEligibility::Eligible
    );
}

#[test]
fn deck_lifecycle_slot_crud_determinism_and_showcase_json_roundtrip() {
    let run_lifecycle = || {
        let mut mgr = DeckCollectionManager::new();
        mgr.set_collection_card("Sol Ring", 1, Some(150));
        mgr.add_collection_copies("Plains", 10);

        let mut draft = DeckDraft::commander("Express Slot Alpha");
        draft.commanders.push(DeckCard::new("Lead Captain", 1, 3));
        draft.mainboard.push(DeckCard::new("Sol Ring", 1, 1));
        draft.mainboard.push(DeckCard::land("Plains", 10, [], true));
        let id = mgr.create_deck(draft).expect("create").id.clone();

        mgr.add_tag(&id, "control").expect("add tag");
        let fav = mgr.toggle_favorite(&id).expect("toggle fav");
        assert!(fav);

        let cloned_id = mgr
            .clone_deck(&id, Some("Express Slot Beta"))
            .expect("clone");
        assert_eq!(mgr.deck_count(), 2);

        let gap = mgr.check_deck_ownership(&id).expect("gap report");
        assert_eq!(gap.total_missing, 1);
        assert_eq!(gap.total_required, 12);
        assert_eq!(gap.total_owned, 11);

        let _ = mgr.remove_tag(&id, "control").expect("remove tag");
        let _ = mgr.delete_deck(&cloned_id).expect("delete clone");
        assert_eq!(mgr.deck_count(), 1);
        mgr
    };

    let mgr_a = run_lifecycle();
    let mgr_b = run_lifecycle();
    assert_eq!(mgr_a.digest(), mgr_b.digest());

    let json = mgr_a.to_json().expect("serialize manager");
    assert!(json.is_ascii());
    let restored = DeckCollectionManager::from_json(&json).expect("deserialize manager");
    assert_eq!(restored.digest(), mgr_a.digest());
    assert_eq!(restored.deck_count(), mgr_a.deck_count());

    let report_a = showcase_deck_collection_manager();
    let report_b = showcase_deck_collection_manager();
    assert_eq!(report_a, report_b);
    assert!(report_a.json_roundtrip_ok);
    assert_ne!(report_a.vault_digest, 0);
    assert!(report_a.deck_count >= 1);

    let report_json = showcase_deck_collection_manager_json();
    assert!(report_json.is_ascii());
    let report_back: ShowcaseReport =
        serde_json::from_str(&report_json).expect("deserialize showcase");
    assert_eq!(report_back, report_a);
}
