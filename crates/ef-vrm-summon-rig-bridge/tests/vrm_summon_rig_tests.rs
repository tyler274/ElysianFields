use ef_cloth_hair_sim::{HairSupportZone, HosieryPreset, PatternKind};
use ef_rig_anim::HumanoidBone;
use ef_vfx_summon::SummonPhase;
use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind, compile_choreography};
use ef_vrm_stage::SpeakingState;
use ef_vrm_summon_rig_bridge::{
    FoilFinish, MAX_ALPHA_CUTOFF, MAX_ANISO_ROUGHNESS, MAX_IOR, MAX_SPRING_BONE_CHAIN_NODES,
    MAX_SUMMON_SCALE, MAX_TOTAL_SPRING_BONE_NODES, MIN_ALPHA_CUTOFF, MIN_ANISO_ROUGHNESS, MIN_IOR,
    MIN_SUMMON_SCALE, RayRule, SHOWCASE_SEED, SpringBoneChain, SpringBoneNode, StageSlot,
    SummonBeatKind, SummonCardAnchor, TABLETOP_HALF_EXTENT_X, TABLETOP_HALF_EXTENT_Z,
    TABLETOP_MAX_Y, TABLETOP_MIN_Y, VrmSummonError, VrmSummonRigReport, binding_proportions,
    build_default_summon_binding, build_summon_choreography_plan, clamp_anisotropic_roughness,
    clamp_summon_scale, compute_spawn_transform, default_summon_material_table, enforce_skip_pace,
    evaluate_hosiery_material, export_binding_capsules, preview_spring_bone_hair_sim,
    resolve_entry_duration_ms, run_vrm_summon_rig_showcase, run_vrm_summon_rig_showcase_json,
    step_summon_choreography, try_run_vrm_summon_rig_showcase, validate_binding,
    validate_card_foil_entry, validate_hosiery_entry, validate_material_table,
    validate_spring_bone_chain, validate_summon_choreography_plan,
};

#[test]
fn default_binding_validates_and_runs_hair_sim_with_exported_capsules() {
    let binding = build_default_summon_binding("stelle", "Stelle", 42, StageSlot::Center, 1.0)
        .expect("default binding must validate");
    assert_eq!(binding.spring_chains.len(), 3);
    assert_eq!(binding.speaking_state, SpeakingState::Idle);
    assert!(binding_proportions(&binding).total_height > 0.5);

    let capsules = export_binding_capsules(&binding).expect("capsule export must succeed");
    assert_eq!(capsules.len(), 8);

    let (sim_nodes, sim_caps, all_finite) =
        preview_spring_bone_hair_sim(&binding, 6).expect("hair sim preview must succeed");
    assert_eq!(sim_nodes, 15);
    assert_eq!(sim_caps, 8);
    assert!(all_finite);
}

#[test]
fn spring_bone_chain_rejects_empty_id_and_empty_nodes() {
    let binding = build_default_summon_binding("stelle", "Stelle", 1, StageSlot::Center, 1.0)
        .expect("valid binding");

    let mut empty_id =
        SpringBoneChain::default_chain("  ", HumanoidBone::Head, HairSupportZone::Head, 3, 0.04);
    assert!(matches!(
        validate_spring_bone_chain(&empty_id, &binding.skeleton),
        Err(VrmSummonError::EmptyIdentifier {
            field: "spring_chain.chain_id"
        })
    ));

    empty_id.chain_id = "ok_chain".to_owned();
    empty_id.nodes.clear();
    assert!(matches!(
        validate_spring_bone_chain(&empty_id, &binding.skeleton),
        Err(VrmSummonError::InvalidSpringBoneChain { .. })
    ));
}

#[test]
fn spring_bone_chain_rejects_missing_root_bone() {
    let mut binding = build_default_summon_binding("stelle", "Stelle", 2, StageSlot::Center, 1.0)
        .expect("valid binding");
    binding
        .skeleton
        .bones
        .retain(|b| b.slot != HumanoidBone::Head);

    let chain = SpringBoneChain::default_chain(
        "orphan_hair",
        HumanoidBone::Head,
        HairSupportZone::Head,
        3,
        0.05,
    );
    assert!(matches!(
        validate_spring_bone_chain(&chain, &binding.skeleton),
        Err(VrmSummonError::InvalidSpringBoneChain { .. })
    ));
}

