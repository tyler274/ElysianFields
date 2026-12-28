use std::collections::BTreeSet;

use ef_divergent_roguelike_session::{
    DEFAULT_MAX_RUN_FLOOR, DEFAULT_STARTING_HP, HARD_MAX_RUN_FLOOR, MAX_ALLOWED_PLAYER_HP,
    MAX_CURIO_INVENTORY_CAP, MIN_CURIO_INVENTORY_CAP, MIN_RUN_FLOOR, PlayerHpBounds,
    RoguelikeBoundError, advance_run_floor_pure, apply_hp_delta_pure, clamp_curio_cap_pure,
    clamp_max_run_floor_pure, grant_curios_bounded_pure, remove_curios_bounded_pure,
    try_insert_unique_curio, validate_floor_step_pure, validate_player_hp_state_pure,
};

#[test]
fn floor_progression_stays_monotonic_and_bounded() {
    assert_eq!(clamp_max_run_floor_pure(0), MIN_RUN_FLOOR);
    assert_eq!(clamp_max_run_floor_pure(999), HARD_MAX_RUN_FLOOR);

    let mut floor = MIN_RUN_FLOOR;
    for step in [1_u16, 0, 5, 100, u16::MAX] {
        let next = advance_run_floor_pure(floor, DEFAULT_MAX_RUN_FLOOR, step);
        assert!(next >= floor);
        assert!(next <= DEFAULT_MAX_RUN_FLOOR);
        floor = next;
    }
    assert_eq!(floor, DEFAULT_MAX_RUN_FLOOR);

    assert_eq!(validate_floor_step_pure(1, 2, DEFAULT_MAX_RUN_FLOOR), Ok(2));
    assert_eq!(validate_floor_step_pure(2, 2, DEFAULT_MAX_RUN_FLOOR), Ok(2));
    assert!(matches!(
        validate_floor_step_pure(3, 2, DEFAULT_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert!(matches!(
        validate_floor_step_pure(1, 3, DEFAULT_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
}

#[test]
fn player_hp_clamping_and_zero_max_hp_guard_fail_closed() {
    let start = PlayerHpBounds::default_starting();
    assert_eq!(start.hp, DEFAULT_STARTING_HP);
    assert_eq!(start.max_hp, DEFAULT_STARTING_HP);
    assert!(!start.is_defeated());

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

    let healed = apply_hp_delta_pure(30, 40, 999).expect("valid heal");
    assert_eq!(healed.hp, 40);
    let hurt = apply_hp_delta_pure(healed.hp, healed.max_hp, -999).expect("valid damage");
    assert_eq!(hurt.hp, 0);
    assert!(hurt.is_defeated());
}

#[test]
fn curio_inventory_cap_and_uniqueness_are_enforced() {
    assert_eq!(clamp_curio_cap_pure(0), MIN_CURIO_INVENTORY_CAP);
    assert_eq!(clamp_curio_cap_pure(999), MAX_CURIO_INVENTORY_CAP);

    let out = grant_curios_bounded_pure(14, 16, 5);
    assert_eq!(out.count_after, 16);
    assert_eq!(out.granted, 2);
    assert_eq!(out.rejected, 3);
    assert_eq!(out.granted + out.rejected, 5);
    assert_eq!(remove_curios_bounded_pure(out.count_after, 50), 0);

    let mut inv = BTreeSet::new();
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "   "),
        Err(RoguelikeBoundError::EmptyCurioId)
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio_a"), Ok(1));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio_a"),
        Err(RoguelikeBoundError::DuplicateCurioId {
            curio_id: "curio_a".to_owned(),
        })
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio_b"), Ok(2));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio_c"),
        Err(RoguelikeBoundError::CurioInventoryFull { count: 2, cap: 2 })
    );
}
