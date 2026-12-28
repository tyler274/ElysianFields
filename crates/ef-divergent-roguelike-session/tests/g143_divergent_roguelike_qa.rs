#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_divergent_roguelike_session::{
    DEFAULT_MAX_RUN_FLOOR, HARD_MAX_RUN_FLOOR, MAX_ALLOWED_PLAYER_HP, MIN_RUN_FLOOR,
    RoguelikeBoundError, advance_run_floor_pure, apply_hp_delta_pure, blessing_catalog,
    clamp_max_run_floor_pure, curio_catalog, grant_curios_bounded_pure, occurrence_catalog,
    remove_curios_bounded_pure, showcase_divergent_roguelike, try_insert_unique_curio,
    validate_floor_step_pure, validate_player_hp_state_pure,
};

#[test]
fn floor_hp_and_curio_bounds_enforce_strict_conservation_and_fail_closed() {
    assert_eq!(clamp_max_run_floor_pure(0), MIN_RUN_FLOOR);
    assert_eq!(clamp_max_run_floor_pure(u16::MAX), HARD_MAX_RUN_FLOOR);
    assert!(validate_floor_step_pure(1, 2, DEFAULT_MAX_RUN_FLOOR).is_ok());
    assert!(matches!(
        validate_floor_step_pure(2, 1, DEFAULT_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert!(matches!(
        validate_floor_step_pure(1, 3, DEFAULT_MAX_RUN_FLOOR),
        Err(RoguelikeBoundError::InvalidFloorTransition { .. })
    ));
    assert_eq!(
        advance_run_floor_pure(1, DEFAULT_MAX_RUN_FLOOR, u16::MAX),
        DEFAULT_MAX_RUN_FLOOR
    );

    assert_eq!(
        validate_player_hp_state_pure(10, 0),
        Err(RoguelikeBoundError::InvalidMaxHp { max_hp: 0 })
    );
    assert_eq!(
        validate_player_hp_state_pure(10, MAX_ALLOWED_PLAYER_HP + 1),
        Err(RoguelikeBoundError::InvalidMaxHp {
            max_hp: MAX_ALLOWED_PLAYER_HP + 1,
        })
    );
    let healed = apply_hp_delta_pure(25, 40, i32::MAX).expect("heal");
    assert_eq!(healed.hp, 40);
    let damaged = apply_hp_delta_pure(25, 40, i32::MIN).expect("damage");
    assert_eq!(damaged.hp, 0);
    assert!(damaged.is_defeated());

    let grant = grant_curios_bounded_pure(14, 16, 5);
    assert_eq!(grant.count_after, 16);
    assert_eq!(grant.granted, 2);
    assert_eq!(grant.rejected, 3);
    assert_eq!(grant.granted + grant.rejected, 5);
    assert_eq!(remove_curios_bounded_pure(3, 10), 0);

    let mut inv = BTreeSet::new();
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "   "),
        Err(RoguelikeBoundError::EmptyCurioId)
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio-a"), Ok(1));
    assert_eq!(
        try_insert_unique_curio(&mut inv, 2, "curio-a"),
        Err(RoguelikeBoundError::DuplicateCurioId {
            curio_id: "curio-a".to_owned(),
        })
    );
    assert_eq!(try_insert_unique_curio(&mut inv, 2, "curio-b"), Ok(2));
    assert!(matches!(
        try_insert_unique_curio(&mut inv, 2, "curio-c"),
        Err(RoguelikeBoundError::CurioInventoryFull { count: 2, cap: 2 })
    ));
}

#[test]
fn divergent_showcase_is_deterministic_pure_ascii_and_catalogs_nonempty() {
    assert!(!blessing_catalog().is_empty());
    assert!(!curio_catalog().is_empty());
    assert!(!occurrence_catalog().is_empty());

    let a = showcase_divergent_roguelike();
    let b = showcase_divergent_roguelike();
    assert_eq!(a, b);
    assert!(serde_json::to_string(&a).expect("json").is_ascii());
}
