//! Integration tests for `ef_bevy_rules_ecs::layer_order_and_sba_bounds`.

use ef_bevy_rules_ecs::{
    DEFAULT_SBA_ITERATION_CAP, DEFAULT_TRIGGER_QUEUE_CAP, MAX_CR613_SUBLAYER,
    MAX_SBA_FIXED_POINT_ITERATIONS, MAX_SBA_ITERATIONS, MAX_TRIGGER_QUEUE_CAP, MIN_CR613_SUBLAYER,
    MIN_SBA_ITERATIONS, MIN_TRIGGER_QUEUE_CAP, RULES_ECS_BOUNDS_KANI_HARNESS_COUNT,
    RulesEcsBoundsError, admit_triggers_bounded_pure, clamp_sba_iteration_cap_pure,
    clamp_trigger_queue_cap_pure, cr613_layer_sort_key_pure, cr613_sort_key_of_solver_layer,
    step_sba_iteration_pure, validate_sba_iteration_cap,
};
use ef_layer_dependency_solver::Layer;

#[test]
fn exported_cr613_layer_ordering_and_bounds_constants() {
    assert_eq!(RULES_ECS_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(MIN_CR613_SUBLAYER, b'a');
    assert_eq!(MAX_CR613_SUBLAYER, b'e');
    assert_eq!(MIN_SBA_ITERATIONS, 1);
    assert_eq!(
        DEFAULT_SBA_ITERATION_CAP,
        MAX_SBA_FIXED_POINT_ITERATIONS as u32
    );
    assert_eq!(MAX_SBA_ITERATIONS, 1_024);
    assert_eq!(MIN_TRIGGER_QUEUE_CAP, 1);
    assert_eq!(DEFAULT_TRIGGER_QUEUE_CAP, 256);
    assert_eq!(MAX_TRIGGER_QUEUE_CAP, 4_096);

    let mut last = 0_u16;
    for layer in 1_u8..=7_u8 {
        for sub in b'a'..=b'e' {
            let key = cr613_layer_sort_key_pure(layer, sub).expect("valid CR 613 key");
            assert!(key > last);
            last = key;
        }
    }
    assert!(
        cr613_sort_key_of_solver_layer(Layer::Layer1a).unwrap()
            < cr613_sort_key_of_solver_layer(Layer::Layer7e).unwrap()
    );
    assert!(matches!(
        cr613_layer_sort_key_pure(8, b'a'),
        Err(RulesEcsBoundsError::InvalidCr613Layer { layer: 8, .. })
    ));
}

#[test]
fn sba_and_trigger_queue_admission_conserve_counts() {
    assert_eq!(clamp_sba_iteration_cap_pure(0), MIN_SBA_ITERATIONS);
    assert_eq!(clamp_sba_iteration_cap_pure(99_999), MAX_SBA_ITERATIONS);
    assert!(validate_sba_iteration_cap(0).is_err());
    assert!(validate_sba_iteration_cap(DEFAULT_SBA_ITERATION_CAP).is_ok());

    let (n1, c1) = step_sba_iteration_pure(0, 1);
    assert_eq!((n1, c1), (1, true));
    let (n2, c2) = step_sba_iteration_pure(5, 1);
    assert_eq!((n2, c2), (1, true));

    assert_eq!(clamp_trigger_queue_cap_pure(0), MIN_TRIGGER_QUEUE_CAP);
    assert_eq!(clamp_trigger_queue_cap_pure(99_999), MAX_TRIGGER_QUEUE_CAP);
    let adm = admit_triggers_bounded_pure(4_090, 20, 4_096);
    assert_eq!(adm.new_depth, 4_096);
    assert_eq!(adm.admitted, 6);
    assert_eq!(adm.dropped, 14);
    assert_eq!(adm.admitted + adm.dropped, 20);
}
