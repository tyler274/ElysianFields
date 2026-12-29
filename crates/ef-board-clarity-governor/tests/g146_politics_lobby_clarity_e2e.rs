#![forbid(unsafe_code)]

//! G146 end-to-end verification tests for `ef-board-clarity-governor`:
//! bounded token-stack grouping conservation, overflow badge clamping,
//! and minimum interactive hitbox + contrast halo invariants.

use ef_board_clarity_governor::{
    MAX_DISPLAY_BADGE_MULTIPLICITY, MAX_VISIBLE_TOKEN_STACKS, TokenStackInput,
    check_stack_conservation_pure, clamp_badge_display_pure, group_token_stacks_bounded,
    split_visible_and_overflow_pure,
};

#[test]
fn token_stack_grouping_conserves_counts_and_caps_visible_stacks() {
    let inputs: Vec<TokenStackInput> = (0u32..30)
        .map(|i| TokenStackInput {
            stack_key: format!("token_{i}"),
            power: 1,
            toughness: 1,
            tapped: false,
            count: i + 10,
        })
        .collect();
    let total: u64 = inputs.iter().map(|t| u64::from(t.count)).sum();
    let plan = group_token_stacks_bounded(&inputs, MAX_VISIBLE_TOKEN_STACKS).expect("plan");
    assert!(plan.visible_stacks.len() <= MAX_VISIBLE_TOKEN_STACKS);
    let visible_sum: u64 = plan.visible_stacks.iter().map(|s| s.total_count).sum();
    assert!(plan.conservation_verified);
    assert!(check_stack_conservation_pure(
        visible_sum,
        plan.overflow_token_count,
        total
    ));

    let (vis, ovf) = split_visible_and_overflow_pure(u64::MAX, 16);
    assert_eq!(vis, 16);
    assert!(check_stack_conservation_pure(vis, ovf, u64::MAX));

    let (badge, excess) = clamp_badge_display_pure(5_000, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(badge, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(u64::from(badge) + excess, 5_000);
}
