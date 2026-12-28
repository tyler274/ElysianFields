#![forbid(unsafe_code)]
//! Wave G141.25 QA suite for `ef-deck-collection-manager`.
//!
//! Covers:
//! - Duplicate-protection vault progress and wildcard crafting balance conservation
//! - Collection search filter bounds (`min_mv`/`max_mv`, 5-bit CI mask, ASCII set code)
//! - Unloseable starter-deck vault immutability and playable floor checks
//! - Strictly append-only permanent learned gem designs and raid-satchel checkout invariants
//! - Deterministic FNV-1a digest stability across identical account histories

use ef_deck_collection_manager::{
    AnteWagerEligibility, COMMANDER_SINGLETON_CAP, CONSTRUCTED_PLAYSET_CAP, CardRarityTier,
    CollectionCardProvenance, CollectionSearchFilter, CollectionTransferAction, DeckCapMode,
    ExtractionOutcome, FilterableCardRecord, GemDesignCategory, LapidaryStashAccount,
    LearnedGemDesign, MAX_FILTER_MANA_VALUE, MAX_FILTER_SET_CODE_LEN, StarterDeckRecord,
    VAULT_PROGRESS_MYTHIC, VaultCheckoutError, WUBRG_CI_MASK_MAX, WildcardBalances,
    WildcardCraftError, apply_copy_with_vault_pure, check_ante_wager_eligibility,
    craft_with_wildcards, filter_collection_records, validate_search_filter,
};

#[test]
fn wildcard_crafting_and_vault_overflow_conserve_balances() {
    // Excess copies cap at 4 (constructed) and credit vault progress with saturating math.
    let (owned, overflow, vault) =
        apply_copy_with_vault_pure(3, 4, CONSTRUCTED_PLAYSET_CAP, 10, VAULT_PROGRESS_MYTHIC);
    assert_eq!(owned, 4);
    assert_eq!(overflow, 3);
    assert_eq!(vault, 10 + 3 * VAULT_PROGRESS_MYTHIC);

    let (_, _, sat_vault) = apply_copy_with_vault_pure(
        4,
        2,
        CONSTRUCTED_PLAYSET_CAP,
        u32::MAX - 5,
        VAULT_PROGRESS_MYTHIC,
    );
    assert_eq!(sat_vault, u32::MAX);

    let mut balances = WildcardBalances {
        common: 2,
        uncommon: 1,
        rare: 1,
        mythic: 1,
    };
    let initial_total = balances.total();

    // Insufficient rare balance fails closed without mutating balances.
    let err = craft_with_wildcards(
        &mut balances,
        CardRarityTier::Rare,
        101,
        0,
        2,
        DeckCapMode::ConstructedPlayset,
    );
    assert_eq!(
        err,
        Err(WildcardCraftError::InsufficientWildcards {
            rarity: CardRarityTier::Rare,
            available: 1,
            required: 2,
        })
    );
    assert_eq!(balances.total(), initial_total);

    // Commander singleton cap fails closed without mutating balances.
    let cap_err = craft_with_wildcards(
        &mut balances,
        CardRarityTier::Mythic,
        202,
        1,
        1,
        DeckCapMode::CommanderSingleton,
    );
    assert_eq!(
        cap_err,
        Err(WildcardCraftError::PlaysetCapExceeded {
            card_id: 202,
            owned: 1,
            requested: 1,
            cap: COMMANDER_SINGLETON_CAP,
        })
    );
    assert_eq!(balances.total(), initial_total);

    // Valid craft decrements exactly craft_qty.
    let (new_owned, after) = craft_with_wildcards(
        &mut balances,
        CardRarityTier::Common,
        303,
        2,
        2,
        DeckCapMode::ConstructedPlayset,
    )
    .expect("valid common craft");
    assert_eq!(new_owned, 4);
    assert_eq!(after.common, 0);
    assert_eq!(after.total() + 2, initial_total);
}

