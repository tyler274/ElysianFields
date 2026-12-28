#![forbid(unsafe_code)]

//! G144 QA verifying soulbound starter immutability, transfer-action guards,
//! append-only learned designs, and deterministic pure-ASCII showcase JSON.

use ef_deck_collection_manager::{
    CollectionCardProvenance, CollectionTransferAction, GemDesignCategory, LearnedGemDesign,
    MIN_LEGAL_STARTER_DECK_FLOOR, PermanentDesignRegistry, StarterDeckRecord, StarterVault,
    VaultCheckoutError, showcase_deck_collection_manager, showcase_deck_collection_manager_json,
};

#[test]
fn soulbound_starters_and_learned_designs_block_loss_and_removal() {
    for action in [
        CollectionTransferAction::AnteWager,
        CollectionTransferAction::Trade,
        CollectionTransferAction::Theft,
        CollectionTransferAction::BetrayalDrop,
        CollectionTransferAction::RaidWipeDrop,
        CollectionTransferAction::Sacrifice,
    ] {
        assert!(
            !CollectionCardProvenance::SoulboundStarter.allows_action(action),
            "soulbound starter must reject {action:?}"
        );
        assert!(CollectionCardProvenance::EarnedTradable.allows_action(action));
    }
    assert!(CollectionCardProvenance::SoulboundStarter.is_soulbound());
    assert!(!CollectionCardProvenance::SoulboundStarter.is_transferable());
    assert!(CollectionCardProvenance::ForgedVariant.is_forged());
    const {
        assert!(MIN_LEGAL_STARTER_DECK_FLOOR >= 1);
    }

    let mut vault = StarterVault::default();
    assert!(vault.register_starter(StarterDeckRecord {
        deck_id: "starter-g144".to_owned(),
        name: "G144 Starter".to_owned(),
        color_identity: "WU".to_owned(),
        card_count: 100,
    }));
    assert!(matches!(
        vault.attempt_remove_starter("starter-g144"),
        Err(VaultCheckoutError::StarterVaultImmutable { .. })
    ));

    let mut registry = PermanentDesignRegistry::default();
    let d = LearnedGemDesign {
        design_id: "g144-facet".to_owned(),
        name: "G144 Facet".to_owned(),
        category: GemDesignCategory::ReverseIntaglio,
        affects_competitive_stats: true,
    };
    assert!(registry.learn_design(d.clone()));
    assert!(!registry.learn_design(d));
    assert!(!registry.all()[0].affects_competitive_stats);
}

#[test]
fn collection_manager_showcase_is_deterministic_and_pure_ascii() {
    let s1 = showcase_deck_collection_manager();
    let s2 = showcase_deck_collection_manager();
    assert_eq!(s1, s2);
    let json = showcase_deck_collection_manager_json();
    assert!(json.is_ascii());
}