#[test]
fn spring_bone_chain_rejects_out_of_bounds_and_nan_params() {
    let binding = build_default_summon_binding("stelle", "Stelle", 3, StageSlot::Center, 1.0)
        .expect("valid binding");

    let mut bad_stiff =
        SpringBoneChain::default_chain("stiff", HumanoidBone::Head, HairSupportZone::Head, 2, 0.05);
    bad_stiff.stiffness = 1.5;
    assert!(matches!(
        validate_spring_bone_chain(&bad_stiff, &binding.skeleton),
        Err(VrmSummonError::OutOfRange {
            field: "spring_chain.stiffness",
            ..
        })
    ));

    let mut bad_drag =
        SpringBoneChain::default_chain("drag", HumanoidBone::Head, HairSupportZone::Head, 2, 0.05);
    bad_drag.drag_force = -0.1;
    assert!(matches!(
        validate_spring_bone_chain(&bad_drag, &binding.skeleton),
        Err(VrmSummonError::OutOfRange {
            field: "spring_chain.drag_force",
            ..
        })
    ));

    let mut bad_gravity =
        SpringBoneChain::default_chain("grav", HumanoidBone::Head, HairSupportZone::Head, 2, 0.05);
    bad_gravity.gravity_power = 2.5;
    assert!(matches!(
        validate_spring_bone_chain(&bad_gravity, &binding.skeleton),
        Err(VrmSummonError::OutOfRange {
            field: "spring_chain.gravity_power",
            ..
        })
    ));

    let mut nan_offset =
        SpringBoneChain::default_chain("nan", HumanoidBone::Head, HairSupportZone::Head, 2, 0.05);
    nan_offset.nodes[0].local_offset = [0.0, f32::NAN, 0.0];
    assert!(matches!(
        validate_spring_bone_chain(&nan_offset, &binding.skeleton),
        Err(VrmSummonError::NonFiniteValue {
            field: "spring_node.local_offset"
        })
    ));

    let mut neg_radius =
        SpringBoneChain::default_chain("rad", HumanoidBone::Head, HairSupportZone::Head, 2, 0.05);
    neg_radius.nodes[0].hit_radius = -0.01;
    assert!(matches!(
        validate_spring_bone_chain(&neg_radius, &binding.skeleton),
        Err(VrmSummonError::OutOfRange {
            field: "spring_node.hit_radius",
            ..
        })
    ));
}

#[test]
fn spring_bone_chain_and_binding_enforce_node_caps() {
    let mut binding = build_default_summon_binding("stelle", "Stelle", 4, StageSlot::Center, 1.0)
        .expect("valid binding");

    let mut oversized = SpringBoneChain::default_chain(
        "too_long",
        HumanoidBone::Head,
        HairSupportZone::Head,
        1,
        0.03,
    );
    oversized.nodes = (0..=MAX_SPRING_BONE_CHAIN_NODES)
        .map(|i| SpringBoneNode {
            name: format!("n_{i}"),
            local_offset: [0.0, -0.03, 0.0],
            hit_radius: 0.01,
        })
        .collect();
    assert!(matches!(
        validate_spring_bone_chain(&oversized, &binding.skeleton),
        Err(VrmSummonError::InvalidSpringBoneChain { .. })
    ));

    binding.spring_chains = (0..7)
        .map(|i| {
            SpringBoneChain::default_chain(
                format!("chain_{i}"),
                HumanoidBone::Head,
                HairSupportZone::Head,
                MAX_SPRING_BONE_CHAIN_NODES,
                0.03,
            )
        })
        .collect();
    assert!(matches!(
        validate_binding(&binding),
        Err(VrmSummonError::SpringBoneBudgetExceeded {
            actual,
            max: MAX_TOTAL_SPRING_BONE_NODES,
        }) if actual == 112
    ));
}

#[test]
fn card_to_tabletop_spawn_transform_clamps_position_scale_and_yaw() {
    let anchor = SummonCardAnchor {
        object_id: 77,
        position: [99.0, -5.0, -88.0],
        yaw_rad: 3.0 * std::f32::consts::PI,
        requested_scale: 9.5,
    };
    let tf = compute_spawn_transform(&anchor).expect("clamped transform");
    assert!(tf.was_clamped);
    assert_eq!(
        tf.world_position,
        [
            TABLETOP_HALF_EXTENT_X,
            TABLETOP_MIN_Y,
            -TABLETOP_HALF_EXTENT_Z
        ]
    );
    assert!((tf.clamped_scale - MAX_SUMMON_SCALE).abs() <= f32::EPSILON);
    assert!(tf.yaw_rad > -std::f32::consts::PI && tf.yaw_rad <= std::f32::consts::PI);

    let tiny = compute_spawn_transform(&SummonCardAnchor {
        object_id: 78,
        position: [0.0, TABLETOP_MAX_Y + 2.0, 0.0],
        yaw_rad: 0.0,
        requested_scale: 0.001,
    })
    .expect("clamped tiny transform");
    assert!(tiny.was_clamped);
    assert_eq!(tiny.world_position[1], TABLETOP_MAX_Y);
    assert!((tiny.clamped_scale - MIN_SUMMON_SCALE).abs() <= f32::EPSILON);

    let (ok_scale, clamped) = clamp_summon_scale(0.85).expect("valid scale");
    assert!(!clamped);
    assert!((ok_scale - 0.85).abs() <= f32::EPSILON);
}

