#![forbid(unsafe_code)]
//! Audit QA tests for `ef-divergent-roguelike-session` floor progression,
//! fail-closed HP conservation, curio caps, discount bounds, and RNG determinism.

use std::collections::BTreeSet;

use ef_divergent_roguelike_session::{
    HARD_MAX_RUN_FLOOR, MAX_ALLOWED_PLAYER_HP, MAX_CURIO_INVENTORY_CAP, MIN_CURIO_INVENTORY_CAP,
    MIN_RUN_FLOOR, RoguelikeBoundError, RunRng, advance_run_floor_pure, apply_hp_delta_pure,
    clamp_max_run_floor_pure, discounted_price, grant_curios_bounded_pure,
    remove_curios_bounded_pure, try_insert_unique_curio, validate_floor_step_pure,
    validate_player_hp_state_pure,
};

#[test]
fn floor_progression_hp_conservation_and_curio_bounds_hold() {
    assert_eq!(clamp_max_run_floor_pure(0), MIN_RUN_FLOOR);
    assert_eq!(clamp_max_run_floor_pure(u16::MAX), HARD_MAX_RUN_FLOOR);
    assert_eq!(
        advance_run_floor_pure(u16::MAX, u16::MAX, u16::MAX),
        HARD_MAX_RUN_FLOOR
    );
    assert!(validate_floor_step_pure(1, 2, 10).is_ok());
    assert!(matches!(
        validate_floor_step_pure(2, 1, 10),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert!(matches!(
        validate_floor_step_pure(1, 3, 10),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));

    // HP validation fails closed on non-positive or excessive max_hp.
    assert_eq!(
        validate_player_hp_state_pure(10, 0),
        Err(RoguelikeBoundError::InvalidMaxHp { max_hp: 0 })
    );
    assert_eq!(
        validate_player_hp_state_pure(10, -5),
        Err(RoguelikeBoundError::InvalidMaxHp { max_hp: -5 })
    );
    assert_eq!(
        validate_player_hp_state_pure(10, MAX_ALLOWED_PLAYER_HP + 1),
        Err(RoguelikeBoundError::InvalidMaxHp {
            max_hp: MAX_ALLOWED_PLAYER_HP + 1,
        })
    );
    let damaged = apply_hp_delta_pure(10, 100, i32::MIN).expect("valid max hp");
    assert_eq!(damaged.hp, 0);
    assert!(damaged.is_defeated());
    let healed = apply_hp_delta_pure(10, 100, i32::MAX).expect("valid max hp");
    assert_eq!(healed.hp, 100);

    // Curio cap grants conserve granted + rejected == requested.
    let out = grant_curios_bounded_pure(5, 0, 7);
    assert_eq!(out.cap, MIN_CURIO_INVENTORY_CAP);
    assert_eq!(out.count_after, MIN_CURIO_INVENTORY_CAP);
    assert_eq!(out.granted + out.rejected, 7);

    let capped = grant_curios_bounded_pure(0, u16::MAX, 100);
    assert_eq!(capped.cap, MAX_CURIO_INVENTORY_CAP);
    assert_eq!(capped.granted, MAX_CURIO_INVENTORY_CAP);
    assert_eq!(capped.rejected, 100 - MAX_CURIO_INVENTORY_CAP);
    assert_eq!(remove_curios_bounded_pure(3, 99), 0);

    let mut inv = BTreeSet::new();
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "   "),
        Err(RoguelikeBoundError::EmptyCurioId)
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio-a"), Ok(1));
    assert!(matches!(
        try_insert_unique_curio(&mut inv, 2, "curio-a"),
        Err(RoguelikeBoundError::DuplicateCurioId { .. })
    ));
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio-b"), Ok(2));
    assert!(matches!(
        try_insert_unique_curio(&mut inv, 2, "curio-c"),
        Err(RoguelikeBoundError::CurioInventoryFull { count: 2, cap: 2 })
    ));
}

#[test]
fn discounted_price_and_run_rng_are_overflow_safe_and_deterministic() {
    assert_eq!(discounted_price(0, 5_000), 0);
    assert_eq!(discounted_price(100, 99_999), 50);
    assert_eq!(discounted_price(1, 5_000), 1);
    assert!(discounted_price(u64::MAX, 5_000) >= 1);

    let mut rng_a = RunRng::new(0x1234_5678);
    let mut rng_b = RunRng::new(0x1234_5678);
    assert_eq!(rng_a.next_usize(0), 0);
    assert_eq!(
        rng_a.next_range_u64(0, u64::MAX),
        rng_b.next_range_u64(0, u64::MAX)
    );
    assert_eq!(rng_a.next_u64(), rng_b.next_u64());
}
