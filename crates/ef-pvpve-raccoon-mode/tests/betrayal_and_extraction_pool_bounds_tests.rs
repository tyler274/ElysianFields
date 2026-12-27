use ef_pvpve_raccoon_mode::{
    DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS, ExtractionPoolState, MAX_BETRAYAL_COOLDOWN_TURNS,
    MAX_BETRAYAL_STACK_CAP, RACCOON_BOUNDS_KANI_HARNESS_COUNT, RaccoonBoundsError,
    can_forfeit_deck_item, can_forfeit_starter_deck, can_trigger_betrayal_pure,
    clamp_betrayal_cooldown_pure, clamp_betrayal_stacks_pure, tick_betrayal_cooldown_pure,
};

#[test]
fn extraction_pool_conserves_loot_and_protects_starter_decks() {
    assert_eq!(RACCOON_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert!(!can_forfeit_starter_deck());
    assert!(!can_forfeit_deck_item(true));
    assert!(can_forfeit_deck_item(false));

    let mut pool = ExtractionPoolState::new(100);
    assert!(pool.is_conserved());
    pool = pool.extract_checked(40).expect("extract 40");
    assert_eq!(
        pool.forfeit_checked(25, true),
        Err(RaccoonBoundsError::StarterDeckProtected)
    );
    pool = pool.forfeit_checked(25, false).expect("forfeit 25");
    assert_eq!(pool.extracted, 40);
    assert_eq!(pool.forfeited, 25);
    assert_eq!(pool.remaining, 35);
    assert!(pool.is_conserved());
    assert_eq!(
        pool.extract_checked(36),
        Err(RaccoonBoundsError::InsufficientRemaining {
            requested: 36,
            remaining: 35,
        })
    );
}

#[test]
fn betrayal_cooldown_and_stack_guards_enforce_limits() {
    assert_eq!(
        clamp_betrayal_cooldown_pure(0),
        DEFAULT_DOUBLE_BETRAYAL_COOLDOWN_TURNS
    );
    assert_eq!(
        clamp_betrayal_cooldown_pure(999),
        MAX_BETRAYAL_COOLDOWN_TURNS
    );
    assert_eq!(tick_betrayal_cooldown_pure(3, 2), 1);
    assert_eq!(tick_betrayal_cooldown_pure(3, 9), 0);
    assert_eq!(clamp_betrayal_stacks_pure(99), MAX_BETRAYAL_STACK_CAP);

    assert!(!can_trigger_betrayal_pure(1, 50, 0, 0));
    assert!(!can_trigger_betrayal_pure(2, 0, 0, 0));
    assert!(!can_trigger_betrayal_pure(2, 50, 1, 0));
    assert!(!can_trigger_betrayal_pure(2, 50, 0, MAX_BETRAYAL_STACK_CAP));
    assert!(can_trigger_betrayal_pure(2, 50, 0, 1));
}
