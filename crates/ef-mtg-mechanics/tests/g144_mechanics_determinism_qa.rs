#![forbid(unsafe_code)]

use ef_mtg_mechanics::{
    Cr613Layer, apply_dfc_flips_pure, normalize_cr613_sublayer, run_mechanics_parity_suite,
    saga_chapter_step_pure,
};

#[test]
fn g144_mechanics_parity_and_layer_sublayer_bounds() {
    let r1 = run_mechanics_parity_suite();
    let r2 = run_mechanics_parity_suite();
    assert_eq!(r1, r2);
    assert!(r1.all_passed);

    let layer7 = Cr613Layer::from_u8(7).expect("layer 7");
    assert_eq!(normalize_cr613_sublayer(layer7, 255), 4);
    assert_eq!(apply_dfc_flips_pure(42, 0, 2), (42, 0));
    assert_eq!(apply_dfc_flips_pure(42, 0, 3), (42, 1));

    let step = saga_chapter_step_pure(1, 1, 3, false);
    assert!(!step.should_sacrifice);
    let final_step = saga_chapter_step_pure(2, 1, 3, false);
    assert!(final_step.should_sacrifice);
    let blocked = saga_chapter_step_pure(2, 1, 3, true);
    assert!(blocked.blocked_by_stack);
    assert!(!blocked.should_sacrifice);
}
