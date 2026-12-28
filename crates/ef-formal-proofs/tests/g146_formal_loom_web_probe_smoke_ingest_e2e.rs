//! G146 E2E coverage for `ef-formal-proofs`: deterministic formal showcase,
//! clamped math models, and zero-escape invariant registry checks.

#![forbid(unsafe_code)]

use ef_formal_proofs::{
    KANI_HARNESS_COUNT, RATING_CAP, RATING_FLOOR, clamp_rating, run_formal_proofs_showcase,
};

#[test]
fn formal_proofs_showcase_and_clamped_models_are_deterministic() {
    const {
        assert!(KANI_HARNESS_COUNT > 0);
    }
    assert_eq!(clamp_rating(0), RATING_FLOOR);
    assert_eq!(clamp_rating(u32::MAX), RATING_CAP);

    let a = run_formal_proofs_showcase();
    let b = run_formal_proofs_showcase();
    assert_eq!(a, b);
}
