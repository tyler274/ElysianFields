#![forbid(unsafe_code)]

//! Wave G141 QA covering headless Bevy 0.20.1 3D card/slot layout bounds,
//! non-finite transform and math clamping, combat lunge reduced-motion parity,
//! swarm badge sanitization, and deterministic clarity-transition snapshots.

use std::collections::{BTreeMap, BTreeSet};

use bevy::math::{Quat, Vec3};
use bevy::prelude::Transform;
use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, Board3dBudget, CameraFocusTarget, CombatRole,
    DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, FullControlMode, HandFanLayout, ManaPoolSummary,
    PeripheralCastDock, PermanentVisualSnapshot, SeatSnapshotInput, StackOverlayLayout,
    TACTICAL_GHOST_MAX_OPACITY, TableViewportMode, TacticalClarityMode, build_arrow_set,
    build_battlefield_layout, build_phase_strip, cluster_permanents,
};
use ef_bevy_table_3d::fx_math::{
    MAX_SAFE_DT_SECS, MAX_SAFE_WORLD_COORD, ShockwaveRingSpec, TargetingArcStyle,
    advance_bounded_angle, compute_targeting_arc_controls, ease_in_quad, ease_out_expo,
    evaluate_cubic_bezier_3d, sample_commander_halo, sample_holo_crystal, sample_targeting_arc,
    sanitize_dt_secs, sanitize_world_coord, targeting_arc_apex,
    targeting_arc_min_interior_clearance, wrap_phase_radians,
};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, Card3dEntity, ClarityTransitionState, CombatLungeKind,
    CombatLungeState, CommanderCameraRig, DEFAULT_CLARITY_TRANSITION_SECS, MAX_TOKEN_FAN_LAYERS,
    MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M, PendingTableFrame, RuntimeTimeStep, SPELL_STACK_ANCHOR,
    SPELL_STACK_MAX_VISIBLE_SLOTS, SWARM_BADGE_MAX_DISPLAY_INSTANCES, SpellStackItemSpec,
    SwarmBadgeAdapter, SwarmClusterTransform, VfxTriggerQueue,
    apply_swarm_badge_to_cluster_transform, build_headless_tabletop_3d_app,
    clamped_swarm_display_instances, compute_camera_pose, compute_spell_stack_poses,
    compute_token_fan_offsets_for_total_layers, enforce_swarm_badge_mesh_budget,
    sanitize_finite_f32, sanitize_finite_vec3, sanitize_swarm_badge_ascii, transform_is_finite,
};
use ef_mtg_rules::{CardDefId, ObjectId, Phase, PlayerId, SummoningSickness, TapState};

