#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_sideboard_bo3_ux::{
    CardMeta, CardSupertype, CardType, CommanderWishboard, DeckPool, SideboardGuide,
    SideboardSwapEntry, TournamentClockError, WishboardMode, execute_wish_swap,
    validate_and_apply_guide,
};

fn card_meta(name: &str, mv: u32, is_basic: bool, card_types: Vec<CardType>) -> CardMeta {
    CardMeta {
        name: name.to_owned(),
        mana_value: mv,
        mana_cost: format!("{{{mv}}}"),
        card_types,
        supertypes: if is_basic {
            vec![CardSupertype::Basic]
        } else {
            Vec::new()
        },
        subtypes: Vec::new(),
        has_activated_ability: false,
        allow_any_number: false,
    }
}

#[test]
fn duplicate_cards_in_guide_cannot_fabricate_extra_copies() {
    let mut mainboard = BTreeMap::new();
    let _ = mainboard.insert("Plains".to_owned(), 56);
    let _ = mainboard.insert("Bear".to_owned(), 4);

    let mut sideboard = BTreeMap::new();
    let _ = sideboard.insert("Negate".to_owned(), 2);

    let pool = DeckPool {
        mainboard,
        sideboard,
        companion: None,
    };

    // Two entries each requesting 2 Negates when only 2 exist in the sideboard.
    let dup_guide = SideboardGuide {
        matchup_id: "dup_exploit".to_owned(),
        on_play: true,
        cards_in: vec![
            SideboardSwapEntry::new("Negate", 2),
            SideboardSwapEntry::new("Negate", 2),
        ],
        cards_out: vec![SideboardSwapEntry::new("Bear", 4)],
        notes: String::new(),
    };

    assert_eq!(
        validate_and_apply_guide(&pool, &dup_guide),
        Err(TournamentClockError::InsufficientCopies {
            card: "Negate".to_owned(),
            zone: "sideboard",
            need: 2,
            have: 0,
        })
    );

    // Splitting available copies across duplicate entries still succeeds cleanly.
    let split_guide = SideboardGuide {
        matchup_id: "split_ok".to_owned(),
        on_play: true,
        cards_in: vec![
            SideboardSwapEntry::new("Negate", 1),
            SideboardSwapEntry::new("Negate", 1),
        ],
        cards_out: vec![SideboardSwapEntry::new("Bear", 2)],
        notes: String::new(),
    };

    let updated = validate_and_apply_guide(&pool, &split_guide).expect("valid split guide");
    assert_eq!(updated.mainboard_count(), 60);
    assert_eq!(updated.sideboard_count(), 2);
    assert_eq!(updated.mainboard.get("Negate"), Some(&2));
    assert_eq!(updated.sideboard.get("Negate"), None);
}

#[test]
fn wish_swap_rejects_non_basic_singleton_violation_and_allows_basic_land() {
    let mut catalog = BTreeMap::new();
    let _ = catalog.insert(
        "Sol Ring".to_owned(),
        card_meta("Sol Ring", 1, false, vec![CardType::Artifact]),
    );
    let _ = catalog.insert(
        "Arcane Signet".to_owned(),
        card_meta("Arcane Signet", 2, false, vec![CardType::Artifact]),
    );
    let _ = catalog.insert(
        "Plains".to_owned(),
        card_meta("Plains", 0, true, vec![CardType::Land]),
    );

    let mut main_99 = BTreeMap::from([("Sol Ring".to_owned(), 1), ("Plains".to_owned(), 1)]);
    let mut wb = CommanderWishboard {
        mode: WishboardMode::Rule0TenCardWishboard,
        commander_color_identity_mask: 0b11111,
        cards: BTreeMap::from([
            ("Sol Ring".to_owned(), 1),
            ("Arcane Signet".to_owned(), 1),
            ("Plains".to_owned(), 1),
        ]),
        companion: None,
    };

    // Swapping a non-basic card that already exists in the wishboard fails closed.
    assert_eq!(
        execute_wish_swap(
            &mut main_99,
            &mut wb,
            "Sol Ring",
            "Arcane Signet",
            &catalog,
            0,
            2,
        ),
        Err(TournamentClockError::WishboardNotSingleton {
            card: "Sol Ring".to_owned(),
            qty: 2,
        })
    );
    assert_eq!(main_99.get("Sol Ring"), Some(&1));
    assert_eq!(wb.cards.get("Sol Ring"), Some(&1));

    // Self-swap of a singleton non-basic card stays legal (qty remains 1).
    let self_swap = execute_wish_swap(
        &mut main_99,
        &mut wb,
        "Sol Ring",
        "Sol Ring",
        &catalog,
        0,
        2,
    )
    .expect("self swap preserves singleton");
    assert_eq!(self_swap.total_cards_conserved, 5);
    assert_eq!(wb.cards.get("Sol Ring"), Some(&1));

    // Basic lands may accumulate above 1 in the wishboard.
    let basic_swap = execute_wish_swap(
        &mut main_99,
        &mut wb,
        "Plains",
        "Arcane Signet",
        &catalog,
        0,
        2,
    )
    .expect("basic land swap allowed");
    assert_eq!(basic_swap.total_cards_conserved, 5);
    assert_eq!(wb.cards.get("Plains"), Some(&2));
}

#[test]
fn deck_pool_sums_and_combined_multiset_saturate_on_extreme_counts() {
    let pool = DeckPool {
        mainboard: BTreeMap::from([("A".to_owned(), u32::MAX), ("B".to_owned(), 10)]),
        sideboard: BTreeMap::from([("A".to_owned(), 5)]),
        companion: None,
    };
    assert_eq!(pool.mainboard_count(), u32::MAX);
    assert_eq!(pool.sideboard_count(), 5);
    assert_eq!(pool.combined_multiset().get("A"), Some(&u32::MAX));
    assert_eq!(pool.combined_multiset().get("B"), Some(&10));
}
