#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-layer-dependency-solver`.

use ef_layer_dependency_solver::{
    BoardCondition, BoardState, ContinuousEffect, CounterKind, EffectOperation, GameObject, Layer,
    LayerSolverError, ObjectFilter, PlayerState, solve_layers,
};

#[test]
fn deeply_nested_filter_and_conditional_operations_do_not_overflow_stack() {
    let mut filter = ObjectFilter::All;
    for _ in 0..128 {
        filter = ObjectFilter::And(vec![filter]);
    }
    let obj = GameObject::permanent(1, "Relic", 1, 2);
    assert!(!filter.matches(&obj));

    let mut op = EffectOperation::ModifyPt {
        power_delta: 5,
        toughness_delta: 5,
    };
    for _ in 0..128 {
        op = EffectOperation::Conditional {
            condition: BoardCondition::AnyMatches(ObjectFilter::All),
            inner: Box::new(op),
        };
    }
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut creature = GameObject::permanent(1, "Bear", 1, 2);
    creature.card_types.insert("Creature".to_owned());
    creature.power = 2;
    creature.toughness = 2;
    board.insert_object(creature);

    let eff = ContinuousEffect::new(
        10,
        "deep conditional",
        1,
        Layer::Layer7c,
        1,
        ObjectFilter::creatures(),
        op,
    );
    let res = solve_layers(&board, &[eff]).expect("depth-bounded conditional terminates cleanly");
    assert_eq!(res.board.objects[&1].power, 2);
    assert_eq!(res.board.objects[&1].toughness, 2);
}

#[test]
fn validate_inputs_rejects_mismatched_object_id_duplicate_values() {
    let mut board = BoardState::default();
    let a = GameObject::permanent(99, "Alpha", 1, 1);
    let b = GameObject::permanent(99, "Beta", 1, 1);
    board.objects.insert(1, a);
    board.objects.insert(2, b);

    let err = solve_layers(&board, &[]).expect_err("duplicate inner object_id must fail closed");
    assert!(matches!(
        err,
        LayerSolverError::DuplicateObjectId { object_id: 99 }
    ));
}

#[test]
fn stat_counter_delta_computes_exact_difference_in_i64() {
    let mut board = BoardState::default();
    board.insert_player(PlayerState::new(1));
    let mut creature = GameObject::permanent(1, "Hydra", 1, 2);
    creature.card_types.insert("Creature".to_owned());
    creature.power = 0;
    creature.toughness = 0;
    creature
        .counters
        .insert(CounterKind::PlusOnePlusOne, (i32::MAX as u32) + 10);
    creature.counters.insert(CounterKind::MinusOneMinusOne, 5);
    board.insert_object(creature);

    let res = solve_layers(&board, &[]).expect("stat counters compute cleanly");
    assert_eq!(res.board.objects[&1].power, i32::MAX);
    assert_eq!(res.board.objects[&1].toughness, i32::MAX);
}