#[test]
fn card_to_tabletop_spawn_transform_rejects_non_finite_inputs() {
    let nan_pos = SummonCardAnchor {
        object_id: 1,
        position: [0.0, f32::NAN, 0.0],
        yaw_rad: 0.0,
        requested_scale: 1.0,
    };
    assert!(matches!(
        compute_spawn_transform(&nan_pos),
        Err(VrmSummonError::NonFiniteValue {
            field: "anchor.position"
        })
    ));

    let inf_yaw = SummonCardAnchor {
        object_id: 2,
        position: [0.0, 0.0, 0.0],
        yaw_rad: f32::INFINITY,
        requested_scale: 1.0,
    };
    assert!(matches!(
        compute_spawn_transform(&inf_yaw),
        Err(VrmSummonError::NonFiniteValue {
            field: "anchor.yaw_rad"
        })
    ));

    assert!(matches!(
        clamp_summon_scale(f32::NEG_INFINITY),
        Err(VrmSummonError::NonFiniteValue {
            field: "requested_scale"
        })
    ));
}

#[test]
fn stage_slots_have_unique_deterministic_coordinates() {
    for (i, &a) in StageSlot::ALL.iter().enumerate() {
        for &b in &StageSlot::ALL[i + 1..] {
            assert_ne!(a.world_position(), b.world_position());
            assert_ne!(a.label(), b.label());
        }
    }
    assert_eq!(StageSlot::Center.world_position(), [0.0, 0.0, 0.0]);
    assert_eq!(StageSlot::StageLeft.world_position(), [-3.5, 0.0, 0.5]);
    assert_eq!(StageSlot::StageRight.world_position(), [3.5, 0.0, 0.5]);
    assert_eq!(StageSlot::Upstage.world_position(), [0.0, 0.2, -3.2]);
    assert_eq!(
        StageSlot::OffstageNarrator.world_position(),
        [0.0, 4.2, 6.5]
    );
}

#[test]
fn zero_ms_skip_animation_is_enforced_across_all_choreography_kinds() {
    for &kind in &ChoreographyKind::ALL {
        assert_eq!(
            resolve_entry_duration_ms(
                kind.cinematic_duration_ms(),
                AnimationPaceMode::InstantTacticalSkip
            ),
            0
        );
        let plan = build_summon_choreography_plan(
            "actor_skip",
            10,
            StageSlot::Center,
            kind,
            AnimationPaceMode::InstantTacticalSkip,
        )
        .expect("skip plan must compile");
        assert_eq!(plan.blocking_duration_ms, 0);
        assert_eq!(plan.total_duration_ms, 0);
        assert!(
            plan.beats
                .iter()
                .all(|b| b.start_ms == 0 && b.duration_ms == 0)
        );
        assert!(
            plan.beats
                .iter()
                .all(|b| b.vfx_phase == SummonPhase::Completed)
        );
        assert!(validate_summon_choreography_plan(&plan).is_ok());
    }
}

#[test]
fn skip_pace_guard_rejects_nonzero_blocking_duration() {
    let mut choreo = compile_choreography(
        ChoreographyKind::CommanderSummon,
        9,
        AnimationPaceMode::InstantTacticalSkip,
    );
    assert!(enforce_skip_pace(&choreo).is_ok());
    choreo.blocking_duration_ms = 120;
    assert!(matches!(
        enforce_skip_pace(&choreo),
        Err(VrmSummonError::SkipAnimationBlocks { actual_ms: 120 })
    ));
}

