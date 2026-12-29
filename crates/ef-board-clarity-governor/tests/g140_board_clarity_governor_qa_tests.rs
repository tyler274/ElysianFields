//! Integration QA tests for `ef-board-clarity-governor` covering token-stack
//! clustering thresholds, overflow multiplicity conservation, combo-storm
//! duration caps with `0 ms` skip parity, occlusion clamping, contrast halos,
//! and deterministic showcase digests.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_arena_table_ux::{
    Board3dBudget, CameraFocusTarget, ManaPoolSummary, NormalizedRect, SeatSnapshotInput,
    StackVisualEntry, TacticalClarityMode, build_battlefield_layout,
};
use ef_arena_telemetry_hud::WCAG_AA_MIN_CONTRAST_X100;
use ef_board_clarity_governor::{
    BRIGHT_SUMMON_BACKDROP_HEX, BoardClarityError, DEFAULT_HALO_STROKE_PX,
    DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, HaloTargetRole, INSTANT_SKIP_DURATION_MS,
    MAX_COMBO_STORM_DURATION_MS, MAX_DISPLAY_BADGE_MULTIPLICITY, MAX_VISIBLE_TOKEN_STACKS,
    StormPlaybackMode, SummonSilhouetteInput, TACTICAL_FLAT_ELEVATION_CAP,
    TOKEN_STACK_GROUP_BOUNDS_KANI_HARNESS_COUNT, TokenGroupingError, TokenStackInput,
    audit_all_color_vision_profiles, check_stack_conservation_pure, clamp_badge_display_pure,
    clamp_summon_silhouettes, group_token_stacks_bounded, plan_combo_storm,
    run_board_clarity_governor_showcase, run_board_clarity_governor_showcase_json,
    select_contrast_halo_for_backdrop, split_visible_and_overflow_pure, verify_storm_skip_parity,
};
use ef_mtg_rules::{CardDefId, PlayerId};

