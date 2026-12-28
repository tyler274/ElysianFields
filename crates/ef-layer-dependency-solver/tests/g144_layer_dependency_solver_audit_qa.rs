#![forbid(unsafe_code)]
//! G144.80 QA suite for `ef-layer-dependency-solver`.
//!
//! Covers duplicate effect-ID rejection, pure-integer CR 613 layer/timestamp/cycle
//! bounds, and deterministic sink-SCC cycle breaking by `(timestamp, effect_id)`.

use std::collections::{BTreeMap, BTreeSet};

use ef_layer_dependency_solver::{
    BoardState, ContinuousEffect, DependencyGraph, EffectOperation, GameObject, Layer,
    LayerBoundsError, LayerSolverError, MAX_CR613_LAYER_INDEX, MAX_CYCLE_STEP_CAP,
    MIN_CR613_LAYER_INDEX, MIN_CYCLE_STEP_CAP, ObjectFilter, PlayerState, TimestampTieBreakWinner,
    advance_monotonic_timestamp_pure, clamp_cr613_layer_index_pure, clamp_cycle_step_cap_pure,
    compare_timestamp_tiebreak_pure, cr613_layer_index_of, next_timestamp_checked_pure,
    pick_next_effect, solve_layers, step_cycle_detector_pure, validate_cr613_layer_index_pure,
};

#[test]
fn duplicate_effect_ids_and_layer_bounds_fail_closed() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut creature = GameObject::permanent(1, "Automaton", 1, 2);
    creature.card_types.insert("Creature".to_owned());
    creature.power = 2;
    creature.toughness = 2;
    board.insert_object(creature);

    let eff_a = ContinuousEffect::new(
        7,
        "first",
        1,
        Layer::Layer7c,
        1,
        ObjectFilter::creatures(),
        EffectOperation::ModifyPt {
            power_delta: 1,
            toughness_delta: 1,
        },
    );
    let eff_b = ContinuousEffect::new(
        7,
        "duplicate",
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
        solve_layers(&board, &[eff_a, eff_b]),
        Err(LayerSolverError::DuplicateEffectId { effect_id: 7 })
    ));

    assert_eq!(clamp_cr613_layer_index_pure(0), MIN_CR613_LAYER_INDEX);
    assert_eq!(clamp_cr613_layer_index_pure(99), MAX_CR613_LAYER_INDEX);
    assert_eq!(
        validate_cr613_layer_index_pure(0),
        Err(LayerBoundsError::LayerIndexOutOfRange { index: 0 })
    );
    assert_eq!(
        validate_cr613_layer_index_pure(8),
        Err(LayerBoundsError::LayerIndexOutOfRange { index: 8 })
    );
    assert_eq!(cr613_layer_index_of(Layer::Layer1a), Some(1));
    assert_eq!(cr613_layer_index_of(Layer::Layer7e), Some(7));
    assert_eq!(cr613_layer_index_of(Layer::Layer10Player), None);
    assert_eq!(cr613_layer_index_of(Layer::Layer11Rule), None);
}

#[test]
fn timestamp_progression_cycle_caps_and_sink_scc_tiebreak_are_deterministic() {
    assert_eq!(
        advance_monotonic_timestamp_pure(5, 5),
        Err(LayerBoundsError::NonMonotonicTimestamp { prev: 5, next: 5 })
    );
    assert_eq!(advance_monotonic_timestamp_pure(5, 6), Ok(6));
    assert_eq!(
        next_timestamp_checked_pure(u64::MAX),
        Err(LayerBoundsError::TimestampOverflow)
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(10, 2, 10, 5),
        TimestampTieBreakWinner::First
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(10, 9, 10, 5),
        TimestampTieBreakWinner::Second
    );

    assert_eq!(clamp_cycle_step_cap_pure(0), MIN_CYCLE_STEP_CAP);
    assert_eq!(clamp_cycle_step_cap_pure(u32::MAX), MAX_CYCLE_STEP_CAP);
    assert_eq!(
        step_cycle_detector_pure(4, 4),
        Err(LayerBoundsError::CycleStepCapExhausted { steps: 4, cap: 4 })
    );

    let e1 = ContinuousEffect::new(
        20,
        "cycle_a",
        1,
        Layer::Layer4,
        10,
        ObjectFilter::lands(),
        EffectOperation::AddSubtype("Swamp".to_owned()),
    );
    let e2 = ContinuousEffect::new(
        10,
        "cycle_b",
        2,
        Layer::Layer4,
        10,
        ObjectFilter::lands(),
        EffectOperation::AddSubtype("Mountain".to_owned()),
    );
    let mut prereqs = BTreeMap::new();
    prereqs.insert(20, BTreeSet::from([10]));
    prereqs.insert(10, BTreeSet::from([20]));
    let graph = DependencyGraph {
        edges: Vec::new(),
        prerequisites: prereqs,
    };

    let (chosen_ab, rec_ab) =
        pick_next_effect(Layer::Layer4, &[&e1, &e2], &graph).expect("cycle break");
    let (chosen_ba, rec_ba) =
        pick_next_effect(Layer::Layer4, &[&e2, &e1], &graph).expect("cycle break");
    assert_eq!(chosen_ab, 10);
    assert_eq!(chosen_ba, 10);
    assert_eq!(rec_ab.unwrap().cycle_member_ids, vec![10, 20]);
    assert_eq!(rec_ba.unwrap().cycle_member_ids, vec![10, 20]);
}