fn make_frame(clarity_mode: TacticalClarityMode) -> ArenaTableLayoutFrame {
    let seats = vec![
        SeatSnapshotInput {
            player_id: PlayerId(0),
            display_name: "Seat 0".to_owned(),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 7,
            library_count: 92,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#4488ff".to_owned(),
            is_active_turn: true,
            has_priority: true,
        },
        SeatSnapshotInput {
            player_id: PlayerId(1),
            display_name: "Seat 1".to_owned(),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 7,
            library_count: 92,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#ff6644".to_owned(),
            is_active_turn: false,
            has_priority: false,
        },
    ];
    let mut snapshots = Vec::new();
    for i in 0..8_u64 {
        let is_token = i >= 2;
        snapshots.push(PermanentVisualSnapshot {
            object_id: ObjectId(100 + i),
            owner: PlayerId(0),
            controller: PlayerId(0),
            card_def_id: CardDefId(if is_token {
                "scute_token".to_owned()
            } else {
                format!("hero_{i}")
            }),
            name: if is_token {
                "Insect".to_owned()
            } else {
                format!("Hero {i}")
            },
            is_token,
            is_commander: i == 0,
            is_mythic: i == 0,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(1),
            base_toughness: Some(1),
            effective_power: Some(1),
            effective_toughness: Some(1),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: (i == 0).then(|| "preservation".to_owned()),
        });
    }
    let budget = Board3dBudget::default();
    let clusters = cluster_permanents(&snapshots, &budget, clarity_mode);
    let battlefield =
        build_battlefield_layout(PlayerId(0), &seats, &clusters, CameraFocusTarget::Overview);
    let phase_strip = build_phase_strip(
        Phase::PrecombatMain,
        PlayerId(0),
        &[],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );
    let arrows = build_arrow_set(
        &[],
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    ArenaTableLayoutFrame {
        clarity_mode,
        budget,
        clusters,
        stack_overlay: StackOverlayLayout::default(),
        battlefield,
        hand_fan: HandFanLayout::default(),
        peripheral_dock: PeripheralCastDock::default(),
        phase_strip,
        arrows,
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    }
}

#[test]
fn spell_stack_tower_and_token_fan_layout_invariants() {
    assert!(compute_spell_stack_poses(&[], SPELL_STACK_ANCHOR).is_empty());

    let single = [SpellStackItemSpec::new(
        ObjectId(7),
        "Opt",
        "Instant",
        "U",
        "{U}",
        0,
    )];
    let single_poses = compute_spell_stack_poses(&single, [f32::NAN, f32::INFINITY, 1.0e9]);
    assert_eq!(single_poses.len(), 1);
    assert_eq!(single_poses[0].resolve_order, 1);
    assert!(single_poses[0].is_top_of_stack);
    assert!(single_poses[0].position.iter().all(|c| c.is_finite()));
    assert!(single_poses[0].position[2].abs() <= MAX_SAFE_WORLD_COORD);

    // Storm overflow: 25 spells keep strictly the newest 12 in LIFO resolve order.
    let storm: Vec<SpellStackItemSpec> = (1..=25_u64)
        .map(|id| {
            SpellStackItemSpec::new(ObjectId(id), format!("Copy {id}"), "Instant", "R", "", 0)
        })
        .collect();
    let storm_poses = compute_spell_stack_poses(&storm, SPELL_STACK_ANCHOR);
    assert_eq!(storm_poses.len(), SPELL_STACK_MAX_VISIBLE_SLOTS);
    assert_eq!(storm_poses.first().expect("bottom").object_id, ObjectId(14));
    assert_eq!(
        storm_poses.first().expect("bottom").resolve_order,
        SPELL_STACK_MAX_VISIBLE_SLOTS
    );
    assert_eq!(storm_poses.last().expect("top").object_id, ObjectId(25));
    assert_eq!(storm_poses.last().expect("top").resolve_order, 1);

    // Global swarm mesh budget caps 30 max-layer stacks at MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M (64)
    // and preserves full 5-layer fan on the largest stack.
    let mut pairs: Vec<(u64, usize)> = (0..20).map(|i| (100 + i, 99)).collect();
    pairs.push((1_048_576, 99));
    let alloc = enforce_swarm_badge_mesh_budget(&pairs, MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    assert!(alloc.iter().sum::<usize>() <= MAX_TOKEN_FAN_TOTAL_MESHES_AT_1M);
    assert!(
        alloc
            .iter()
            .all(|&layers| (1..=MAX_TOKEN_FAN_LAYERS).contains(&layers))
    );
    assert_eq!(alloc[20], MAX_TOKEN_FAN_LAYERS);

    let offsets = compute_token_fan_offsets_for_total_layers(999);
    assert_eq!(offsets.len(), MAX_TOKEN_FAN_LAYERS - 1);
    for (idx, off) in offsets.iter().enumerate() {
        assert_eq!(off.layer_index, idx + 1);
        assert!(off.local_translation.iter().all(|v| v.is_finite()));
        assert!(off.local_yaw_radians.is_finite());
    }
}

#[test]
fn non_finite_transform_and_fx_math_clamping() {
    assert_eq!(sanitize_finite_f32(f32::NAN, 3.0), 3.0);
    assert_eq!(sanitize_finite_f32(f32::INFINITY, -1.0), -1.0);
    assert_eq!(
        sanitize_finite_vec3([f32::NAN, 2.0, f32::NEG_INFINITY]),
        [0.0, 2.0, 0.0]
    );
    let bounded_world = sanitize_world_coord([1.0e9, f32::NAN, -1.0e9]);
    assert_eq!(
        bounded_world,
        [MAX_SAFE_WORLD_COORD, 0.0, -MAX_SAFE_WORLD_COORD]
    );
    assert_eq!(sanitize_dt_secs(f32::NAN), 0.0);
    assert_eq!(sanitize_dt_secs(-5.0), 0.0);
    assert_eq!(sanitize_dt_secs(f32::INFINITY), 0.0);
    assert_eq!(sanitize_dt_secs(1.0e9), MAX_SAFE_DT_SECS);
    assert_eq!(wrap_phase_radians(f32::NAN), 0.0);
    assert_eq!(advance_bounded_angle(1.0, 2.0, 0.5, true), 0.0);
    assert_eq!(ease_in_quad(f32::NAN), 0.0);
    assert_eq!(ease_out_expo(f32::NAN), 0.0);
    assert_eq!(ease_out_expo(f32::INFINITY), 0.0);

    // Self-targeting zero-length arc and extreme segment counts remain strictly finite and bounded.
    let apex = targeting_arc_apex(TargetingArcStyle::Spell, [0.0; 3], [0.0; 3]);
    let (c0, c1) = compute_targeting_arc_controls([0.0; 3], [0.0; 3], apex);
    assert!(c0.iter().chain(c1.iter()).all(|v| v.is_finite()));
    assert!((c0[0] - c1[0]).abs() < 1e-5 && c0[0] > 0.0);
    let mid = evaluate_cubic_bezier_3d([0.0; 3], c0, c1, [0.0; 3], f32::NAN);
    assert!(mid.iter().all(|v| v.is_finite()));

    let min_pts = sample_targeting_arc(TargetingArcStyle::Attack, [0.0; 3], [2.0, 0.0, 2.0], 0);
    assert_eq!(min_pts.len(), 5);
    let max_pts =
        sample_targeting_arc(TargetingArcStyle::Target, [0.0; 3], [2.0, 0.0, 2.0], 10_000);
    assert_eq!(max_pts.len(), 257);
    assert!(max_pts.iter().flatten().all(|v| v.is_finite()));
    assert!(targeting_arc_min_interior_clearance(&max_pts, 0.0) > 0.0);
    assert!(max_pts[max_pts.len() / 2][1] > 0.42);

    // Shockwave, Commander halo, and holo crystal stay finite under NaN/Inf/reduced_motion.
    let ring = ShockwaveRingSpec {
        start_radius: f32::NAN,
        end_radius: 3.0,
        duration_secs: 0.4,
    };
    assert_eq!(ring.sample_outer(0.1, true), (3.0, 0.0));
    assert!(ring.sample_inner(f32::NAN, false).0.is_finite());
    let halo = sample_commander_halo(f32::NAN, 0.0, true, true);
    assert!(!halo.visible);
    assert_eq!(halo.scale_xz, 1.0);
    let crystal = sample_holo_crystal(f32::INFINITY, f32::NAN, 1.5, 1.0, false, true);
    assert!(crystal.visible);
    assert_eq!(crystal.yaw_radians, 0.0);
    assert_eq!(crystal.pitch_radians, 0.0);

    // Regression: compute_camera_pose sanitizes non-finite world_focus_hint components to 0.0
    // for both InspectCard and ActiveSeat targets.
    for target in [
        CameraFocusTarget::InspectCard(ObjectId(9)),
        CameraFocusTarget::ActiveSeat(PlayerId(0)),
    ] {
        let (safe_eye, safe_look) = compute_camera_pose(
            TableViewportMode::CommanderAdaptiveSeats,
            target,
            Some([f32::NAN, f32::INFINITY, 1.0]),
        );
        let (expected_eye, expected_look) = compute_camera_pose(
            TableViewportMode::CommanderAdaptiveSeats,
            target,
            Some([0.0, 0.0, 1.0]),
        );
        assert_eq!(safe_eye, expected_eye);
        assert_eq!(safe_look, expected_look);
        assert!(safe_eye.iter().all(|v| v.is_finite()));
        assert!(safe_look.iter().all(|v| v.is_finite()));
    }

    let mut app = build_headless_tabletop_3d_app();
    let _ = app
        .world_mut()
        .resource_mut::<CommanderCameraRig>()
        .retarget(
            TableViewportMode::CommanderAdaptiveSeats,
            CameraFocusTarget::InspectCard(ObjectId(9)),
            Some([f32::NAN, f32::INFINITY, 1.0]),
        );
    app.update();
    let rig = app.world().resource::<CommanderCameraRig>();
    assert!(rig.current_eye.iter().all(|v| v.is_finite()));
    assert!(rig.current_look_at.iter().all(|v| v.is_finite()));
}

#[test]
fn combat_lunge_reduced_motion_and_swarm_badge_sanitization() {
    let mut lunge = CombatLungeState::new(
        CombatLungeKind::Attack,
        [f32::NAN, 0.0, 2.0],
        [0.0, f32::INFINITY, -2.0],
    );
    assert!(lunge.tick_with_reduced_motion(f32::NAN, true));
    assert!(lunge.is_finished());
    assert!(!lunge.tick_with_reduced_motion(0.05, true));
    assert!(lunge.impact_point().iter().all(|v| v.is_finite()));
    assert_eq!(lunge.sample_offset(), [0.0, 0.0, 0.0]);
    assert_eq!(lunge.sample_pitch_radians(), 0.0);
    assert_eq!(lunge.sample_recoil_scale(), 1.0);

    // Non-ASCII / empty badge falls back to pure ASCII count badge; display instances clamp 1..=5.
    let badge = SwarmBadgeAdapter::new(10_000, 99, "\u{2605}\u{2605}", (4, 4))
        .with_ids(77, ObjectId(77))
        .with_face_metadata("Scute\u{2014}Swarm", "Token Creature", "G", false);
    assert_eq!(
        clamped_swarm_display_instances(&badge),
        SWARM_BADGE_MAX_DISPLAY_INSTANCES
    );
    let label = sanitize_swarm_badge_ascii(&badge);
    assert!(label.is_ascii() && !label.is_empty());

    let mut cluster_tf = SwarmClusterTransform {
        cluster_id: 77,
        count: 1,
        badge_label: String::new(),
        current_pos: [f32::NAN, 0.0, 0.0],
        target_pos: [0.0, f32::INFINITY, 0.0],
        current_elevation: f32::NAN,
        target_elevation: 5.0,
        current_opacity: -2.0,
        target_opacity: f32::INFINITY,
        split_anim_progress: f32::NAN,
    };
    apply_swarm_badge_to_cluster_transform(&badge, &mut cluster_tf);
    assert_eq!(cluster_tf.count, 10_000);
    assert_eq!(cluster_tf.current_pos, [0.0, 0.0, 0.0]);
    assert_eq!(cluster_tf.target_pos, [0.0, 0.0, 0.0]);
    assert!((0.0..=1.0).contains(&cluster_tf.current_elevation));
    assert!((0.0..=1.0).contains(&cluster_tf.target_elevation));
    assert!((0.0..=1.0).contains(&cluster_tf.current_opacity));
    assert!((0.0..=1.0).contains(&cluster_tf.target_opacity));
    assert!((0.0..=1.0).contains(&cluster_tf.split_anim_progress));

    // Headless sync repairs non-finite Bevy Transform components in-place and promotes entity.
    let mut app = build_headless_tabletop_3d_app();
    let entity = app
        .world_mut()
        .spawn((
            badge,
            Transform {
                translation: Vec3::new(f32::NAN, 0.0, f32::INFINITY),
                rotation: Quat::from_xyzw(f32::NAN, 0.0, 0.0, f32::NAN),
                scale: Vec3::new(1.0, f32::NEG_INFINITY, 1.0),
            },
        ))
        .id();
    app.update();
    let repaired = app.world().get::<Transform>(entity).expect("transform");
    assert!(transform_is_finite(repaired));
    assert!(app.world().get::<Card3dEntity>(entity).is_some());
    assert!(app.world().get::<SwarmClusterTransform>(entity).is_some());
}

#[test]
fn headless_clarity_transition_and_deterministic_runtime_snapshots() {
    let mut app_a = build_headless_tabletop_3d_app();
    let mut app_b = build_headless_tabletop_3d_app();

    let cinematic = make_frame(TacticalClarityMode::Cinematic3d);
    let flat = make_frame(TacticalClarityMode::TacticalFlatOverlay);

    for app in [&mut app_a, &mut app_b] {
        app.world_mut()
            .resource_mut::<PendingTableFrame>()
            .set(cinematic.clone());
        app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 1.0 / 60.0;
        app.update();
    }

    // Switch to TacticalFlatOverlay and tick for exactly DEFAULT_CLARITY_TRANSITION_SECS (9 ticks).
    for app in [&mut app_a, &mut app_b] {
        app.world_mut()
            .resource_mut::<PendingTableFrame>()
            .set(flat.clone());
        for _ in 0..10 {
            app.update();
        }
    }

    let clarity_a = app_a.world().resource::<ClarityTransitionState>();
    let clarity_b = app_b.world().resource::<ClarityTransitionState>();
    assert_eq!(clarity_a, clarity_b);
    assert_eq!(
        clarity_a.active_mode,
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert!((clarity_a.transition_duration_secs - DEFAULT_CLARITY_TRANSITION_SECS).abs() < 1e-6);
    assert!((clarity_a.progress - 1.0).abs() < 1e-5);

    let telemetry_a = app_a.world().resource::<BudgetTelemetryResource>();
    let telemetry_b = app_b.world().resource::<BudgetTelemetryResource>();
    assert_eq!(telemetry_a, telemetry_b);
    assert!(telemetry_a.budget_ok);
    assert_eq!(telemetry_a.total_tokens_represented, 8);

    assert_eq!(
        app_a.world().resource::<CommanderCameraRig>(),
        app_b.world().resource::<CommanderCameraRig>()
    );
    assert_eq!(
        app_a.world().resource::<VfxTriggerQueue>(),
        app_b.world().resource::<VfxTriggerQueue>()
    );

    let mut tfs_a: Vec<_> = app_a
        .world_mut()
        .query::<&SwarmClusterTransform>()
        .iter(app_a.world())
        .cloned()
        .collect();
    let mut tfs_b: Vec<_> = app_b
        .world_mut()
        .query::<&SwarmClusterTransform>()
        .iter(app_b.world())
        .cloned()
        .collect();
    tfs_a.sort_by_key(|t| t.cluster_id);
    tfs_b.sort_by_key(|t| t.cluster_id);
    assert_eq!(tfs_a, tfs_b);
    assert!(!tfs_a.is_empty());
    for tf in &tfs_a {
        assert!(tf.is_flat_tactical(TACTICAL_GHOST_MAX_OPACITY));
    }
}
