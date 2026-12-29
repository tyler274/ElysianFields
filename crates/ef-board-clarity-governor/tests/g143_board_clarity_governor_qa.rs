//! G143.31 QA suite for `ef-board-clarity-governor`:
//! - Bounded token-stack grouping, visible stack cap, overflow conservation, and badge clamping
//! - Zero-cap rejection and `u64` overflow-checked conservation math
//! - Deterministic `run_board_clarity_governor_showcase()` report parity

#![forbid(unsafe_code)]

use ef_board_clarity_governor::{
    BoardClarityError, MAX_COMBO_STORM_DURATION_MS, MAX_DISPLAY_BADGE_MULTIPLICITY,
    MAX_VISIBLE_TOKEN_STACKS, SHOWCASE_SWARM_TOKEN_COUNT, StormPlaybackMode, TokenGroupingError,
    TokenStackInput, check_stack_conservation_pure, clamp_badge_display_pure,
    group_token_stacks_bounded, plan_combo_storm, run_board_clarity_governor_showcase,
    split_visible_and_overflow_pure,
};

#[test]
fn token_stack_grouping_conserves_counts_caps_visible_and_clamps_badges() {
    assert_eq!(
        group_token_stacks_bounded(&[], 0),
        Err(TokenGroupingError::InvalidMaxVisibleStacks { max_visible: 0 })
    );
    assert_eq!(split_visible_and_overflow_pure(100, 16), (16, 84));
    assert_eq!(split_visible_and_overflow_pure(12, 16), (12, 0));
    assert_eq!(
        clamp_badge_display_pure(1_250, MAX_DISPLAY_BADGE_MULTIPLICITY),
        (MAX_DISPLAY_BADGE_MULTIPLICITY, 251)
    );
    assert!(check_stack_conservation_pure(16, 84, 100));
    assert!(!check_stack_conservation_pure(u64::MAX, 1, u64::MAX));

    let mut inputs: Vec<TokenStackInput> = (0..(MAX_VISIBLE_TOKEN_STACKS + 6))
        .map(|idx| TokenStackInput {
            stack_key: format!("token-{idx:02}"),
            power: 1,
            toughness: 1,
            tapped: false,
            count: (idx as u32 + 1) * 10,
        })
        .collect();
    inputs.push(TokenStackInput {
        stack_key: "token-huge".to_owned(),
        power: 2,
        toughness: 2,
        tapped: false,
        count: 1_500,
    });
    // Zero-count inputs are ignored cleanly.
    inputs.push(TokenStackInput {
        stack_key: "token-zero".to_owned(),
        power: 1,
        toughness: 1,
        tapped: false,
        count: 0,
    });

    let plan_a =
        group_token_stacks_bounded(&inputs, MAX_VISIBLE_TOKEN_STACKS).expect("grouping plan a");
    let plan_b =
        group_token_stacks_bounded(&inputs, MAX_VISIBLE_TOKEN_STACKS).expect("grouping plan b");
    assert_eq!(plan_a, plan_b);
    assert_eq!(plan_a.visible_stacks.len(), MAX_VISIBLE_TOKEN_STACKS);
    assert_eq!(plan_a.overflow_group_count, 7);
    assert!(plan_a.conservation_verified);
    assert!(plan_a.swarm_compression_active);
    let vis_sum: u64 = plan_a.visible_stacks.iter().map(|s| s.total_count).sum();
    assert!(check_stack_conservation_pure(
        vis_sum,
        plan_a.overflow_token_count,
        plan_a.total_input_tokens
    ));
    assert_eq!(plan_a.visible_stacks[0].stack_key, "token-huge");
    assert!(plan_a.visible_stacks[0].badge_capped);
    assert_eq!(
        plan_a.visible_stacks[0].badge_display_count,
        MAX_DISPLAY_BADGE_MULTIPLICITY
    );
}

#[test]
fn storm_duration_cap_rejects_excessive_duration_and_showcase_is_deterministic() {
    assert!(matches!(
        plan_combo_storm(
            &[],
            StormPlaybackMode::CompressedAnimated,
            MAX_COMBO_STORM_DURATION_MS + 1
        ),
        Err(BoardClarityError::InvalidStormDurationCap { .. })
    ));

    let rep_a = run_board_clarity_governor_showcase();
    let rep_b = run_board_clarity_governor_showcase();
    assert_eq!(rep_a, rep_b);
    assert!(rep_a.hitboxes_ok);
    assert!(rep_a.contrast_halos_ok);
    assert_eq!(rep_a.swarm_token_count, SHOWCASE_SWARM_TOKEN_COUNT);
}
