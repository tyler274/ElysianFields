//! G145.18 QA suite for `ef-deck-collection-manager`:
//! - Control / invisible / BiDi stripping in `normalize_card_name`
//! - Copy-cap & duplicate-vault conservation and wildcard crafting bounds
//! - Seeded goldfish shuffle determinism and showcase digest stability

#![forbid(unsafe_code)]

use ef_deck_collection_manager::{
    COMMANDER_SINGLETON_CAP, CONSTRUCTED_PLAYSET_CAP, Collection, CollectionCardProvenance,
    VAULT_PROGRESS_RARE, apply_copy_with_vault_pure, can_stake_or_trade, craft_scalar_pure,
    normalize_card_name, showcase_deck_collection_manager,
};

#[test]
fn normalize_card_name_strips_controls_and_bidi_chars() {
    let dirty = "  A\u{0000}s\u{0085}t\u{00ad}r\u{061c}a\u{180e}l\u{200b} \u{202e}E\u{2062}x\u{feff}p\u{2019}s  ";
    let clean = normalize_card_name(dirty);
    assert_eq!(clean, "astral exp's");
    assert!(clean.is_ascii());
    assert!(!clean.chars().any(char::is_control));
}

#[test]
fn vault_conservation_starter_protection_and_showcase_determinism_hold() {
    let (owned, dup, vault) =
        apply_copy_with_vault_pure(3, 4, CONSTRUCTED_PLAYSET_CAP, 0, VAULT_PROGRESS_RARE);
    assert_eq!(owned, 4);
    assert_eq!(dup, 3);
    assert_eq!(vault, 3 * VAULT_PROGRESS_RARE);

    let (s_owned, s_dup, _) = apply_copy_with_vault_pure(1, 1, COMMANDER_SINGLETON_CAP, 0, 1);
    assert_eq!(s_owned, 1);
    assert_eq!(s_dup, 1);

    assert!(craft_scalar_pure(1, 1, 2, CONSTRUCTED_PLAYSET_CAP).is_none());
    assert_eq!(
        craft_scalar_pure(5, 1, 2, CONSTRUCTED_PLAYSET_CAP),
        Some((3, 3))
    );

    let collection = Collection::default();
    assert!(
        can_stake_or_trade(
            &collection,
            "Starter Card",
            1,
            CollectionCardProvenance::SoulboundStarter,
            &[],
        )
        .is_err(),
        "soulbound starter must be protected from ante wager"
    );

    let s1 = showcase_deck_collection_manager();
    let s2 = showcase_deck_collection_manager();
    assert_eq!(s1.vault_digest, s2.vault_digest);
    assert!(s1.deck_count > 0);
}
