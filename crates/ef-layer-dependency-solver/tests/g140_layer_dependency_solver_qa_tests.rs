//! Integration QA contracts for `ef-layer-dependency-solver`:
//! CR 613 layer ordering, strict monotonic timestamp tie-breaking,
//! bounded dependency cycle detection, and deterministic judge fixtures.

#![forbid(unsafe_code)]

use ef_layer_dependency_solver::{
    BoardState, ContinuousEffect, EffectOperation, GameObject, Layer, LayerBoundsError,
    LayerDependencySolverReport, LayerSolverError, MAX_CR613_LAYER_INDEX, MAX_CYCLE_STEP_CAP,
    MIN_CR613_LAYER_INDEX, MIN_CYCLE_STEP_CAP, ObjectFilter, TimestampTieBreakWinner,
    advance_monotonic_timestamp_pure, blood_moon_and_urborg, clamp_cr613_layer_index_pure,
    clamp_cycle_step_cap_pure, compare_timestamp_tiebreak_pure, cr613_layer_index_of,
    dryad_and_blood_moon, humility_and_opalescence, multi_layer_three_way_cycle_stress,
    next_timestamp_checked_pure, run_layer_dependency_solver_showcase,
    run_layer_dependency_solver_showcase_json, solve_layers, step_cycle_detector_pure,
    three_way_layer4_cycle, validate_cr613_layer_index_pure,
};

#[test]
fn cr613_layer_ordering_and_timestamp_bounds_hold() {
    let ordered = Layer::all_ordered();
    assert_eq!(ordered.len(), 14);
    assert_eq!(ordered[0], Layer::Layer1a);
    assert_eq!(ordered[12], Layer::Layer10Player);
    assert_eq!(ordered[13], Layer::Layer11Rule);

    let mut last_idx = 0_u8;
    for layer in ordered {
        match cr613_layer_index_of(layer) {
            Some(idx) => {
                assert!((MIN_CR613_LAYER_INDEX..=MAX_CR613_LAYER_INDEX).contains(&idx));
                assert!(layer.is_object_layer());
                assert!(idx >= last_idx);
                last_idx = idx;
            }
            None => assert!(!layer.is_object_layer()),
        }
    }

    assert_eq!(clamp_cr613_layer_index_pure(0), MIN_CR613_LAYER_INDEX);
    assert_eq!(clamp_cr613_layer_index_pure(u8::MAX), MAX_CR613_LAYER_INDEX);
    assert!(matches!(
        validate_cr613_layer_index_pure(0),
        Err(LayerBoundsError::LayerIndexOutOfRange { index: 0 })
    ));
    assert!(matches!(
        validate_cr613_layer_index_pure(8),
        Err(LayerBoundsError::LayerIndexOutOfRange { index: 8 })
    ));
    for valid in MIN_CR613_LAYER_INDEX..=MAX_CR613_LAYER_INDEX {
        assert_eq!(validate_cr613_layer_index_pure(valid), Ok(valid));
    }

    assert_eq!(advance_monotonic_timestamp_pure(10, 11), Ok(11));
    assert!(matches!(
        advance_monotonic_timestamp_pure(10, 10),
        Err(LayerBoundsError::NonMonotonicTimestamp { prev: 10, next: 10 })
    ));
    assert!(matches!(
        advance_monotonic_timestamp_pure(10, 5),
        Err(LayerBoundsError::NonMonotonicTimestamp { prev: 10, next: 5 })
    ));
    assert_eq!(next_timestamp_checked_pure(0), Ok(1));
    assert!(matches!(
        next_timestamp_checked_pure(u64::MAX),
        Err(LayerBoundsError::TimestampOverflow)
    ));

    assert_eq!(
        compare_timestamp_tiebreak_pure(1, 99, 2, 1),
        TimestampTieBreakWinner::First
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(2, 1, 1, 99),
        TimestampTieBreakWinner::Second
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(5, 10, 5, 20),
        TimestampTieBreakWinner::First
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(5, 20, 5, 10),
        TimestampTieBreakWinner::Second
    );
}

#[test]
fn dependency_cycle_step_bounds_and_tarjan_cycle_breaks() {
    assert_eq!(clamp_cycle_step_cap_pure(0), MIN_CYCLE_STEP_CAP);
    assert_eq!(clamp_cycle_step_cap_pure(u32::MAX), MAX_CYCLE_STEP_CAP);
    assert_eq!(step_cycle_detector_pure(0, 4), Ok(1));
    assert_eq!(step_cycle_detector_pure(3, 4), Ok(4));
    assert!(matches!(
        step_cycle_detector_pure(4, 4),
        Err(LayerBoundsError::CycleStepCapExhausted { steps: 4, cap: 4 })
    ));
    assert!(matches!(
        step_cycle_detector_pure(1, 0),
        Err(LayerBoundsError::CycleStepCapExhausted { steps: 1, cap: 1 })
    ));

    let cyc = three_way_layer4_cycle(1, 2, 3);
    let res_a = solve_layers(&cyc.board, &cyc.effects).expect("3-way cycle resolves");
    let mut rev_effects = cyc.effects.clone();
    rev_effects.reverse();
    let res_b = solve_layers(&cyc.board, &rev_effects).expect("reversed input resolves");
    assert_eq!(res_a.digest_hex, res_b.digest_hex);
    assert!(!res_a.cycle_breaks.is_empty());

    let stress = multi_layer_three_way_cycle_stress();
    let s_a = solve_layers(&stress.board, &stress.effects).expect("stress cycle resolves");
    let s_b = solve_layers(&stress.board, &stress.effects).expect("repeat stress resolves");
    assert_eq!(s_a.digest_hex, s_b.digest_hex);
    assert!(!s_a.cycle_breaks.is_empty());

    let mut board = BoardState::default();
    board.insert_object(GameObject::permanent(1, "QA Source", 1, 2));
    let eff = ContinuousEffect::new(
        42,
        "dup_eff",
        1,
        Layer::Layer7b,
        1,
        ObjectFilter::ExactId(1),
        EffectOperation::SetBasePt {
            power: 3,
            toughness: 3,
        },
    );
    assert!(matches!(
        solve_layers(&board, &[eff.clone(), eff]),
        Err(LayerSolverError::DuplicateEffectId { effect_id: 42 })
    ));
}

#[test]
fn canonical_judge_fixtures_and_showcase_digest_determinism() {
    for fixture in [
        humility_and_opalescence(1, 2),
        blood_moon_and_urborg(1, 2),
        dryad_and_blood_moon(1, 2),
    ] {
        let a = solve_layers(&fixture.board, &fixture.effects).expect("fixture resolves");
        let mut reversed = fixture.effects.clone();
        reversed.reverse();
        let b = solve_layers(&fixture.board, &reversed).expect("reversed fixture resolves");
        assert_eq!(a.digest_hex, b.digest_hex);
        assert_eq!(a.digest_hex.len(), 16);
    }

    let report_a = run_layer_dependency_solver_showcase();
    let report_b = run_layer_dependency_solver_showcase();
    assert_eq!(report_a, report_b);
    assert!(!report_a.fixtures.is_empty());
    assert!(report_a.all_invariants_passed);

    let json = run_layer_dependency_solver_showcase_json().expect("showcase JSON serializes");
    let decoded: LayerDependencySolverReport =
        serde_json::from_str(&json).expect("showcase JSON deserializes");
    assert_eq!(decoded, report_a);
}
