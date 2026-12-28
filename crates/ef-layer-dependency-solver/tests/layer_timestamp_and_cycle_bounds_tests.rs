use ef_layer_dependency_solver::{
    DEFAULT_CYCLE_STEP_CAP, LAYER_BOUNDS_KANI_HARNESS_COUNT, Layer, LayerBoundsError,
    MAX_CR613_LAYER_INDEX, MAX_CYCLE_STEP_CAP, MIN_CR613_LAYER_INDEX, MIN_CYCLE_STEP_CAP,
    TimestampTieBreakWinner, advance_monotonic_timestamp_pure, clamp_cr613_layer_index_pure,
    clamp_cycle_step_cap_pure, compare_timestamp_tiebreak_pure, cr613_layer_index_of,
    next_timestamp_checked_pure, step_cycle_detector_pure, validate_cr613_layer_index_pure,
};

#[test]
fn cr613_layer_index_and_enum_mapping() {
    assert_eq!(LAYER_BOUNDS_KANI_HARNESS_COUNT, 2);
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
    for idx in 1..=7 {
        assert_eq!(validate_cr613_layer_index_pure(idx), Ok(idx));
    }

    assert_eq!(cr613_layer_index_of(Layer::Layer1a), Some(1));
    assert_eq!(cr613_layer_index_of(Layer::Layer4), Some(4));
    assert_eq!(cr613_layer_index_of(Layer::Layer7e), Some(7));
    assert_eq!(cr613_layer_index_of(Layer::Layer10Player), None);
    assert_eq!(cr613_layer_index_of(Layer::Layer11Rule), None);
}

#[test]
fn timestamp_monotonic_tiebreak_and_cycle_step_caps() {
    assert_eq!(advance_monotonic_timestamp_pure(10, 11), Ok(11));
    assert_eq!(
        advance_monotonic_timestamp_pure(10, 10),
        Err(LayerBoundsError::NonMonotonicTimestamp { prev: 10, next: 10 })
    );
    assert_eq!(
        next_timestamp_checked_pure(u64::MAX),
        Err(LayerBoundsError::TimestampOverflow)
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(5, 99, 6, 1),
        TimestampTieBreakWinner::First
    );
    assert_eq!(
        compare_timestamp_tiebreak_pure(5, 2, 5, 1),
        TimestampTieBreakWinner::Second
    );

    assert_eq!(clamp_cycle_step_cap_pure(0), MIN_CYCLE_STEP_CAP);
    assert_eq!(clamp_cycle_step_cap_pure(u32::MAX), MAX_CYCLE_STEP_CAP);
    assert_eq!(step_cycle_detector_pure(0, DEFAULT_CYCLE_STEP_CAP), Ok(1));
    assert_eq!(
        step_cycle_detector_pure(4, 4),
        Err(LayerBoundsError::CycleStepCapExhausted { steps: 4, cap: 4 })
    );
}