#[test]
fn default_material_table_covers_all_hosiery_presets_and_foil_finishes() {
    let table = default_summon_material_table();
    validate_material_table(&table).expect("default material table must validate");
    assert_eq!(table.hosiery_entries.len(), HosieryPreset::ALL.len());
    assert_eq!(table.card_foil_entries.len(), FoilFinish::ALL.len());

    for preset in HosieryPreset::ALL {
        assert!(table.hosiery_entries.iter().any(|e| e.preset == preset));
    }
    for finish in FoilFinish::ALL {
        assert!(table.card_foil_entries.iter().any(|e| e.finish == finish));
    }
}

#[test]
fn hosiery_ray_rules_match_solid_weave_vs_open_lattice() {
    let table = default_summon_material_table();
    for entry in &table.hosiery_entries {
        assert!(entry.reactive_mask_protected);
        match entry.optics.pattern {
            PatternKind::SolidWeave => {
                assert!(matches!(entry.ray_rule, RayRule::Transmissive { .. }));
            }
            PatternKind::FishnetDiamond | PatternKind::FishnetHex | PatternKind::LaceTrim => {
                assert!(matches!(
                    entry.ray_rule,
                    RayRule::AlphaMasked {
                        preserve_specular_sheen: true,
                        ..
                    }
                ));
            }
        }
    }
}

#[test]
fn anisotropic_roughness_clamp_bounds_extremes_and_nan() {
    assert_eq!(
        clamp_anisotropic_roughness(-1.0, 2.5),
        (MIN_ANISO_ROUGHNESS, MAX_ANISO_ROUGHNESS)
    );
    assert_eq!(
        clamp_anisotropic_roughness(f32::NAN, f32::INFINITY),
        (0.35, 0.35)
    );
    assert_eq!(clamp_anisotropic_roughness(0.22, 0.64), (0.22, 0.64));
}

