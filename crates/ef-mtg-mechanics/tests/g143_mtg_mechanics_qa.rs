#![forbid(unsafe_code)]

use ef_mtg_mechanics::{
    LayerGuardError, MAX_CR613_LAYER, MAX_CR613_SUBLAYER_ORDER, MIN_CR613_LAYER,
    apply_dfc_flips_pure, legend_group_survivor_count, run_mechanics_parity_suite,
    saga_chapter_step_pure, toggle_face_u8, validate_cr613_layer_and_sublayer,
};

#[test]
fn legend_saga_and_cr613_layer_guards_enforce_uniqueness_and_monotonicity() {
    let valid = legend_group_survivor_count(4, 2);
    assert!(valid.valid);
    assert_eq!(valid.kept_count, 1);
    assert_eq!(valid.binned_count, 3);
    assert!(!legend_group_survivor_count(0, 0).valid);
    assert!(!legend_group_survivor_count(2, 2).valid);

    let on_stack = saga_chapter_step_pure(2, 1, 3, true);
    assert_eq!(on_stack.new_lore, 3);
    assert_eq!(on_stack.triggered_chapter_count, 1);
    assert!(!on_stack.should_sacrifice);
    assert!(on_stack.blocked_by_stack);

    let cleared = saga_chapter_step_pure(2, 1, 3, false);
    assert!(cleared.should_sacrifice);
    assert!(!cleared.blocked_by_stack);

    assert_eq!(toggle_face_u8(0), 1);
    assert_eq!(toggle_face_u8(1), 0);
    assert_eq!(apply_dfc_flips_pure(42, 0, 2), (42, 0));
    assert_eq!(apply_dfc_flips_pure(42, 0, 3), (42, 1));

    assert_eq!(
        validate_cr613_layer_and_sublayer(0, 0),
        Err(LayerGuardError::InvalidCr613Layer { layer: 0 })
    );
    assert_eq!(
        validate_cr613_layer_and_sublayer(MAX_CR613_LAYER + 1, 0),
        Err(LayerGuardError::InvalidCr613Layer {
            layer: MAX_CR613_LAYER + 1,
        })
    );
    assert!(validate_cr613_layer_and_sublayer(MIN_CR613_LAYER, 0).is_ok());
    assert!(validate_cr613_layer_and_sublayer(MAX_CR613_LAYER, MAX_CR613_SUBLAYER_ORDER).is_ok());
    assert!(matches!(
        validate_cr613_layer_and_sublayer(MAX_CR613_LAYER, MAX_CR613_SUBLAYER_ORDER + 1),
        Err(LayerGuardError::InvalidCr613Sublayer { .. })
    ));
}

#[test]
fn mechanics_parity_suite_passes_all_modules_with_pure_ascii_output() {
    let a = run_mechanics_parity_suite();
    let b = run_mechanics_parity_suite();
    assert_eq!(a, b);
    assert!(a.all_passed);
    assert_eq!(a.passed, a.total);
    for check in &a.checks {
        assert!(check.passed);
        assert!(check.rule.starts_with("CR "));
        assert!(check.detail.is_ascii());
    }
    assert!(serde_json::to_string(&a).expect("json").is_ascii());
}
