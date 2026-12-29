//! Regression QA suite for `ef-vrm-summon-rig-bridge` covering `GarmentDepthGrid`
//! non-finite safety, spring/bone bounds, spawn-transform clamping, material table
//! validation, and showcase/choreography digest determinism.

#![forbid(unsafe_code)]

use std::f32::consts::{PI, TAU};

use ef_cloth_hair_sim::HairSupportZone;
use ef_rig_anim::HumanoidBone;
use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind};
use ef_vrm_summon_rig_bridge::{
    GarmentDepthGrid, HairContactSolver, MAX_RIG_BONES, MAX_SPRING_BONE_CHAIN_NODES,
    MAX_SUMMON_SCALE, MAX_TOTAL_SPRING_BONE_NODES, MIN_SUMMON_SCALE, RayRule,
    SPRING_DAMPING_BPS_SCALE, SpringBoneChain, SpringBoneNode, StageSlot, SummonCardAnchor,
    TABLETOP_HALF_EXTENT_X, TABLETOP_HALF_EXTENT_Z, TABLETOP_MAX_Y, TABLETOP_MIN_Y,
    VrmRigBoundError, VrmSummonError, apply_spring_damping_velocity_pure,
    build_default_summon_binding, build_summon_choreography_plan, clamp_spring_damping_bps_pure,
    compute_spawn_transform, default_summon_material_table, evaluate_hosiery_material,
    preview_spring_bone_hair_sim, release_active_rigs_bounded_pure,
    reserve_active_rigs_bounded_pure, run_vrm_summon_rig_showcase, validate_material_table,
    validate_spring_bone_chain, validate_spring_chain_node_count_pure,
    validate_summon_choreography_plan, validate_vrm_bone_index_pure,
};

#[test]
fn garment_depth_grid_and_hair_solver_non_finite_guards() {
    let grid = GarmentDepthGrid::new();
    for sample in [
        [f32::NAN, 1.2, 0.0],
        [0.0, f32::INFINITY, 0.0],
        [f32::NEG_INFINITY, 1.2, 0.0],
        [0.0, 1.2, f32::NAN],
    ] {
        let depth = grid.depth(sample);
        assert!(depth.is_finite(), "depth must stay finite for {sample:?}");
        assert_eq!(depth, -1.0);
    }

    let mut solver = HairContactSolver::new_empty();
    // First frame initializes and returns true.
    assert!(solver.advance_springs(0.0, [0.0, 0.0, 0.0, 1.0]));
    // Non-finite and zero quaternions sanitize cleanly to identity without triggering a reset.
    assert!(!solver.advance_springs(16.0, [f32::NAN, 0.0, 0.0, 1.0]));
    assert!(!solver.advance_springs(32.0, [0.0, 0.0, 0.0, 0.0]));
    // Non-finite, regressive, and large-gap timestamps trigger safe hitch resets.
    assert!(solver.advance_springs(f64::NAN, [0.0, 0.0, 0.0, 1.0]));
    assert!(solver.advance_springs(1.0, [0.0, 0.0, 0.0, 1.0]));
    assert!(solver.advance_springs(500.0, [0.0, 0.0, 0.0, 1.0]));
    assert!(solver.hitch_reset_count() >= 3);

    let binding = build_default_summon_binding("qa_actor", "QA Actor", 42, StageSlot::Center, 1.0)
        .expect("default binding builds");

    let mut empty_chain =
        SpringBoneChain::default_chain("empty", HumanoidBone::Head, HairSupportZone::Head, 1, 0.05);
    empty_chain.nodes.clear();
    assert!(matches!(
        validate_spring_bone_chain(&empty_chain, &binding.skeleton),
        Err(VrmSummonError::InvalidSpringBoneChain { .. })
    ));

    let mut huge_chain = SpringBoneChain::default_chain(
        "huge",
        HumanoidBone::Head,
        HairSupportZone::Head,
        MAX_SPRING_BONE_CHAIN_NODES,
        0.05,
    );
    huge_chain.nodes.push(SpringBoneNode {
        name: "overflow".to_owned(),
        local_offset: [0.0, -0.05, 0.0],
        hit_radius: 0.01,
    });
    assert!(matches!(
        validate_spring_bone_chain(&huge_chain, &binding.skeleton),
        Err(VrmSummonError::InvalidSpringBoneChain { .. })
    ));

    let mut bad_offset = SpringBoneChain::default_chain(
        "bad_offset",
        HumanoidBone::Head,
        HairSupportZone::Head,
        1,
        0.05,
    );
    bad_offset.nodes[0].local_offset = [f32::NAN, -0.05, 0.0];
    assert!(matches!(
        validate_spring_bone_chain(&bad_offset, &binding.skeleton),
        Err(VrmSummonError::NonFiniteValue { .. })
    ));

    let mut neg_radius = SpringBoneChain::default_chain(
        "neg_radius",
        HumanoidBone::Head,
        HairSupportZone::Head,
        1,
        0.05,
    );
    neg_radius.nodes[0].hit_radius = -0.01;
    assert!(matches!(
        validate_spring_bone_chain(&neg_radius, &binding.skeleton),
        Err(VrmSummonError::OutOfRange { .. })
    ));
}