#[test]
fn material_validation_rejects_nan_bad_ray_rule_and_pattern_mismatch() {
    let table = default_summon_material_table();

    let mut bad_denier = table.hosiery_entries[0].clone();
    bad_denier.optics.denier = 0.5;
    assert!(matches!(
        validate_hosiery_entry(&bad_denier),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut bad_ior = table.hosiery_entries[0].clone();
    bad_ior.ray_rule = RayRule::Transmissive {
        ior: MAX_IOR + 0.2,
        max_bounces: 2,
    };
    assert!(matches!(
        validate_hosiery_entry(&bad_ior),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut bad_mismatch = table.hosiery_entries[0].clone();
    bad_mismatch.ray_rule = RayRule::AlphaMasked {
        cutoff: MIN_ALPHA_CUTOFF.midpoint(MAX_ALPHA_CUTOFF),
        preserve_specular_sheen: true,
    };
    assert!(matches!(
        validate_hosiery_entry(&bad_mismatch),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut nan_foil = table.card_foil_entries[1].clone();
    nan_foil.iridescence = f32::NAN;
    assert!(matches!(
        validate_card_foil_entry(&nan_foil),
        Err(VrmSummonError::NonFiniteValue {
            field: "iridescence"
        })
    ));

    let mut bad_cutoff = table.card_foil_entries[2].clone();
    bad_cutoff.ray_rule = RayRule::AlphaMasked {
        cutoff: 0.99,
        preserve_specular_sheen: true,
    };
    assert!(matches!(
        validate_card_foil_entry(&bad_cutoff),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));

    let mut zero_ior = table.hosiery_entries[1].clone();
    zero_ior.ray_rule = RayRule::Transmissive {
        ior: MIN_IOR - 0.1,
        max_bounces: 1,
    };
    assert!(matches!(
        validate_hosiery_entry(&zero_ior),
        Err(VrmSummonError::InvalidMaterial { .. })
    ));
}

#[test]
fn hosiery_transmittance_decreases_monotonically_with_denier() {
    let table = default_summon_material_table();
    let e5 = evaluate_hosiery_material(&table.hosiery_entries[0], 0.5, 1.1, [1.0, 1.0], 0.5)
        .expect("5d eval");
    let e15 = evaluate_hosiery_material(&table.hosiery_entries[1], 0.5, 1.1, [1.0, 1.0], 0.5)
        .expect("15d eval");
    let e40 = evaluate_hosiery_material(&table.hosiery_entries[2], 0.5, 1.1, [1.0, 1.0], 0.5)
        .expect("40d eval");
    let e80 = evaluate_hosiery_material(&table.hosiery_entries[3], 0.5, 1.1, [1.0, 1.0], 0.5)
        .expect("80d eval");

    assert!(e5.all_finite && e15.all_finite && e40.all_finite && e80.all_finite);
    assert!(e5.optics_sample.transmittance > e15.optics_sample.transmittance);
    assert!(e15.optics_sample.transmittance > e40.optics_sample.transmittance);
    assert!(e40.optics_sample.transmittance > e80.optics_sample.transmittance);
}

#[test]
fn choreography_plan_covers_all_four_beats_across_pace_modes() {
    let cine = build_summon_choreography_plan(
        "stelle",
        501,
        StageSlot::StageLeft,
        ChoreographyKind::MythicEtbCutIn,
        AnimationPaceMode::Cinematic,
    )
    .expect("cinematic plan");
    let turbo = build_summon_choreography_plan(
        "stelle",
        501,
        StageSlot::StageLeft,
        ChoreographyKind::MythicEtbCutIn,
        AnimationPaceMode::FastTurbo,
    )
    .expect("turbo plan");
    let skip = build_summon_choreography_plan(
        "stelle",
        501,
        StageSlot::StageLeft,
        ChoreographyKind::MythicEtbCutIn,
        AnimationPaceMode::InstantTacticalSkip,
    )
    .expect("skip plan");

    assert!(cine.total_duration_ms > turbo.total_duration_ms);
    assert!(turbo.total_duration_ms > skip.total_duration_ms);
    assert_eq!(skip.blocking_duration_ms, 0);

    let beats: Vec<SummonBeatKind> = cine.beats.iter().map(|b| b.beat).collect();
    assert_eq!(beats, SummonBeatKind::ALL);
    assert_eq!(cine.beats[2].stage_slot, StageSlot::Center);
    assert_eq!(cine.beats[2].speaking_state, SpeakingState::Speaking);
}

#[test]
fn choreography_playback_emits_monotonic_events() {
    let plan = build_summon_choreography_plan(
        "boss_aeon_echo",
        909,
        StageSlot::Upstage,
        ChoreographyKind::BossPhaseTwoTransition,
        AnimationPaceMode::Cinematic,
    )
    .expect("boss plan");
    let events = step_summon_choreography(&plan, 32).expect("step events");
    assert_eq!(events.len(), plan.compiled_timeline.keyframes.len());
    assert!(
        events
            .windows(2)
            .all(|w| w[0].keyframe.time_ms <= w[1].keyframe.time_ms)
    );
    assert!(
        events
            .iter()
            .any(|e| e.speaking_state == SpeakingState::Speaking)
    );
}

#[test]
fn choreography_validation_rejects_tampered_digest_and_empty_actor() {
    let mut plan = build_summon_choreography_plan(
        "stelle",
        33,
        StageSlot::Center,
        ChoreographyKind::TokenSwarmSurge,
        AnimationPaceMode::FastTurbo,
    )
    .expect("valid plan");
    plan.digest ^= 0x1;
    assert!(matches!(
        validate_summon_choreography_plan(&plan),
        Err(VrmSummonError::DigestMismatch { .. })
    ));

    assert!(matches!(
        build_summon_choreography_plan(
            "   ",
            33,
            StageSlot::Center,
            ChoreographyKind::TokenSwarmSurge,
            AnimationPaceMode::FastTurbo,
        ),
        Err(VrmSummonError::EmptyIdentifier { field: "actor_id" })
    ));
}

#[test]
fn showcase_report_is_deterministic_and_passes_all_invariants() {
    let a = run_vrm_summon_rig_showcase();
    let b = try_run_vrm_summon_rig_showcase().expect("try showcase");
    assert_eq!(a, b);
    assert_eq!(a.seed, SHOWCASE_SEED);
    assert_eq!(a.binding_count, 2);
    assert_eq!(a.spring_chain_count, 6);
    assert_eq!(a.spring_node_count, 30);
    assert_eq!(a.collider_capsule_count, 16);
    assert!(a.hair_sim_all_finite);
    assert_eq!(a.hosiery_preset_count, 7);
    assert_eq!(a.card_foil_finish_count, 4);
    assert_eq!(a.choreography_plan_count, 15);
    assert!(a.total_emitted_events >= 60);
    assert!(a.all_skip_modes_zero_ms);
    assert!(a.all_invariants_passed);
}

#[test]
fn showcase_json_round_trips_identically() {
    let json = run_vrm_summon_rig_showcase_json();
    let restored: VrmSummonRigReport =
        serde_json::from_str(&json).expect("deserialize showcase json");
    let expected = run_vrm_summon_rig_showcase();
    assert_eq!(restored, expected);
}
