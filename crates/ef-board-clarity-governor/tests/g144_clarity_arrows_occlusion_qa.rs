#![forbid(unsafe_code)]

//! G144 QA suite verifying arrow budget bounds, non-finite silhouette occlusion
//! guards, and extreme token-stack conservation in `ef-board-clarity-governor`.

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget, NormalizedRect,
    SeatSnapshotInput, TableArrow, TacticalClarityMode, build_battlefield_layout,
    cluster_permanents,
};
use ef_board_clarity_governor::{
    BoardClarityError, DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, SummonSilhouetteInput,
    TokenGroupingError, TokenStackInput, clamp_summon_silhouettes, declutter_four_player_arrows,
    group_token_stacks_bounded,
};
use ef_mtg_rules::{ObjectId, PlayerId};

#[test]
fn arrow_declutter_enforces_budget_lethal_priority_and_rejects_zero_cap() {
    let mut arrows = Vec::new();
    for i in 0..20_u64 {
        arrows.push(TableArrow {
            arrow_id: i + 1,
            kind: ArrowKind::AttackRed,
            source_cluster_id: Some(100 + i),
            source_object_id: ObjectId(1_000 + i),
            target_player_id: Some(PlayerId(2)),
            target_object_id: None,
            count: 1,
            total_damage: if i == 19 { 50 } else { 2 },
            is_lethal: i == 19,
            label: String::new(),
            is_highlighted: false,
        });
    }

    assert!(matches!(
        declutter_four_player_arrows(&arrows, ArrowFilterMode::AllActive, 0, None),
        Err(BoardClarityError::InvalidArrowBudget {
            max_visible_arrows: 0
        })
    ));

    let rep_a = declutter_four_player_arrows(&arrows, ArrowFilterMode::AllActive, 4, None)
        .expect("valid arrow declutter");
    let rep_b = declutter_four_player_arrows(&arrows, ArrowFilterMode::AllActive, 4, None)
        .expect("deterministic repeat");
    assert_eq!(rep_a.digest, rep_b.digest);
    assert!(rep_a.all_within_budget);
    assert!(rep_a.visible_arrows.len() <= 4);
    assert_eq!(rep_a.lethal_arrows_preserved, 1);
    assert!(rep_a.visible_arrows[0].is_lethal);
}

#[test]
fn occlusion_sanitizes_non_finite_inputs_and_tokens_conserve_u32_max() {
    let seats: Vec<SeatSnapshotInput> = Vec::new();
    let clusters = cluster_permanents(
        &[],
        &Board3dBudget::default(),
        TacticalClarityMode::CombatFocus3d,
    );
    let layout =
        build_battlefield_layout(PlayerId(1), &seats, &clusters, CameraFocusTarget::Overview);

    assert!(matches!(
        clamp_summon_silhouettes(
            &layout,
            TacticalClarityMode::CombatFocus3d,
            false,
            &[],
            f32::NAN
        ),
        Err(BoardClarityError::InvalidOcclusionLimit { .. })
    ));

    let bad_sil = vec![SummonSilhouetteInput {
        silhouette_id: 7,
        label: "NaN Silhouette".to_owned(),
        bounds: NormalizedRect::new(f32::NAN, f32::INFINITY, f32::NAN, f32::NEG_INFINITY),
        requested_opacity: f32::NAN,
        requested_elevation: f32::INFINITY,
        is_priority_target: true,
    }];
    let occ = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::CombatFocus3d,
        false,
        &bad_sil,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("non-finite silhouette should sanitize cleanly");
    assert!(occ.all_within_occlusion_budget);
    assert_eq!(occ.silhouettes[0].clamped_opacity, 0.0);
    assert_eq!(occ.silhouettes[0].clamped_elevation, 0.0);

    assert_eq!(
        group_token_stacks_bounded(&[], 0),
        Err(TokenGroupingError::InvalidMaxVisibleStacks { max_visible: 0 })
    );

    let inputs = vec![
        TokenStackInput {
            stack_key: "Thopter".to_owned(),
            power: 1,
            toughness: 1,
            tapped: false,
            count: u32::MAX,
        },
        TokenStackInput {
            stack_key: "Soldier".to_owned(),
            power: 1,
            toughness: 1,
            tapped: false,
            count: u32::MAX,
        },
    ];
    let plan = group_token_stacks_bounded(&inputs, 1).expect("extreme token grouping");
    assert!(plan.conservation_verified);
    assert_eq!(plan.visible_stacks.len(), 1);
    assert_eq!(plan.overflow_group_count, 1);
    assert_eq!(plan.overflow_token_count, u64::from(u32::MAX));
    assert!(plan.visible_stacks[0].badge_capped);
}
