//! G142.40 QA suite for `ef-board-clarity-governor`.
//!
//! Covers bounded token-stack grouping and conservation, stack overflow
//! truncation and badge ceilings, 4-player arrow decluttering with lethal
//! priority, viewport/occlusion non-finite guards, and combo-storm parity.

#![forbid(unsafe_code)]

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget, NormalizedRect, StackVisualEntry,
    TableArrow, TacticalClarityMode, build_battlefield_layout, cluster_permanents,
};
use ef_board_clarity_governor::{
    DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, MAX_COMBO_STORM_DURATION_MS,
    MAX_DISPLAY_BADGE_MULTIPLICITY, MAX_VISIBLE_TOKEN_STACKS, MIN_SWARM_CLUSTER_THRESHOLD,
    StormPlaybackMode, SummonSilhouetteInput, TokenGroupingError, TokenStackInput,
    ViewportDimensions, check_stack_conservation_pure, clamp_badge_display_pure,
    clamp_summon_silhouettes, declutter_four_player_arrows, group_token_stacks_bounded,
    plan_combo_storm, run_board_clarity_governor_showcase, split_visible_and_overflow_pure,
    verify_storm_skip_parity,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId};

#[test]
fn token_grouping_caps_overflow_conservation_and_badge_ceilings() {
    assert_eq!(
        group_token_stacks_bounded(&[], 0),
        Err(TokenGroupingError::InvalidMaxVisibleStacks { max_visible: 0 })
    );

    // Zero-count inputs are ignored cleanly.
    let zero_only = [TokenStackInput {
        stack_key: "ghost".to_owned(),
        power: 1,
        toughness: 1,
        tapped: false,
        count: 0,
    }];
    let zero_plan =
        group_token_stacks_bounded(&zero_only, MAX_VISIBLE_TOKEN_STACKS).expect("zero plan");
    assert_eq!(zero_plan.total_input_tokens, 0);
    assert!(zero_plan.visible_stacks.is_empty());
    assert!(zero_plan.conservation_verified);
    assert!(!zero_plan.swarm_compression_active);

    // Build 24 distinct stacks exceeding MAX_VISIBLE_TOKEN_STACKS (16).
    let mut inputs = Vec::new();
    for i in 0..24_u32 {
        inputs.push(TokenStackInput {
            stack_key: format!("token_{i:02}"),
            power: (i % 5) as i32,
            toughness: ((i + 1) % 5) as i32,
            tapped: i % 2 == 0,
            count: if i == 0 { 1_500 } else { 10 + i },
        });
    }
    let mut reversed = inputs.clone();
    reversed.reverse();

    let plan_a =
        group_token_stacks_bounded(&inputs, MAX_VISIBLE_TOKEN_STACKS).expect("plan forward");
    let plan_b =
        group_token_stacks_bounded(&reversed, MAX_VISIBLE_TOKEN_STACKS).expect("plan reversed");

    assert_eq!(plan_a.visible_stacks.len(), MAX_VISIBLE_TOKEN_STACKS);
    assert_eq!(plan_a.total_group_count, 24);
    assert_eq!(plan_a.overflow_group_count, 8);
    assert!(plan_a.conservation_verified);
    assert!(plan_a.swarm_compression_active);
    assert_eq!(plan_a.digest, plan_b.digest);

    // Top multiplicity stack clamps badge at 999 while preserving exact excess.
    let top = &plan_a.visible_stacks[0];
    assert_eq!(top.total_count, 1_500);
    assert!(top.badge_capped);
    assert_eq!(top.badge_display_count, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(top.badge_excess_count, 501);

    let (vis_sum, ovf_sum) = (
        plan_a
            .visible_stacks
            .iter()
            .map(|g| g.total_count)
            .sum::<u64>(),
        plan_a.overflow_token_count,
    );
    assert!(check_stack_conservation_pure(
        vis_sum,
        ovf_sum,
        plan_a.total_input_tokens
    ));
    assert!(!check_stack_conservation_pure(u64::MAX, 1, u64::MAX));
    assert_eq!(split_visible_and_overflow_pure(10, 4), (4, 6));
    assert_eq!(clamp_badge_display_pure(10_000, 999), (999, 9_001));

    // Exact swarm threshold boundary: 1023 inactive vs 1024 active.
    let below = [TokenStackInput {
        stack_key: "soldier".to_owned(),
        power: 1,
        toughness: 1,
        tapped: false,
        count: (MIN_SWARM_CLUSTER_THRESHOLD - 1) as u32,
    }];
    let at_thresh = [TokenStackInput {
        stack_key: "soldier".to_owned(),
        power: 1,
        toughness: 1,
        tapped: false,
        count: MIN_SWARM_CLUSTER_THRESHOLD as u32,
    }];
    assert!(
        !group_token_stacks_bounded(&below, 4)
            .expect("below")
            .swarm_compression_active
    );
    assert!(
        group_token_stacks_bounded(&at_thresh, 4)
            .expect("at thresh")
            .swarm_compression_active
    );
}

fn make_arrow(
    arrow_id: u64,
    src_obj: u64,
    target_seat: u32,
    kind: ArrowKind,
    damage: i32,
    is_lethal: bool,
) -> TableArrow {
    TableArrow {
        arrow_id,
        source_object_id: ObjectId(src_obj),
        source_cluster_id: None,
        target_object_id: None,
        target_player_id: Some(PlayerId(target_seat)),
        kind,
        count: 1,
        total_damage: damage,
        is_lethal,
        is_highlighted: false,
        label: String::new(),
    }
}

#[test]
fn four_player_arrow_declutter_preserves_lethal_and_respects_budget() {
    assert!(declutter_four_player_arrows(&[], ArrowFilterMode::AllActive, 0, None).is_err());

    let arrows = vec![
        // Two matching non-lethal attack arrows bundle together.
        make_arrow(10, 100, 1, ArrowKind::AttackRed, 2, false),
        make_arrow(11, 100, 1, ArrowKind::AttackRed, 3, false),
        // Non-lethal noise arrows.
        make_arrow(12, 200, 2, ArrowKind::TriggerLinkPurple, 0, false),
        make_arrow(13, 300, 3, ArrowKind::BlockCyan, 0, false),
        make_arrow(14, 400, 1, ArrowKind::SpellTargetGold, 1, false),
        // Lethal arrow must survive a tight budget of 2.
        make_arrow(15, 500, 0, ArrowKind::AttackRed, 40, true),
    ];

    let report_a = declutter_four_player_arrows(&arrows, ArrowFilterMode::AllActive, 2, None)
        .expect("report a");
    let report_b = declutter_four_player_arrows(&arrows, ArrowFilterMode::AllActive, 2, None)
        .expect("report b");

    assert_eq!(report_a.digest, report_b.digest);
    assert!(report_a.all_within_budget);
    assert_eq!(report_a.visible_arrows.len(), 1);
    assert_eq!(report_a.collapsed_source_count, 1);
    assert_eq!(report_a.lethal_arrows_preserved, 1);
    assert!(report_a.visible_arrows[0].is_lethal);
    assert!(!report_a.seat_summaries.is_empty());

    // Hovering source 400 focuses that arrow inside HoveredOrActiveOnly mode while
    // keeping lethal threats visible (ef-arena-table-ux::build_arrow_set always
    // preserves `arrow.is_lethal` alongside hovered arrows).
    let hovered = declutter_four_player_arrows(&arrows, ArrowFilterMode::AllActive, 2, Some(400))
        .expect("hovered report");
    assert!(hovered.all_within_budget);
    assert_eq!(hovered.visible_arrows.len(), 2);
    assert!(hovered.visible_arrows[0].is_lethal);
    assert_eq!(hovered.visible_arrows[1].source_object_id, ObjectId(400));

    // Marking the spell arrow highlighted keeps both lethal and highlighted inside cap 2.
    let mut with_hl = arrows;
    with_hl[4].is_highlighted = true;
    let hl_report = declutter_four_player_arrows(&with_hl, ArrowFilterMode::AllActive, 2, None)
        .expect("highlighted report");
    assert!(hl_report.all_within_budget);
    assert_eq!(hl_report.visible_arrows.len(), 2);
    assert!(hl_report.visible_arrows[0].is_lethal);
    assert_eq!(hl_report.visible_arrows[1].source_object_id, ObjectId(400));
}

#[test]
fn occlusion_and_viewport_reject_non_finite_limits_and_tiny_viewports() {
    assert!(
        ViewportDimensions {
            width_px: 0,
            height_px: 720
        }
        .validate()
        .is_err()
    );
    assert!(
        ViewportDimensions {
            width_px: 32,
            height_px: 32
        }
        .validate()
        .is_err()
    );
    assert!(ViewportDimensions::DESKTOP_1080P.validate().is_ok());

    let layout = build_battlefield_layout(
        PlayerId(0),
        &[],
        &cluster_permanents(
            &[],
            &Board3dBudget::default(),
            TacticalClarityMode::Cinematic3d,
        ),
        CameraFocusTarget::Overview,
    );

    for bad_limit in [-0.1_f32, 1.1, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            clamp_summon_silhouettes(
                &layout,
                TacticalClarityMode::Cinematic3d,
                false,
                &[],
                bad_limit,
            )
            .is_err(),
            "expected error for limit {bad_limit}"
        );
    }

    let silhouettes = [SummonSilhouetteInput {
        silhouette_id: 7,
        label: "BadCoords".to_owned(),
        bounds: NormalizedRect {
            x: f32::NAN,
            y: f32::NEG_INFINITY,
            width: f32::INFINITY,
            height: -5.0,
        },
        requested_opacity: f32::NAN,
        requested_elevation: f32::INFINITY,
        is_priority_target: false,
    }];
    let skip_report = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::TacticalFlatOverlay,
        true,
        &silhouettes,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("skip report");
    assert!(skip_report.instant_skip);
    assert!(skip_report.all_within_occlusion_budget);
    assert!(skip_report.tactical_ghost_invariant_ok);
    assert!(skip_report.peak_zone_occlusion_fraction.is_finite());
    assert!(skip_report.silhouettes[0].hidden_by_skip);
    assert_eq!(skip_report.silhouettes[0].clamped_opacity, 0.0);
    assert_eq!(skip_report.silhouettes[0].clamped_elevation, 0.0);
}

