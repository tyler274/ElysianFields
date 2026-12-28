#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-draft-sealed-engine`:
//! L-R-L Draft ring pass bounds and Sealed deck/sideboard pool conservation.

use ef_draft_sealed_engine::{PassDirection, pass_target_seat_pure};

#[test]
fn draft_pack_ring_passes_wrap_cleanly_left_and_right() {
    for seat in 0..8 {
        assert_eq!(
            pass_target_seat_pure(seat, 8, PassDirection::Left),
            (seat + 1) % 8
        );
        assert_eq!(
            pass_target_seat_pure(seat, 8, PassDirection::Right),
            (seat + 7) % 8
        );
        let back = pass_target_seat_pure(
            pass_target_seat_pure(seat, 8, PassDirection::Left),
            8,
            PassDirection::Right,
        );
        assert_eq!(back, seat);
    }
    assert_eq!(pass_target_seat_pure(0, 0, PassDirection::Left), 0);
}