#[test]
fn token_grouping_caps_extreme_swarm_and_conserves_multiplicity() {
    const {
        assert!(TOKEN_STACK_GROUP_BOUNDS_KANI_HARNESS_COUNT == 2);
        assert!(MAX_VISIBLE_TOKEN_STACKS == 16);
        assert!(MAX_DISPLAY_BADGE_MULTIPLICITY == 999);
    }

    assert_eq!(
        group_token_stacks_bounded(&[], 0),
        Err(TokenGroupingError::InvalidMaxVisibleStacks { max_visible: 0 })
    );

    let (vis_max, ovf_max) = split_visible_and_overflow_pure(u64::MAX, 16);
    assert_eq!(vis_max, 16);
    assert_eq!(ovf_max, u64::MAX - 16);
    let (badge_max, excess_max) =
        clamp_badge_display_pure(u64::MAX, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(badge_max, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(
        excess_max,
        u64::MAX - u64::from(MAX_DISPLAY_BADGE_MULTIPLICITY)
    );
    assert!(!check_stack_conservation_pure(u64::MAX, 1, u64::MAX));

    let mut inputs = Vec::new();
    for i in 0..24u32 {
        inputs.push(TokenStackInput {
            stack_key: format!("tok_{i:02}"),
            power: 1,
            toughness: 1,
            tapped: i % 2 == 0,
            count: if i == 0 { 5_000 } else { 10 + i },
        });
    }
    inputs.push(TokenStackInput {
        stack_key: "tok_00".to_owned(),
        power: 1,
        toughness: 1,
        tapped: true,
        count: 250,
    });
    inputs.push(TokenStackInput {
        stack_key: "zero_ignored".to_owned(),
        power: 0,
        toughness: 0,
        tapped: false,
        count: 0,
    });

    let plan = group_token_stacks_bounded(&inputs, MAX_VISIBLE_TOKEN_STACKS).expect("plan");
    assert_eq!(plan.total_group_count, 24);
    assert_eq!(plan.visible_stacks.len(), MAX_VISIBLE_TOKEN_STACKS);
    assert_eq!(plan.overflow_group_count, 8);
    assert!(plan.conservation_verified);
    assert!(plan.swarm_compression_active);
    let top = &plan.visible_stacks[0];
    assert_eq!(top.stack_key, "tok_00");
    assert_eq!(top.total_count, 5_250);
    assert_eq!(top.badge_display_count, MAX_DISPLAY_BADGE_MULTIPLICITY);
    assert_eq!(top.badge_excess_count, 4_251);
    assert!(top.badge_capped);

    let mut rev = inputs;
    rev.reverse();
    let plan_rev = group_token_stacks_bounded(&rev, MAX_VISIBLE_TOKEN_STACKS).expect("rev plan");
    assert_eq!(plan.digest, plan_rev.digest);
    assert_eq!(plan.visible_stacks, plan_rev.visible_stacks);
}

#[test]
fn combo_storm_duration_cap_and_zero_ms_skip_parity() {
    let entries: Vec<StackVisualEntry> = (1..=12u64)
        .map(|i| StackVisualEntry {
            stack_id: i,
            source_card_def: CardDefId("card.storm_ping".to_owned()),
            controller: PlayerId(1),
            ability_id: None,
            target_signature: "player:2".to_owned(),
            label: "Storm Ping".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#56B4E9".to_owned(),
        })
        .collect();

    assert!(matches!(
        plan_combo_storm(
            &entries,
            StormPlaybackMode::CompressedAnimated,
            MAX_COMBO_STORM_DURATION_MS + 1
        ),
        Err(BoardClarityError::InvalidStormDurationCap { .. })
    ));

    let parity = verify_storm_skip_parity(&entries).expect("storm parity");
    assert!(parity.exact_state_parity);
    assert!(parity.exact_order_parity);
    assert!(parity.within_600ms_budget);
    assert!(parity.skip_is_zero_ms);
    assert_eq!(parity.instant_skip_duration_ms, INSTANT_SKIP_DURATION_MS);
    assert_eq!(parity.animated_digest, parity.instant_skip_digest);
}

#[test]
fn silhouette_occlusion_clamping_contrast_and_showcase_determinism() {
    let seats: Vec<SeatSnapshotInput> = (1u32..=4)
        .map(|id| SeatSnapshotInput {
            player_id: PlayerId(id),
            display_name: format!("Seat {id}"),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 5,
            library_count: 80,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#56B4E9".to_owned(),
            is_active_turn: id == 1,
            has_priority: id == 1,
        })
        .collect();
    let _ = Board3dBudget::default();
    let layout = build_battlefield_layout(PlayerId(1), &seats, &[], CameraFocusTarget::Overview);
    let silhouettes = [SummonSilhouetteInput {
        silhouette_id: 1,
        label: "Overlapping Summon".to_owned(),
        bounds: NormalizedRect::new(0.15, 0.15, 0.70, 0.70),
        requested_opacity: 0.95,
        requested_elevation: 1.0,
        is_priority_target: true,
    }];

    let flat = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::TacticalFlatOverlay,
        false,
        &silhouettes,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("flat clamp");
    assert!(flat.tactical_ghost_invariant_ok);
    assert!(flat.all_within_occlusion_budget);
    assert!(flat.silhouettes[0].clamped_elevation <= TACTICAL_FLAT_ELEVATION_CAP);

    let skipped = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::Cinematic3d,
        true,
        &silhouettes,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("skip clamp");
    assert!(skipped.silhouettes[0].hidden_by_skip);
    assert_eq!(skipped.silhouettes[0].clamped_opacity, 0.0);

    let contrast_all = audit_all_color_vision_profiles().expect("contrast audit");
    assert_eq!(contrast_all.profiles.len(), 5);
    assert!(contrast_all.all_profiles_passed);
    let halo = select_contrast_halo_for_backdrop(
        HaloTargetRole::TargetArrowLabel,
        'A',
        "tri",
        "#FFFFFF",
        BRIGHT_SUMMON_BACKDROP_HEX,
        WCAG_AA_MIN_CONTRAST_X100,
        DEFAULT_HALO_STROKE_PX,
    )
    .expect("select halo");
    assert!(halo.halo_hex.is_ascii());

    let s1 = run_board_clarity_governor_showcase();
    let s2 = run_board_clarity_governor_showcase();
    assert_eq!(s1, s2);
    assert!(s1.all_passed);
    let json = run_board_clarity_governor_showcase_json().expect("showcase json");
    assert!(json.is_ascii());
}
