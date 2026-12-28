//! G146 E2E coverage for `ef-mtg-corpus`: deterministic 4-seat permutation
//! bijection verification and digest parity.

#![forbid(unsafe_code)]

use ef_mtg_corpus::{
    FOUR_SEAT_PERMUTATION_COUNT, is_valid_four_seat_permutation, verify_all_four_seat_permutations,
};

#[test]
fn corpus_four_seat_permutations_are_bijective_and_deterministic() {
    assert!(is_valid_four_seat_permutation([0, 1, 2, 3]));
    assert!(!is_valid_four_seat_permutation([0, 1, 1, 3]));
    let a = verify_all_four_seat_permutations();
    let b = verify_all_four_seat_permutations();
    assert_eq!(a.total_checked, FOUR_SEAT_PERMUTATION_COUNT);
    assert!(a.all_bijective && a.all_distinct);
    assert_eq!(a, b);
}