#[test]
fn collection_search_filter_enforces_mv_ci_and_ascii_set_code_bounds() {
    let valid_filter = CollectionSearchFilter {
        min_mv: 1,
        max_mv: 4,
        allowed_ci_mask: 0b00011, // WU
        rarity: Some(CardRarityTier::Rare),
        set_code: Some("EFX".to_owned()),
    };
    assert_eq!(validate_search_filter(&valid_filter), Ok(()));

    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            min_mv: 5,
            max_mv: 3,
            ..valid_filter.clone()
        }),
        Err(WildcardCraftError::InvalidManaValueRange {
            min_mv: 5,
            max_mv: 3
        })
    ));
    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            max_mv: MAX_FILTER_MANA_VALUE + 1,
            ..valid_filter.clone()
        }),
        Err(WildcardCraftError::InvalidManaValueRange { .. })
    ));
    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            allowed_ci_mask: WUBRG_CI_MASK_MAX + 1,
            ..valid_filter.clone()
        }),
        Err(WildcardCraftError::InvalidColorIdentityMask { .. })
    ));
    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            set_code: Some("A".repeat(MAX_FILTER_SET_CODE_LEN + 1)),
            ..valid_filter.clone()
        }),
        Err(WildcardCraftError::InvalidSetCodeLength { .. })
    ));
    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            set_code: Some("".to_owned()),
            ..valid_filter.clone()
        }),
        Err(WildcardCraftError::InvalidSetCodeLength { len: 0 })
    ));
    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            set_code: Some("EF-1".to_owned()),
            ..valid_filter.clone()
        }),
        Err(WildcardCraftError::SetCodeNotAscii)
    ));

    let records = vec![
        FilterableCardRecord {
            card_id: 20,
            mana_value: 2,
            color_identity_mask: 0b00010, // U
            rarity: CardRarityTier::Rare,
            set_code: "efx".to_owned(),
        },
        FilterableCardRecord {
            card_id: 10,
            mana_value: 3,
            color_identity_mask: 0b00001, // W
            rarity: CardRarityTier::Rare,
            set_code: "EFX".to_owned(),
        },
        FilterableCardRecord {
            card_id: 30,
            mana_value: 2,
            color_identity_mask: 0b10000, // G (off-color)
            rarity: CardRarityTier::Rare,
            set_code: "EFX".to_owned(),
        },
        // Duplicate matching ID deduplicates cleanly in sorted order.
        FilterableCardRecord {
            card_id: 10,
            mana_value: 3,
            color_identity_mask: 0b00001,
            rarity: CardRarityTier::Rare,
            set_code: "EFX".to_owned(),
        },
    ];
    let ids = filter_collection_records(&records, &valid_filter).expect("filtered ids");
    assert_eq!(ids, vec![10, 20]);
}

#[test]
fn starter_vault_permanent_designs_and_raid_checkout_invariants_hold() {
    let mut acct_a = LapidaryStashAccount::default();
    assert!(!acct_a.starter_vault.meets_playable_floor());

    assert!(acct_a.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "Starter-WU".to_owned(),
        name: "Astral Shield".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    // Idempotent duplicate registration returns false.
    assert!(!acct_a.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "starter-wu".to_owned(),
        name: "Duplicate".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    assert!(acct_a.starter_vault.meets_playable_floor());
    assert_eq!(
        acct_a.starter_vault.attempt_remove_starter("Starter-WU"),
        Err(VaultCheckoutError::StarterVaultImmutable {
            deck_id: "Starter-WU".to_owned(),
        })
    );

    assert!(acct_a.design_registry.learn_design(LearnedGemDesign {
        design_id: "Essex-01".to_owned(),
        name: "Starlight Prism".to_owned(),
        category: GemDesignCategory::EssexCrystal,
        affects_competitive_stats: true, // forced to false by learn_design
    }));
    assert!(!acct_a.design_registry.all()[0].affects_competitive_stats);
    assert!(acct_a.design_registry.contains("essex-01"));

    // Successful raid banks pending materials.
    acct_a.loot_to_satchel("quartz", 5);
    let ok_report = acct_a.checkout_raid(ExtractionOutcome::Succeeded);
    assert_eq!(ok_report.banked_units_added, 5);
    assert_eq!(ok_report.pending_units_lost, 0);
    assert_eq!(acct_a.banked_qty("quartz"), 5);
    assert_eq!(acct_a.pending_qty("quartz"), 0);

    // Failed and betrayed raids lose ONLY pending loot; starters, designs, banked stay intact.
    acct_a.loot_to_satchel("sapphire", 3);
    let fail_report = acct_a.checkout_raid(ExtractionOutcome::Failed);
    assert_eq!(fail_report.banked_units_added, 0);
    assert_eq!(fail_report.pending_units_lost, 3);
    assert_eq!(fail_report.starter_decks_intact, 1);
    assert_eq!(fail_report.learned_designs_intact, 1);
    assert_eq!(acct_a.banked_qty("quartz"), 5);
    assert_eq!(acct_a.banked_qty("sapphire"), 0);

    acct_a.loot_to_satchel("ruby", 2);
    let betray_report = acct_a.checkout_raid(ExtractionOutcome::Betrayed);
    assert_eq!(betray_report.pending_units_lost, 2);
    assert_eq!(betray_report.starter_decks_intact, 1);
    assert_eq!(betray_report.learned_designs_intact, 1);
    assert_eq!(acct_a.completed_checkouts, 3);

    // Soulbound starter cards block every transfer action.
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

    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, true, 1),
        AnteWagerEligibility::BlockedPermanentDesign
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::SoulboundStarter, false, 1),
        AnteWagerEligibility::BlockedSoulboundStarter
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, false, 0),
        AnteWagerEligibility::BlockedStarterFloor
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, false, 1),
        AnteWagerEligibility::Eligible
    );

    // Identical state yields identical deterministic FNV-1a digest.
    let acct_b = acct_a.clone();
    assert_eq!(acct_a.digest_hex(), acct_b.digest_hex());
}