#[test]
fn spawn_transform_yaw_wrap_scale_clamping_and_rig_bounds() {
    let tf_high = compute_spawn_transform(&SummonCardAnchor {
        object_id: 7,
        position: [99.0, 99.0, -99.0],
        yaw_rad: 3.0 * TAU + 0.25,
        requested_scale: 9.0,
    })
    .expect("clamped transform");
    assert!(tf_high.was_clamped);
    assert_eq!(
        tf_high.world_position,
        [
            TABLETOP_HALF_EXTENT_X,
            TABLETOP_MAX_Y,
            -TABLETOP_HALF_EXTENT_Z
        ]
    );
    assert_eq!(tf_high.clamped_scale, MAX_SUMMON_SCALE);
    assert!(tf_high.yaw_rad > -PI && tf_high.yaw_rad <= PI);

    let tf_low = compute_spawn_transform(&SummonCardAnchor {
        object_id: 8,
        position: [-99.0, -5.0, 99.0],
        yaw_rad: -3.5 * TAU,
        requested_scale: 0.001,
    })
    .expect("low clamped transform");
    assert!(tf_low.was_clamped);
    assert_eq!(
        tf_low.world_position,
        [
            -TABLETOP_HALF_EXTENT_X,
            TABLETOP_MIN_Y,
            TABLETOP_HALF_EXTENT_Z
        ]
    );
    assert_eq!(tf_low.clamped_scale, MIN_SUMMON_SCALE);
    assert!(tf_low.yaw_rad > -PI && tf_low.yaw_rad <= PI);

    for bad_anchor in [
        SummonCardAnchor {
            object_id: 9,
            position: [f32::NAN, 0.0, 0.0],
            yaw_rad: 0.0,
            requested_scale: 1.0,
        },
        SummonCardAnchor {
            object_id: 10,
            position: [0.0, 0.0, 0.0],
            yaw_rad: f32::INFINITY,
            requested_scale: 1.0,
        },
        SummonCardAnchor {
            object_id: 11,
            position: [0.0, 0.0, 0.0],
            yaw_rad: 0.0,
            requested_scale: f32::NEG_INFINITY,
        },
    ] {
        assert!(matches!(
            compute_spawn_transform(&bad_anchor),
            Err(VrmSummonError::NonFiniteValue { .. })
        ));
    }

    let binding =
        build_default_summon_binding("sim_actor", "Sim Actor", 99, StageSlot::StageLeft, 0.85)
            .expect("binding builds");
    let (nodes, capsules, all_finite) =
        preview_spring_bone_hair_sim(&binding, 8).expect("hair sim preview succeeds");
    assert!(nodes > 0 && capsules > 0 && all_finite);

    assert_eq!(
        validate_vrm_bone_index_pure(0, 0),
        Err(VrmRigBoundError::InvalidBoneCount { bone_count: 0 })
    );
    assert_eq!(
        validate_vrm_bone_index_pure(0, MAX_RIG_BONES + 1),
        Err(VrmRigBoundError::InvalidBoneCount {
            bone_count: MAX_RIG_BONES + 1
        })
    );
    assert_eq!(
        validate_vrm_bone_index_pure(10, 10),
        Err(VrmRigBoundError::BoneIndexOutOfRange {
            bone_index: 10,
            bone_count: 10
        })
    );
    assert!(matches!(
        validate_spring_chain_node_count_pure(MAX_TOTAL_SPRING_BONE_NODES, 1),
        Err(VrmRigBoundError::TotalSpringNodesExceeded { .. })
    ));
    assert!(matches!(
        validate_spring_chain_node_count_pure(usize::MAX, 1),
        Err(VrmRigBoundError::TotalSpringNodesExceeded { .. })
    ));

    assert_eq!(
        clamp_spring_damping_bps_pure(u16::MAX),
        SPRING_DAMPING_BPS_SCALE
    );
    assert_eq!(apply_spring_damping_velocity_pure(i32::MAX, u16::MAX), 0);
    assert_eq!(apply_spring_damping_velocity_pure(i32::MIN, u16::MAX), 0);
    assert_eq!(apply_spring_damping_velocity_pure(i32::MIN, 0), i32::MIN);

    let res = reserve_active_rigs_bounded_pure(60, 64, 10);
    assert_eq!(res.active_after, 64);
    assert_eq!(res.granted, 4);
    assert_eq!(res.rejected, 6);
    assert_eq!(release_active_rigs_bounded_pure(2, 10), 0);
}

