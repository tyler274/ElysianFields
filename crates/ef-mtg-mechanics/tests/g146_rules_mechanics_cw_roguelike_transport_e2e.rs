#![forbid(unsafe_code)]
//! G146.37 end-to-end QA suite for `ef-mtg-mechanics`:
//! - Deterministic CR 613 layer/sublayer clamping, DFC flip parity, and Saga chapter stepping

use ef_mtg_mechanics::{
    Cr613Layer, apply_dfc_flips_pure, normalize_cr613_sublayer, run_mechanics_parity_suite,
    saga_chapter_step_pure,
};

#[test]
fn mechanics_parity_cr613_dfc_and_saga_invariants_hold() {
    let r1 = run_mechanics_parity_suite();
    let r2 = run_mechanics_parity_suite();
    assert_eq!(r1, r2);
    assert!(r1.all_passed);

    let layer7 = Cr613Layer::from_u8(7).expect("layer 7");
    assert_eq!(normalize_cr613_sublayer(layer7, u8::MAX), 4);
    assert_eq!(apply_dfc_flips_pure(10, 0, 2), (10, 0));
    assert_eq!(apply_dfc_flips_pure(10, 0, 3), (10, 1));
    assert!(saga_chapter_step_pure(2, 1, 3, false).should_sacrifice);
    assert!(!saga_chapter_step_pure(2, 1, 3, true).should_sacrifice);
}
