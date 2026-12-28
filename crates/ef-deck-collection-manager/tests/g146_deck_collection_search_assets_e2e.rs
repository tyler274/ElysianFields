//! G146.43 E2E tests for `ef-deck-collection-manager`.
//!
//! Covers control/invisible/bidi sanitization in vault metadata, tags, and
//! design/material keys, unloseable starter-deck and learned-design
//! preservation across failed/betrayed extractions, and wildcard/vault
//! conservation without overflow or cap violation.

#![forbid(unsafe_code)]

use ef_deck_collection_manager::{
    AnteWagerEligibility, CardRarityTier, Collection, CollectionCardProvenance,
    CollectionSearchFilter, DeckCapMode, DeckCard, DeckCollectionManager, DeckDraft,
    ExtractionOutcome, GemDesignCategory, LapidaryStashAccount, LearnedGemDesign, ManagerError,
    StarterDeckRecord, VAULT_PROGRESS_RARE, WildcardBalances, WildcardCraftError,
    apply_copy_with_vault_pure, check_ante_wager_eligibility, craft_with_wildcards,
    normalize_card_name, validate_search_filter,
};

#[test]
fn metadata_tags_and_keys_strip_control_and_bidi_chars() {
    let mut mgr = DeckCollectionManager::new();

    let mut only_invisible = DeckDraft::commander("\u{200B}\u{202E}\x00\x1b");
    only_invisible
        .mainboard
        .push(DeckCard::new("Sol Ring", 1, 1));
    assert_eq!(
        mgr.create_deck(only_invisible),
        Err(ManagerError::EmptyDeckName)
    );

    let mut bad_format = DeckDraft::commander("Valid Deck");
    bad_format.format = "\u{FEFF}\u{2066}\x07".to_owned();
    assert_eq!(mgr.create_deck(bad_format), Err(ManagerError::EmptyFormat));

    let mut draft = DeckDraft::commander("\u{202E}Azorius\u{200B} Blink\x00");
    draft.format = " \u{200F}Commander\x1f ".to_owned();
    draft.tags.insert("\u{200B}\u{202A}".to_owned());
    draft.tags.insert(" \u{202E}Control\u{FEFF} ".to_owned());
    draft.commanders.push(DeckCard::new("Brago", 1, 4));
    let id = mgr
        .create_deck(draft)
        .expect("create sanitized deck")
        .id
        .clone();

    let stored = mgr.get_deck(&id).expect("stored deck");
    assert_eq!(stored.name, "Azorius Blink");
    assert_eq!(stored.format, "commander");
    assert_eq!(stored.tags.len(), 1);
    assert!(stored.tags.contains("control"));
    assert_eq!(
        mgr.add_tag(&id, "\u{200B}\u{202E}"),
        Err(ManagerError::EmptyTag)
    );

    let clone_id = mgr
        .clone_deck(&id, Some("\u{200B}\u{202E}"))
        .expect("clone falls back on sanitized empty name");
    assert_eq!(
        mgr.get_deck(&clone_id).expect("cloned").name,
        "Azorius Blink (Copy)"
    );

    assert_eq!(
        normalize_card_name("\u{202E}Sol\u{200B} Ring\x07"),
        "sol ring"
    );
}

#[test]
fn starters_learned_designs_and_vault_overflow_are_strictly_preserved() {
    let mut account = LapidaryStashAccount::default();
    assert!(account.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "\u{200B}starter-wu\u{202E}".to_owned(),
        name: "WU Starter".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    // Normalized duplicate with invisible chars must not insert a second entry.
    assert!(!account.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "STARTER-WU".to_owned(),
        name: "Duplicate".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    assert_eq!(account.starter_vault.len(), 1);
    assert!(
        account
            .starter_vault
            .attempt_remove_starter("starter-wu")
            .is_err()
    );

    assert!(account.design_registry.learn_design(LearnedGemDesign {
        design_id: "\u{FEFF}gemcad-brilliant\x00".to_owned(),
        name: "Standard Brilliant".to_owned(),
        category: GemDesignCategory::GemCad,
        affects_competitive_stats: true,
    }));
    assert!(!account.design_registry.learn_design(LearnedGemDesign {
        design_id: "gemcad-brilliant".to_owned(),
        name: "Dup".to_owned(),
        category: GemDesignCategory::GemCad,
        affects_competitive_stats: true,
    }));
    assert!(account.design_registry.contains("gemcad-brilliant"));
    assert!(!account.design_registry.all()[0].affects_competitive_stats);

    account.loot_to_satchel("\u{200B}garnet-rough\u{202E}", 5);
    let ok_checkout = account.checkout_raid(ExtractionOutcome::Succeeded);
    assert_eq!(ok_checkout.banked_units_added, 5);
    assert_eq!(account.banked_qty("garnet-rough"), 5);

    account.loot_to_satchel("garnet-rough", 9);
    let failed = account.checkout_raid(ExtractionOutcome::Failed);
    assert_eq!(failed.pending_units_lost, 9);
    assert_eq!(account.banked_qty("garnet-rough"), 5);
    assert_eq!(account.pending_qty("garnet-rough"), 0);
    assert_eq!(account.starter_vault.len(), 1);
    assert_eq!(account.design_registry.len(), 1);

    account.loot_to_satchel("opal-raw", 3);
    let betrayed = account.checkout_raid(ExtractionOutcome::Betrayed);
    assert_eq!(betrayed.pending_units_lost, 3);
    assert_eq!(account.starter_vault.len(), 1);
    assert_eq!(account.design_registry.len(), 1);

    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::SoulboundStarter, false, 2),
        AnteWagerEligibility::BlockedSoulboundStarter
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, true, 2),
        AnteWagerEligibility::BlockedPermanentDesign
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, false, 0),
        AnteWagerEligibility::BlockedStarterFloor
    );

    let mut collection = Collection::new();
    collection.add_copies_with_provenance(
        "Command Tower",
        1,
        CollectionCardProvenance::SoulboundStarter,
    );
    collection.set_provenance("Command Tower", CollectionCardProvenance::EarnedTradable);
    assert_eq!(
        collection.provenance("Command Tower"),
        CollectionCardProvenance::SoulboundStarter
    );

    // Duplicate vault overflow clamps cleanly without u32 overflow.
    let (owned_after, overflow, vault_after) =
        apply_copy_with_vault_pure(4, 3, 4, u32::MAX - 5, VAULT_PROGRESS_RARE);
    assert_eq!(owned_after, 4);
    assert_eq!(overflow, 3);
    assert_eq!(vault_after, u32::MAX);

    let mut balances = WildcardBalances {
        common: 2,
        uncommon: 1,
        rare: 1,
        mythic: 0,
    };
    assert!(matches!(
        craft_with_wildcards(
            &mut balances,
            CardRarityTier::Rare,
            101,
            3,
            2,
            DeckCapMode::ConstructedPlayset
        ),
        Err(WildcardCraftError::PlaysetCapExceeded { .. })
    ));
    assert_eq!(balances.rare, 1);

    assert!(
        validate_search_filter(&CollectionSearchFilter {
            min_mv: 0,
            max_mv: 7,
            allowed_ci_mask: 0b00111,
            rarity: Some(CardRarityTier::Rare),
            set_code: Some("HSS".to_owned()),
        })
        .is_ok()
    );
    assert!(matches!(
        validate_search_filter(&CollectionSearchFilter {
            min_mv: 0,
            max_mv: 7,
            allowed_ci_mask: 0b10_0000,
            rarity: None,
            set_code: None,
        }),
        Err(WildcardCraftError::InvalidColorIdentityMask { .. })
    ));
}
