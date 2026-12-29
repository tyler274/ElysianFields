//! G141 integration QA tests for `ef-vrm-summon-rig-bridge` covering
//! non-finite transform/spring sanitization, material ray-rule and anisotropic
//! roughness gates, choreography tamper detection, and deterministic digests.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::{HairSupportZone, HosieryPreset};
use ef_rig_anim::{HumanoidBone, HumanoidSkeleton};
use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind};
use ef_vrm_summon_rig_bridge::{
    FoilFinish, MAX_ANISO_ROUGHNESS, MAX_SPRING_BONE_CHAIN_NODES, MIN_ANISO_ROUGHNESS, RayRule,
    SpringBoneChain, StageSlot, SummonCardAnchor, TABLETOP_HALF_EXTENT_X, TABLETOP_HALF_EXTENT_Z,
    TABLETOP_MAX_Y, TABLETOP_MIN_Y, VrmSummonError, build_default_summon_binding,
    build_summon_choreography_plan, clamp_anisotropic_roughness, compute_spawn_transform,
    default_summon_material_table, evaluate_hosiery_material, step_summon_choreography,
    validate_binding, validate_hosiery_entry, validate_material_table, validate_spring_bone_chain,
    validate_summon_choreography_plan,
};

#[test]
fn spawn_transform_and_spring_chain_non_finite_sanitization() {
    let bad_positions = [
        [f32::NAN, 0.0, 0.0],
        [0.0, f32::INFINITY, 0.0],
        [0.0, 0.0, f32::NEG_INFINITY],
    ];
    for position in bad_positions {
        let anchor = SummonCardAnchor {
            object_id: 1,
            position,
            yaw_rad: 0.0,
            requested_scale: 1.0,
        };
        assert!(matches!(
            compute_spawn_transform(&anchor),
            Err(VrmSummonError::NonFiniteValue {
                field: "anchor.position"
            })
        ));
    }

    for bad_yaw in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let anchor = SummonCardAnchor {
            object_id: 2,
            position: [0.0, 0.0, 0.0],
            yaw_rad: bad_yaw,
            requested_scale: 1.0,
        };
        assert!(matches!(
            compute_spawn_transform(&anchor),
            Err(VrmSummonError::NonFiniteValue {
                field: "anchor.yaw_rad"
            })
        ));
    }

    for bad_scale in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let anchor = SummonCardAnchor {
            object_id: 3,
            position: [0.0, 0.0, 0.0],
            yaw_rad: 0.0,
            requested_scale: bad_scale,
        };
        assert!(matches!(
            compute_spawn_transform(&anchor),
            Err(VrmSummonError::NonFiniteValue {
                field: "requested_scale"
            })
        ));
    }

    let far = compute_spawn_transform(&SummonCardAnchor {
        object_id: 4,
        position: [99.0, -5.0, -99.0],
        yaw_rad: 3.5 * std::f32::consts::PI,
        requested_scale: 5.0,
    })
    .expect("finite out-of-bounds anchor clamps");
    assert_eq!(far.world_position[0], TABLETOP_HALF_EXTENT_X);
    assert_eq!(far.world_position[1], TABLETOP_MIN_Y);
    assert_eq!(far.world_position[2], -TABLETOP_HALF_EXTENT_Z);
    assert!(far.yaw_rad > -std::f32::consts::PI && far.yaw_rad <= std::f32::consts::PI);
    assert!(far.was_clamped);

    let high_y = compute_spawn_transform(&SummonCardAnchor {
        object_id: 5,
        position: [-99.0, 99.0, 99.0],
        yaw_rad: -3.5 * std::f32::consts::PI,
        requested_scale: 0.01,
    })
    .expect("finite high anchor clamps");
    assert_eq!(high_y.world_position[0], -TABLETOP_HALF_EXTENT_X);
    assert_eq!(high_y.world_position[1], TABLETOP_MAX_Y);
    assert_eq!(high_y.world_position[2], TABLETOP_HALF_EXTENT_Z);
    assert!(high_y.yaw_rad > -std::f32::consts::PI && high_y.yaw_rad <= std::f32::consts::PI);
    assert!(high_y.was_clamped);

    let skel = HumanoidSkeleton::standard_vrm_skeleton(1.0);
    for bad_len in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        let chain = SpringBoneChain::default_chain(
            "sanitized_chain",
            HumanoidBone::Head,
            HairSupportZone::Head,
            MAX_SPRING_BONE_CHAIN_NODES + 8,
            bad_len,
        );
        assert_eq!(chain.nodes.len(), MAX_SPRING_BONE_CHAIN_NODES);
        assert!((chain.nodes[0].local_offset[1] + 0.05).abs() <= f32::EPSILON);
        assert!(validate_spring_bone_chain(&chain, &skel).is_ok());
    }

    let mut bad_radius = SpringBoneChain::default_chain(
        "bad_radius",
        HumanoidBone::Head,
        HairSupportZone::Head,
        2,
        0.05,
    );
    bad_radius.nodes[0].hit_radius = -0.01;
    assert!(matches!(
        validate_spring_bone_chain(&bad_radius, &skel),
        Err(VrmSummonError::OutOfRange {
            field: "spring_node.hit_radius",
            ..
        })
    ));

    let mut nan_offset = SpringBoneChain::default_chain(
        "nan_offset",
        HumanoidBone::Head,
        HairSupportZone::Head,
        2,
        0.05,
    );
    nan_offset.nodes[0].local_offset[2] = f32::NAN;
    assert!(matches!(
        validate_spring_bone_chain(&nan_offset, &skel),
        Err(VrmSummonError::NonFiniteValue {
            field: "spring_node.local_offset"
        })
    ));

    let mut binding =
        build_default_summon_binding("qa_bounds", "QA Bounds", 55, StageSlot::Center, 1.0)
            .expect("default binding");
    binding.spawn_transform.world_position[0] = f32::NAN;
    assert!(matches!(
        validate_binding(&binding),
        Err(VrmSummonError::NonFiniteValue {
            field: "spawn_transform"
        })
    ));
}

