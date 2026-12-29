#![forbid(unsafe_code)]

//! G144 QA verifying lethal-arrow preservation under complex 4p Commander boards,
//! disjoint cross-seat arrow lane allocation, token collapsing, and stack folding.

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, COMMANDER_SEAT_COUNT, STACK_FOLD_THRESHOLD,
    TOKEN_COLLAPSE_THRESHOLD, TableArrow, TargetingArrowSpec, TokenGroupInput, assign_arrow_lanes,
    build_arrow_set, collapse_token_count_pure, collapse_token_groups, fold_stack_entries,
    format_arrow_label, verify_cross_seat_lanes_disjoint,
};
use ef_mtg_rules::{ObjectId, PlayerId};

fn make_arrow(
    arrow_id: u64,
    src: u64,
    target_seat: u32,
    kind: ArrowKind,
    damage: i32,
    is_lethal: bool,
    is_highlighted: bool,
) -> TableArrow {
    TableArrow {
        arrow_id,
        kind,
        source_cluster_id: Some(src),
        source_object_id: ObjectId(src),
        target_player_id: Some(PlayerId(target_seat)),
        target_object_id: None,
        count: 1,
        total_damage: damage,
        is_lethal,
        label: format_arrow_label(1, &format!("Seat {target_seat}"), damage, is_lethal),
        is_highlighted,
    }
}

#[test]
fn complex_4p_commander_arrows_keep_disjoint_lanes_and_lethal_visibility() {
    let mut specs = Vec::new();
    for seat in 0..COMMANDER_SEAT_COUNT {
        specs.push(TargetingArrowSpec {
            arrow_id: u32::from(seat) + 1,
            source_seat: seat,
            target_seat: (seat + 1) % COMMANDER_SEAT_COUNT,
        });
    }
    let assigned = assign_arrow_lanes(&specs);
    assert_eq!(assigned.len(), COMMANDER_SEAT_COUNT as usize);
    assert!(verify_cross_seat_lanes_disjoint(&assigned));

    let arrows = vec![
        make_arrow(1, 10, 1, ArrowKind::AttackRed, 45, true, false),
        make_arrow(2, 20, 2, ArrowKind::SpellTargetGold, 3, false, false),
        make_arrow(3, 30, 3, ArrowKind::TriggerLinkPurple, 0, false, false),
        make_arrow(4, 40, 0, ArrowKind::AttackRed, 21, true, false),
        make_arrow(5, 50, 2, ArrowKind::BlockCyan, 0, false, false),
    ];
    let set = build_arrow_set(&arrows, ArrowFilterMode::AllActive, 2, Some(20));
    assert_eq!(
        set.effective_filter_mode,
        ArrowFilterMode::HoveredOrActiveOnly
    );
    let visible: Vec<u64> = set.visible_arrows.iter().map(|a| a.arrow_id).collect();
    assert_eq!(visible, vec![1, 2, 4]);
    assert_eq!(set.hidden_count, 2);
}

#[test]
fn token_collapsing_and_stack_folding_conserve_counts_cleanly() {
    let outcome = collapse_token_count_pure(TOKEN_COLLAPSE_THRESHOLD + 5);
    assert!(outcome.collapsed);
    assert_eq!(outcome.total_tokens, TOKEN_COLLAPSE_THRESHOLD + 5);

    let groups = collapse_token_groups(&[TokenGroupInput {
        group_id: 7,
        count: TOKEN_COLLAPSE_THRESHOLD + 12,
    }]);
    assert_eq!(groups.len(), 1);
    assert!(groups[0].collapsed);
    assert_eq!(groups[0].total_tokens, TOKEN_COLLAPSE_THRESHOLD + 12);

    let stack_items: Vec<u32> = (0..(STACK_FOLD_THRESHOLD + 4)).map(|i| i as u32).collect();
    let folded = fold_stack_entries(&stack_items);
    assert!(folded.folded);
    assert_eq!(folded.total_items, stack_items.len());
    assert_eq!(
        folded.top_resolving_ids.len()
            + folded.hidden_middle_count
            + folded.bottom_origin_ids.len(),
        stack_items.len()
    );
}
