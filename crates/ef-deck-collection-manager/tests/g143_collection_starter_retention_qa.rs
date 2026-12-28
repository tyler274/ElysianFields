#![forbid(unsafe_code)]

use ef_deck_collection_manager::{
    AnteWagerEligibility, Collection, CollectionCardProvenance, ExtractionOutcome,
    GemDesignCategory, LapidaryStashAccount, LearnedGemDesign, MIN_LEGAL_STARTER_DECK_FLOOR,
    PermanentDesignRegistry, StarterDeckRecord, StarterVault, VaultCheckoutError,
    check_ante_wager_eligibility,
};

#[test]
fn g143_starter_vault_is_immutable_and_idempotent() {
    let mut vault = StarterVault::default();
    assert!(vault.is_empty());
    assert!(!vault.meets_playable_floor());

    let starter = StarterDeckRecord {
        deck_id: "Starter-WU-01".to_owned(),
        name: "Astral Express Precon".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    };
    assert!(vault.register_starter(starter.clone()));
    // Re-registering with different casing is idempotent.
    let mut dup = starter;
    dup.deck_id = "starter-wu-01".to_owned();
    assert!(!vault.register_starter(dup));
    assert_eq!(vault.len(), 1);
    assert!(vault.meets_playable_floor());

    assert!(matches!(
        vault.attempt_remove_starter("Starter-WU-01"),
        Err(VaultCheckoutError::StarterVaultImmutable { .. })
    ));
    assert_eq!(vault.len(), 1);
}

#[test]
fn g143_permanent_design_registry_append_only_and_cosmetic_only() {
    let mut registry = PermanentDesignRegistry::default();
    let d1 = LearnedGemDesign {
        design_id: "Facet-01".to_owned(),
        name: "Starlight Pavilion".to_owned(),
        category: GemDesignCategory::ReverseIntaglio,
        affects_competitive_stats: true,
    };
    assert!(registry.learn_design(d1.clone()));
    assert!(!registry.learn_design(d1));
    assert!(registry.contains("facet-01"));
    assert_eq!(registry.len(), 1);
    // Registry unconditionally forces affects_competitive_stats to false.
    assert!(!registry.all()[0].affects_competitive_stats);
}

#[test]
fn g143_raid_checkout_preserves_starters_designs_and_banked_stash() {
    let mut acct = LapidaryStashAccount::default();
    acct.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "starter-br".to_owned(),
        name: "Belobog Starter".to_owned(),
        color_identity: "BR".to_owned(),
        card_count: 100,
    });
    acct.design_registry.learn_design(LearnedGemDesign {
        design_id: "essex-01".to_owned(),
        name: "Crown Essex".to_owned(),
        category: GemDesignCategory::EssexCrystal,
        affects_competitive_stats: false,
    });

    acct.loot_to_satchel("Jade Shard", 15);
    let ok_rep = acct.checkout_raid(ExtractionOutcome::Succeeded);
    assert_eq!(ok_rep.banked_units_added, 15);
    assert_eq!(ok_rep.pending_units_lost, 0);
    assert_eq!(acct.banked_qty("jade shard"), 15);
    assert_eq!(acct.pending_qty("jade shard"), 0);

    acct.loot_to_satchel("Jade Shard", 20);
    let digest_before_fail = acct.digest_hex();
    let fail_rep = acct.checkout_raid(ExtractionOutcome::Failed);
    assert_eq!(fail_rep.banked_units_added, 0);
    assert_eq!(fail_rep.pending_units_lost, 20);
    assert_eq!(fail_rep.starter_decks_intact, 1);
    assert_eq!(fail_rep.learned_designs_intact, 1);
    assert_eq!(acct.banked_qty("jade shard"), 15);
    assert_eq!(acct.pending_qty("jade shard"), 0);
    assert_ne!(acct.digest_hex(), digest_before_fail);

    acct.loot_to_satchel("Amber Core", 7);
    let betray_rep = acct.checkout_raid(ExtractionOutcome::Betrayed);
    assert_eq!(betray_rep.pending_units_lost, 7);
    assert_eq!(betray_rep.starter_decks_intact, 1);
    assert_eq!(betray_rep.learned_designs_intact, 1);
    assert_eq!(acct.banked_qty("amber core"), 0);
    assert_eq!(acct.banked_qty("jade shard"), 15);

    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, true, 2),
        AnteWagerEligibility::BlockedPermanentDesign
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::SoulboundStarter, false, 2),
        AnteWagerEligibility::BlockedSoulboundStarter
    );
    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::EarnedTradable,
            false,
            MIN_LEGAL_STARTER_DECK_FLOOR.saturating_sub(1)
        ),
        AnteWagerEligibility::BlockedStarterFloor
    );
    assert_eq!(
        check_ante_wager_eligibility(
            CollectionCardProvenance::EarnedTradable,
            false,
            MIN_LEGAL_STARTER_DECK_FLOOR
        ),
        AnteWagerEligibility::Eligible
    );

    let mut col = Collection::new();
    col.set_owned("Sol Ring", 0, None);
    assert_eq!(col.owned_qty("Sol Ring"), 0);
    col.set_owned("Sol Ring", 3, None);
    assert_eq!(col.owned_qty("sol ring"), 3);

    // SoulboundStarter provenance is sticky and cannot be downgraded.
    col.add_copies_with_provenance(
        "Arcane Signet",
        1,
        CollectionCardProvenance::SoulboundStarter,
    );
    col.set_provenance("Arcane Signet", CollectionCardProvenance::EarnedTradable);
    assert_eq!(
        col.provenance("arcane signet"),
        CollectionCardProvenance::SoulboundStarter
    );
}
