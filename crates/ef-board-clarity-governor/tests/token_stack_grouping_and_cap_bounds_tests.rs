//! Integration tests for bounded token-stack grouping, overflow badge clamping,
//! and exact multiplicity conservation.

use ef_board_clarity_governor::{
    MAX_DISPLAY_BADGE_MULTIPLICITY, TokenGroupingError, TokenStackInput,
    check_stack_conservation_pure, clamp_badge_display_pure, group_token_stacks_bounded,
    split_visible_and_overflow_pure,
};

#[test]
fn groups_identical_tokens_conserves_exact_sum_and_clamps_badge() {
    let inputs = vec![
        TokenStackInput {
            stack_key: "goblin".to_owned(),
            power: 1,
            toughness: 1,
            tapped: false,
            count: 600,
        },
        TokenStackInput {
            stack_key: "goblin".to_owned(),
            power: 1,
            toughness: 1,
            tapped: false,
            count: 550,
        },
        TokenStackInput {
            stack_key: "goblin".to_owned(),
            power: 1,
            toughness: 1,
            tapped: true,
            count: 25,
        },
        TokenStackInput {
            stack_key: "treasure".to_owned(),
            power: 0,
            toughness: 0,
            tapped: false,
            count: 10,
        },
        TokenStackInput {
            stack_key: "empty_ignored".to_owned(),
            power: 1,
            toughness: 1,
            tapped: false,
            count: 0,
        },
    ];

    let plan = group_token_stacks_bounded(&inputs, 2).expect("valid grouping plan");
    assert_eq!(plan.total_group_count, 3);
    assert_eq!(plan.visible_stacks.len(), 2);
    assert_eq!(plan.overflow_group_count, 1);
    assert_eq!(plan.overflow_token_count, 10);
    assert_eq!(plan.total_input_tokens, 1_185);
    assert!(plan.conservation_verified);
    assert!(plan.swarm_compression_active);

    // Largest stack is capped at 999 with exact excess preserved.
    let top = &plan.visible_stacks[0];
    assert_eq!(top.stack_key, "goblin");
    assert!(!top.tapped);
    assert_eq!(top.total_count, 1_150);
    assert_eq!(top.badge_display_count, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(top.badge_excess_count, 151);
    assert!(top.badge_capped);

    // Digest is deterministic across input permutations.
    let mut reversed = inputs;
    reversed.reverse();
    let plan_rev = group_token_stacks_bounded(&reversed, 2).expect("reversed plan");
    assert_eq!(plan.digest, plan_rev.digest);
    assert_eq!(plan.visible_stacks, plan_rev.visible_stacks);
}

#[test]
fn rejects_zero_visible_cap_and_verifies_scalar_conservation() {
    assert_eq!(
        group_token_stacks_bounded(&[], 0),
        Err(TokenGroupingError::InvalidMaxVisibleStacks { max_visible: 0 })
    );

    assert_eq!(split_visible_and_overflow_pure(10, 16), (10, 0));
    assert_eq!(split_visible_and_overflow_pure(25, 16), (16, 9));
    assert_eq!(clamp_badge_display_pure(42, 999), (42, 0));
    assert_eq!(clamp_badge_display_pure(1_250, 999), (999, 251));

    assert!(check_stack_conservation_pure(1_175, 10, 1_185));
    assert!(!check_stack_conservation_pure(1_175, 9, 1_185));
    assert!(!check_stack_conservation_pure(u64::MAX, 1, u64::MAX));
}
