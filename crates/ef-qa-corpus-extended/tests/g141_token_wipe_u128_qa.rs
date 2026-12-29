//! G141 regression tests verifying lossless `u128` token wipe conservation
//! arithmetic across `u64::MAX` boundaries in `ef-qa-corpus-extended`.

#![forbid(unsafe_code)]

use ef_qa_corpus_extended::{
    check_token_wipe_conservation_pure, check_token_wipe_conservation_u128_pure,
};

#[test]
fn token_wipe_u128_preserves_exact_totals_past_u64_max() {
    let max_u64 = u64::MAX as u128;

    // Two full u64::MAX spawns survive without silent saturation or wrap.
    assert_eq!(
        check_token_wipe_conservation_u128_pure(u64::MAX, u64::MAX, 0, 0),
        (max_u64 * 2, 0, true)
    );

    // Partial wipe across u64::MAX boundary conserves exact u128 totals.
    assert_eq!(
        check_token_wipe_conservation_u128_pure(u64::MAX, 1, u64::MAX, 0),
        (1, max_u64, true)
    );

    // Full wipe of 2 * u64::MAX destroys exact 2 * u64::MAX tokens.
    assert_eq!(
        check_token_wipe_conservation_u128_pure(u64::MAX, u64::MAX, u64::MAX, u64::MAX),
        (0, max_u64 * 2, true)
    );

    // Overkill wipe past u64::MAX never destroys more than spawned.
    assert_eq!(
        check_token_wipe_conservation_u128_pure(u64::MAX, 42, u64::MAX, 999),
        (0, max_u64 + 42, true)
    );

    // Asymmetric split where surviving fits in u64 and destroyed equals u64::MAX.
    let (surv_u128, dest_u128, ok_u128) =
        check_token_wipe_conservation_u128_pure(u64::MAX, 5, 10, 0);
    assert!(ok_u128);
    assert_eq!(surv_u128, (max_u64 - 10) + 5);
    assert_eq!(dest_u128, 10);
    assert_eq!(surv_u128 + dest_u128, max_u64 + 5);
}

#[test]
fn token_wipe_legacy_u64_tuple_uses_u128_conservation_and_clamps_projection() {
    // Legacy signature preserves (u64::MAX, 0, true) on u64::MAX + 1 surviving.
    assert_eq!(
        check_token_wipe_conservation_pure(u64::MAX, 1, 0, 0),
        (u64::MAX, 0, true)
    );

    // Legacy signature preserves exact values whenever totals fit in u64.
    assert_eq!(
        check_token_wipe_conservation_pure(u64::MAX - 10, 10, u64::MAX - 10, 0),
        (10, u64::MAX - 10, true)
    );

    // Legacy signature clamps destroyed projection to u64::MAX while keeping conserved = true.
    assert_eq!(
        check_token_wipe_conservation_pure(u64::MAX, u64::MAX, u64::MAX, u64::MAX),
        (0, u64::MAX, true)
    );

    // Zero case remains trivial and conserved.
    assert_eq!(check_token_wipe_conservation_pure(0, 0, 0, 0), (0, 0, true));
}
