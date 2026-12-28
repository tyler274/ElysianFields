//! Integration tests for unloseable starter-deck vault, permanent gem-design registry,
//! raid-satchel pending loot vs banked stash checkout, and Ante wager eligibility.

use ef_deck_collection_manager::{
    AnteWagerEligibility, CollectionCardProvenance, ExtractionOutcome, GemDesignCategory,
    LapidaryStashAccount, LearnedGemDesign, StarterDeckRecord, VaultCheckoutError,
    check_ante_wager_eligibility,
};

fn sample_account() -> LapidaryStashAccount {
    let mut acct = LapidaryStashAccount::default();
    assert!(acct.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "starter-belobog-uw".to_owned(),
        name: "Belobog Preservation".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    assert!(acct.design_registry.learn_design(LearnedGemDesign {
        design_id: "gemcad-star-cut-01".to_owned(),
        name: "Astral Star Cut".to_owned(),
        category: GemDesignCategory::GemCad,
        affects_competitive_stats: true, // forcibly cleared to false
    }));
    assert!(acct.design_registry.learn_design(LearnedGemDesign {
        design_id: "rev-intaglio-01".to_owned(),
        name: "Pavilion Crest".to_owned(),
        category: GemDesignCategory::ReverseIntaglio,
        affects_competitive_stats: false,
    }));
    acct
}

#[test]
fn starter_vault_is_immutable_and_designs_stay_append_only() {
    let mut acct = sample_account();
    assert!(acct.starter_vault.meets_playable_floor());
    assert_eq!(
        acct.starter_vault
            .attempt_remove_starter("starter-belobog-uw"),
        Err(VaultCheckoutError::StarterVaultImmutable {
            deck_id: "starter-belobog-uw".to_owned(),
        })
    );
    assert_eq!(acct.starter_vault.len(), 1);

    // Duplicate registration/learning are idempotent no-ops.
    assert!(!acct.starter_vault.register_starter(StarterDeckRecord {
        deck_id: "STARTER-BELOBOG-UW".to_owned(),
        name: "Dup".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    assert!(!acct.design_registry.learn_design(LearnedGemDesign {
        design_id: "gemcad-star-cut-01".to_owned(),
        name: "Dup".to_owned(),
        category: GemDesignCategory::GemCad,
        affects_competitive_stats: false,
    }));
    assert!(
        acct.design_registry
            .all()
            .iter()
            .all(|d| !d.affects_competitive_stats)
    );
}

#[test]
fn raid_satchel_checkout_separates_pending_loot_from_banked_stash() {
    let mut acct = sample_account();
    acct.loot_to_satchel("rough_sapphire", 5);
    acct.loot_to_satchel("amber_quartz", 3);
    assert_eq!(acct.pending_qty("rough_sapphire"), 5);
    assert_eq!(acct.banked_qty("rough_sapphire"), 0);

    // Clean extraction banks all pending units.
    let ok = acct.checkout_raid(ExtractionOutcome::Succeeded);
    assert_eq!(ok.banked_units_added, 8);
    assert_eq!(ok.pending_units_lost, 0);
    assert_eq!(acct.banked_qty("rough_sapphire"), 5);
    assert_eq!(acct.pending_qty("rough_sapphire"), 0);

    // Failed extraction loses ONLY new pending loot; starters, designs, and bank survive.
    acct.loot_to_satchel("rough_sapphire", 4);
    let fail = acct.checkout_raid(ExtractionOutcome::Failed);
    assert_eq!(fail.banked_units_added, 0);
    assert_eq!(fail.pending_units_lost, 4);
    assert_eq!(acct.banked_qty("rough_sapphire"), 5);
    assert_eq!(acct.pending_qty("rough_sapphire"), 0);
    assert_eq!(fail.starter_decks_intact, 1);
    assert_eq!(fail.learned_designs_intact, 2);

    // Betrayal behaves identically: pending lost, permanent vault untouched.
    acct.loot_to_satchel("essex_dust", 2);
    let betrayed = acct.checkout_raid(ExtractionOutcome::Betrayed);
    assert_eq!(betrayed.pending_units_lost, 2);
    assert_eq!(acct.banked_qty("amber_quartz"), 3);
    assert_eq!(acct.digest_hex().len(), 16);
}

#[test]
fn ante_wager_eligibility_blocks_starters_designs_and_floor_violations() {
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::SoulboundStarter, false, 3),
        AnteWagerEligibility::BlockedSoulboundStarter
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, true, 3),
        AnteWagerEligibility::BlockedPermanentDesign
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::EarnedTradable, false, 0),
        AnteWagerEligibility::BlockedStarterFloor
    );
    assert_eq!(
        check_ante_wager_eligibility(CollectionCardProvenance::ForgedVariant, false, 1),
        AnteWagerEligibility::Eligible
    );
}