#[test]
fn summon_material_table_and_choreography_digest_determinism() {
    let table = default_summon_material_table();
    validate_material_table(&table).expect("default material table validates");

    let mut empty_hosiery = table.clone();
    empty_hosiery.hosiery_entries.clear();
    assert!(matches!(
        validate_material_table(&empty_hosiery),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut empty_foil = table.clone();
    empty_foil.card_foil_entries.clear();
    assert!(matches!(
        validate_material_table(&empty_foil),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut bad_rule = table.clone();
    bad_rule.hosiery_entries[0].ray_rule = RayRule::Opaque;
    assert!(matches!(
        validate_material_table(&bad_rule),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut bad_bounces = table.clone();
    bad_bounces.card_foil_entries[1].ray_rule = RayRule::Transmissive {
        ior: 1.5,
        max_bounces: 9,
    };
    assert!(matches!(
        validate_material_table(&bad_bounces),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let eval_nan_stretch =
        evaluate_hosiery_material(&table.hosiery_entries[0], 0.5, f32::NAN, [1.0, 1.0], 0.5)
            .expect("hosiery evaluation succeeds");
    assert!(eval_nan_stretch.all_finite);

    assert!(matches!(
        build_summon_choreography_plan(
            "   ",
            1,
            StageSlot::Center,
            ChoreographyKind::CommanderSummon,
            AnimationPaceMode::Cinematic,
        ),
        Err(VrmSummonError::EmptyIdentifier { .. })
    ));

    let mut skip_plan = build_summon_choreography_plan(
        "qa_actor",
        77,
        StageSlot::Upstage,
        ChoreographyKind::CommanderSummon,
        AnimationPaceMode::InstantTacticalSkip,
    )
    .expect("skip plan compiles");
    assert_eq!(skip_plan.blocking_duration_ms, 0);
    assert_eq!(skip_plan.total_duration_ms, 0);
    validate_summon_choreography_plan(&skip_plan).expect("skip plan validates");

    skip_plan.digest ^= 1;
    assert!(matches!(
        validate_summon_choreography_plan(&skip_plan),
        Err(VrmSummonError::DigestMismatch { .. })
    ));

    let rep_a = run_vrm_summon_rig_showcase();
    let rep_b = run_vrm_summon_rig_showcase();
    assert_eq!(rep_a.digest, rep_b.digest);
    assert!(rep_a.all_invariants_passed);
}
