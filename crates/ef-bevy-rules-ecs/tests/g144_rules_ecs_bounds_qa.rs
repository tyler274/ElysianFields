#![forbid(unsafe_code)]

use ef_bevy_rules_ecs::{
    MAX_SBA_ITERATIONS, MAX_TRIGGER_QUEUE_CAP, MIN_SBA_ITERATIONS, MIN_TRIGGER_QUEUE_CAP,
    RulesEcsBoundsError, admit_triggers_bounded_pure, clamp_sba_iteration_cap_pure,
    clamp_trigger_queue_cap_pure, cr613_layer_sort_key_pure, step_sba_iteration_pure,
};

#[test]
fn g144_rules_ecs_layer_sba_and_trigger_queue_bounds() {
    assert_eq!(clamp_sba_iteration_cap_pure(0), MIN_SBA_ITERATIONS);
    assert_eq!(clamp_sba_iteration_cap_pure(u32::MAX), MAX_SBA_ITERATIONS);
    assert_eq!(clamp_trigger_queue_cap_pure(0), MIN_TRIGGER_QUEUE_CAP);
    assert_eq!(
        clamp_trigger_queue_cap_pure(u32::MAX),
        MAX_TRIGGER_QUEUE_CAP
    );

    assert!(matches!(
        cr613_layer_sort_key_pure(0, b'a'),
        Err(RulesEcsBoundsError::InvalidCr613Layer { .. })
    ));
    assert!(matches!(
        cr613_layer_sort_key_pure(7, b'z'),
        Err(RulesEcsBoundsError::InvalidCr613Sublayer { .. })
    ));
    let k7a = cr613_layer_sort_key_pure(7, b'a').expect("7a");
    let k7e = cr613_layer_sort_key_pure(7, b'e').expect("7e");
    assert!(k7a < k7e);

    let (next, reached) = step_sba_iteration_pure(MAX_SBA_ITERATIONS, u32::MAX);
    assert_eq!(next, MAX_SBA_ITERATIONS);
    assert!(reached);

    let admission = admit_triggers_bounded_pure(200, 100, 256);
    assert_eq!(admission.admitted, 56);
    assert_eq!(admission.dropped, 44);
    assert_eq!(admission.admitted + admission.dropped, 100);
}
