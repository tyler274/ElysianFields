//! Integration tests for `ef_arena_table_ux::complex_board_clarity_ux`.

use ef_arena_table_ux::{
    ARROW_LANES_PER_SEAT, COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT, MAX_ARROW_LANES,
    STACK_FOLD_THRESHOLD, STACK_VISIBLE_BOTTOM_ITEMS, STACK_VISIBLE_TOP_ITEMS,
    TOKEN_COLLAPSE_THRESHOLD, TargetingArrowSpec, TokenGroupInput, assign_arrow_lanes,
    assign_seat_arrow_lane_pure, collapse_token_count_pure, collapse_token_groups,
    compute_stack_fold_summary, fold_stack_entries, verify_cross_seat_lanes_disjoint,
};

#[test]
fn token_collapse_preserves_exact_counts_and_badges() {
    assert_eq!(COMPLEX_BOARD_CLARITY_KANI_HARNESS_COUNT, 2);
    assert_eq!(TOKEN_COLLAPSE_THRESHOLD, 10);

    let small = collapse_token_count_pure(9);
    assert!(!small.collapsed);
    assert_eq!(small.visual_slots, 9);
    assert_eq!(small.total_tokens, 9);

    let ten = collapse_token_count_pure(10);
    assert!(ten.collapsed);
    assert_eq!(ten.visual_slots, 1);
    assert_eq!(ten.total_tokens, 10);

    let collapsed = collapse_token_groups(&[
        TokenGroupInput {
            group_id: 2,
            count: 6,
        },
        TokenGroupInput {
            group_id: 1,
            count: 5,
        },
        TokenGroupInput {
            group_id: 2,
            count: 7,
        },
        TokenGroupInput {
            group_id: 3,
            count: 0,
        },
    ]);

    assert_eq!(collapsed.len(), 2);
    assert_eq!(collapsed[0].group_id, 1);
    assert_eq!(collapsed[0].total_tokens, 5);
    assert!(!collapsed[0].collapsed);
    assert_eq!(collapsed[0].badge_label, "x5");

    assert_eq!(collapsed[1].group_id, 2);
    assert_eq!(collapsed[1].total_tokens, 13);
    assert!(collapsed[1].collapsed);
    assert_eq!(collapsed[1].visual_slots, 1);
    assert_eq!(collapsed[1].badge_label, "x13");
}

#[test]
fn targeting_arrow_lanes_are_disjoint_across_all_four_seats() {
    assert_eq!(MAX_ARROW_LANES, 16);
    assert_eq!(ARROW_LANES_PER_SEAT, 4);

    let mut arrows = Vec::new();
    let mut id = 1u32;
    for seat in 0u8..4 {
        for ord in 0u8..5 {
            arrows.push(TargetingArrowSpec {
                arrow_id: id,
                source_seat: seat,
                target_seat: (seat + 1 + (ord % 3)) % 4,
            });
            id += 1;
        }
    }

    let assigned = assign_arrow_lanes(&arrows);
    assert_eq!(assigned.len(), 20);
    assert!(verify_cross_seat_lanes_disjoint(&assigned));
    assert_eq!(assigned.iter().filter(|a| a.wrapped).count(), 4);

    for s1 in 0u8..4 {
        for s2 in 0u8..4 {
            if s1 != s2 {
                assert_ne!(
                    assign_seat_arrow_lane_pure(s1, 0),
                    assign_seat_arrow_lane_pure(s2, 0)
                );
            }
        }
    }
}

#[test]
fn stack_overflow_folding_preserves_bottom_origin_and_top_resolving_items() {
    assert_eq!(STACK_FOLD_THRESHOLD, 8);
    assert_eq!(STACK_VISIBLE_BOTTOM_ITEMS, 1);
    assert_eq!(STACK_VISIBLE_TOP_ITEMS, 3);

    let shallow: Vec<u32> = (1..=7).collect();
    let shallow_view = fold_stack_entries(&shallow);
    assert!(!shallow_view.folded);
    assert_eq!(shallow_view.hidden_middle_count, 0);
    assert_eq!(shallow_view.bottom_origin_ids, shallow);
    assert!(shallow_view.top_resolving_ids.is_empty());

    let deep: Vec<u32> = (101..=112).collect();
    let summary = compute_stack_fold_summary(deep.len());
    assert!(summary.folded);
    assert_eq!(summary.visible_bottom, 1);
    assert_eq!(summary.visible_top, 3);
    assert_eq!(summary.hidden_middle, 8);

    let view = fold_stack_entries(&deep);
    assert!(view.folded);
    assert_eq!(view.total_items, 12);
    assert_eq!(view.bottom_origin_ids, vec![101]);
    assert_eq!(view.hidden_middle_count, 8);
    assert_eq!(view.top_resolving_ids, vec![110, 111, 112]);
}
