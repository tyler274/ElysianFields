#![forbid(unsafe_code)]

use ef_mtg_corpus::{
    FOUR_SEAT_PERMUTATION_COUNT, SeatPermutationError, all_four_seat_permutations,
    canonical_four_seat_mapping, is_valid_four_seat_permutation, verify_all_four_seat_permutations,
};

#[test]
fn g144_corpus_four_seat_permutation_bijection_and_rejections() {
    let all = all_four_seat_permutations();
    assert_eq!(all.len(), FOUR_SEAT_PERMUTATION_COUNT);
    for perm in all {
        assert!(is_valid_four_seat_permutation(perm));
        let inv = canonical_four_seat_mapping(perm).expect("valid perm");
        for i in 0..4 {
            assert_eq!(perm[inv[i] as usize] as usize, i);
        }
    }
    assert_eq!(
        canonical_four_seat_mapping([0, 1, 2, 4]),
        Err(SeatPermutationError::SeatOutOfBounds { seat: 4 })
    );
    assert_eq!(
        canonical_four_seat_mapping([0, 1, 1, 3]),
        Err(SeatPermutationError::DuplicateSeat { seat: 1 })
    );
    let audit = verify_all_four_seat_permutations();
    assert!(audit.all_bijective);
    assert!(audit.all_distinct);
    assert_eq!(audit.total_checked, FOUR_SEAT_PERMUTATION_COUNT);
}