#[test]
fn material_table_ray_rule_and_aniso_roughness_gates() {
    assert_eq!(
        clamp_anisotropic_roughness(f32::NAN, f32::INFINITY),
        (0.35, 0.35)
    );
    assert_eq!(
        clamp_anisotropic_roughness(-1.0, 2.0),
        (MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS)
    );

    let table = default_summon_material_table();
    validate_material_table(&table).expect("default material table valid");
    assert_eq!(table.hosiery_entries.len(), HosieryPreset::ALL.len());
    assert_eq!(table.card_foil_entries.len(), FoilFinish::ALL.len());

    let solid = table
        .hosiery_entries
        .iter()
        .find(|e| e.preset == HosieryPreset::Denier15SheerSilk)
        .expect("sheer silk present")
        .clone();
    let mut wrong_solid = solid.clone();
    wrong_solid.ray_rule = RayRule::Opaque;
    assert!(matches!(
        validate_hosiery_entry(&wrong_solid),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut bad_bounces = solid.clone();
    bad_bounces.ray_rule = RayRule::Transmissive {
        ior: 1.5,
        max_bounces: 0,
    };
    assert!(matches!(
        validate_hosiery_entry(&bad_bounces),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let fishnet = table
        .hosiery_entries
        .iter()
        .find(|e| e.preset == HosieryPreset::FishnetFine)
        .expect("fishnet present")
        .clone();
    let mut wrong_fishnet = fishnet;
    wrong_fishnet.ray_rule = RayRule::Transmissive {
        ior: 1.5,
        max_bounces: 1,
    };
    assert!(matches!(
        validate_hosiery_entry(&wrong_fishnet),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    for bad_stretch in [f32::NAN, f32::NEG_INFINITY, 0.0] {
        let eval = evaluate_hosiery_material(&solid, 0.75, bad_stretch, [1.2, 0.8], 0.1)
            .expect("eval survives non-finite area stretch");
        assert!(eval.all_finite);
    }
}

#[test]
fn choreography_plan_tamper_detection_and_deterministic_digests() {
    assert!(matches!(
        build_summon_choreography_plan(
            "   ",
            1,
            StageSlot::Center,
            ChoreographyKind::CommanderSummon,
            AnimationPaceMode::Cinematic,
        ),
        Err(VrmSummonError::EmptyIdentifier { field: "actor_id" })
    ));

    for &kind in &ChoreographyKind::ALL {
        let skip = build_summon_choreography_plan(
            "qa_actor",
            101,
            StageSlot::StageLeft,
            kind,
            AnimationPaceMode::InstantTacticalSkip,
        )
        .expect("skip plan builds");
        assert_eq!(skip.total_duration_ms, 0);
        assert_eq!(skip.blocking_duration_ms, 0);
        let ev1 = step_summon_choreography(&skip, 16).expect("step skip 1");
        let ev2 = step_summon_choreography(&skip, 16).expect("step skip 2");
        assert_eq!(ev1, ev2);
    }

    let plan = build_summon_choreography_plan(
        "qa_actor",
        102,
        StageSlot::Center,
        ChoreographyKind::BossPhaseTwoTransition,
        AnimationPaceMode::Cinematic,
    )
    .expect("cinematic plan builds");

    let mut tampered_digest = plan.clone();
    tampered_digest.digest ^= 1;
    assert!(matches!(
        validate_summon_choreography_plan(&tampered_digest),
        Err(VrmSummonError::DigestMismatch { .. })
    ));

    let mut truncated_beats = plan.clone();
    truncated_beats.beats.pop();
    assert!(matches!(
        validate_summon_choreography_plan(&truncated_beats),
        Err(VrmSummonError::InvalidChoreographyPlan(_))
    ));

    let mut overrun_beat = plan;
    overrun_beat.beats[3].duration_ms = overrun_beat.total_duration_ms.saturating_add(1);
    assert!(matches!(
        validate_summon_choreography_plan(&overrun_beat),
        Err(VrmSummonError::InvalidChoreographyPlan(_))
    ));

    let mut skip_tamper = build_summon_choreography_plan(
        "qa_actor",
        103,
        StageSlot::Center,
        ChoreographyKind::CommanderSummon,
        AnimationPaceMode::InstantTacticalSkip,
    )
    .expect("skip plan");
    skip_tamper.blocking_duration_ms = 12;
    assert!(matches!(
        validate_summon_choreography_plan(&skip_tamper),
        Err(VrmSummonError::SkipAnimationBlocks { actual_ms: 12 })
    ));
}
