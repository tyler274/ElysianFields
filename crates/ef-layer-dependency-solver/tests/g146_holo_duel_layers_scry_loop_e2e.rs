//! G146.62 E2E QA suite for `ef-layer-dependency-solver`:
//! - CR 613 layer index bounds and duplicate effect-ID rejection
//! - Checked timestamp advancement overflow guard

#![forbid(unsafe_code)]

use ef_layer_dependency_solver::{
    BoardState, ContinuousEffect, EffectOperation, GameObject, Layer, LayerBoundsError,
    LayerSolverError, MAX_CR613_LAYER_INDEX, MIN_CR613_LAYER_INDEX, ObjectFilter, PlayerState,
    clamp_cr613_layer_index_pure, next_timestamp_checked_pure, solve_layers,
    validate_cr613_layer_index_pure,
};

#[test]
fn cr613_layer_bounds_timestamp_and_duplicate_effect_guards_hold() {
    assert_eq!(clamp_cr613_layer_index_pure(0), MIN_CR613_LAYER_INDEX);
    assert_eq!(clamp_cr613_layer_index_pure(99), MAX_CR613_LAYER_INDEX);
    assert_eq!(
        validate_cr613_layer_index_pure(8),
        Err(LayerBoundsError::LayerIndexOutOfRange { index: 8 })
    );
    assert!(next_timestamp_checked_pure(u64::MAX).is_err());

    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut creature = GameObject::permanent(1, "Construct", 1, 2);
    creature.card_types.insert("Creature".to_owned());
    board.insert_object(creature);

    let e1 = ContinuousEffect::new(
        9,
        "a",
        1,
        Layer::Layer7c,
        1,
        ObjectFilter::creatures(),
        EffectOperation::ModifyPt {
            power_delta: 1,
            toughness_delta: 1,
        },
    );
    let e2 = ContinuousEffect::new(
        9,
        "b",
        1,
        Layer::Layer7c,
        2,
        ObjectFilter::creatures(),
        EffectOperation::ModifyPt {
            power_delta: 2,
            toughness_delta: 2,
        },
    );
    assert!(matches!(
        solve_layers(&board, &[e1, e2]),
        Err(LayerSolverError::DuplicateEffectId { effect_id: 9 })
    ));
}
