#![forbid(unsafe_code)]
//! Regression tests for `ef-draft-sealed-gui-ux` audit findings.

use ef_draft_sealed_gui_ux::{
    CardPool, DraftColor, LimitedDeckbuilderState, PassDirection, pass_target_seat,
    passing_from_seat,
};

#[test]
fn pass_neighbor_helpers_never_overflow_for_extreme_seat_indices() {
    assert_eq!(pass_target_seat(usize::MAX, 8, PassDirection::Left), 0);
    assert_eq!(pass_target_seat(usize::MAX, 8, PassDirection::Right), 6);
    assert_eq!(passing_from_seat(usize::MAX, 8, PassDirection::Left), 6);
    assert_eq!(passing_from_seat(usize::MAX, 8, PassDirection::Right), 0);
    assert_eq!(
        pass_target_seat(0, usize::MAX, PassDirection::Right),
        usize::MAX - 1
    );
    assert_eq!(
        pass_target_seat(usize::MAX - 1, usize::MAX, PassDirection::Left),
        0
    );
    assert_eq!(
        passing_from_seat(0, usize::MAX, PassDirection::Left),
        usize::MAX - 1
    );
    assert_eq!(pass_target_seat(5, 0, PassDirection::Left), 0);
    assert_eq!(passing_from_seat(5, 0, PassDirection::Right), 0);
}

#[test]
fn deckbuilder_counts_saturate_with_extreme_basic_land_totals() {
    let mut builder =
        LimitedDeckbuilderState::open_standard_sealed(CardPool::from_hsr_combined(), 7)
            .expect("sealed pool opens");
    for color in DraftColor::ALL {
        builder.set_basic_land(color, u32::MAX);
    }
    let first_uid = builder.pool_cards[0].uid;
    builder.move_to_mainboard(first_uid).expect("moves card");

    let count = builder.mainboard_count();
    let status = builder.legality_status();
    assert!(count >= u32::MAX as usize);
    assert_eq!(status.current_mainboard, count);
    assert!(status.is_legal);
}