#[test]
fn combo_storm_duration_budget_skip_parity_and_showcase_determinism() {
    let entries: Vec<StackVisualEntry> = (0..18_u64)
        .map(|i| StackVisualEntry {
            stack_id: i + 1,
            source_card_def: CardDefId("grapeshot".to_owned()),
            controller: PlayerId(0),
            ability_id: None,
            target_signature: "player:1".to_owned(),
            label: "Grapeshot".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: u32::from(i % 6 == 0),
            seat_color_hex: "#FF7B6B".to_owned(),
        })
        .collect();

    let anim = plan_combo_storm(
        &entries,
        StormPlaybackMode::CompressedAnimated,
        MAX_COMBO_STORM_DURATION_MS,
    )
    .expect("anim");
    let skip = plan_combo_storm(
        &entries,
        StormPlaybackMode::InstantSkip,
        MAX_COMBO_STORM_DURATION_MS,
    )
    .expect("skip");
    assert!(anim.total_duration_ms <= MAX_COMBO_STORM_DURATION_MS);
    assert_eq!(skip.total_duration_ms, 0);
    assert_eq!(anim.final_state_digest, skip.final_state_digest);

    let parity = verify_storm_skip_parity(&entries).expect("parity");
    assert!(parity.exact_state_parity);
    assert!(parity.exact_order_parity);
    assert!(parity.within_600ms_budget);
    assert!(parity.skip_is_zero_ms);

    let show_a = run_board_clarity_governor_showcase();
    let show_b = run_board_clarity_governor_showcase();
    assert_eq!(show_a.digest, show_b.digest);
}
