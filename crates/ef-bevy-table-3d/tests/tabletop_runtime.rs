//! Headless Bevy `0.20.1` ECS tick tests for [`ef_bevy_table_3d`].

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::message::MessageReader;
use bevy::prelude::{Entity, IntoScheduleConfigs, ResMut, Resource, Update};
use ef_arena_table_ux::{
    AnimClipState, ArenaTableLayoutFrame, ArrowFilterMode, Board3dBudget, CameraFocusTarget,
    ClusterSplitRequest, CombatRole, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, FullControlMode,
    HandFanLayout, ManaPoolSummary, ModelLodTier, PeripheralCastDock, PermanentCluster,
    PermanentVisualSnapshot, SeatSnapshotInput, StackOverlayLayout, TACTICAL_GHOST_MAX_OPACITY,
    TableViewportMode, TacticalClarityMode, build_arrow_set, build_battlefield_layout,
    build_phase_strip, cluster_permanents, split_cluster,
};
use ef_bevy_table_3d::{
    BudgetTelemetryResource, Card3dEntity, ClarityTransitionState, CommanderCameraRig,
    DEFAULT_CLARITY_TRANSITION_SECS, HeroRigController, PendingTableFrame, RuntimeTimeStep,
    SwarmClusterTransform, TabletopSyncEvent, VfxTriggerQueue, build_headless_tabletop_3d_app,
    build_vfx_aura_binding, compute_camera_pose, distance_3d, rig_clip_spec, sample_table_rig_pose,
};
use ef_mtg_rules::{CardDefId, ObjectId, Phase, PlayerId, SummoningSickness, TapState};
use ef_vfx_summon::SummonPhase;

fn make_seat(player_id: u32, name: &str, is_active: bool) -> SeatSnapshotInput {
    SeatSnapshotInput {
        player_id: PlayerId(player_id),
        display_name: name.to_owned(),
        life: 40,
        commander_damage_received: BTreeMap::new(),
        hand_count: 7,
        library_count: 92,
        graveyard_count: 0,
        mana_pool: ManaPoolSummary::default(),
        static_badges: Vec::new(),
        seat_color_hex: "#4488ff".to_owned(),
        is_active_turn: is_active,
        has_priority: is_active,
    }
}

#[derive(Clone, Copy)]
enum FixtureKind {
    Commander,
    Creature,
    TokenCreature,
    Land,
}

fn make_snapshot(
    object_id: u64,
    owner: u32,
    card_def: &str,
    name: &str,
    kind: FixtureKind,
    combat_role: CombatRole,
    path_aura_id: Option<&str>,
) -> PermanentVisualSnapshot {
    let is_token = matches!(kind, FixtureKind::TokenCreature);
    let is_commander = matches!(kind, FixtureKind::Commander);
    let is_mythic = matches!(kind, FixtureKind::Commander);
    let is_land = matches!(kind, FixtureKind::Land);
    let is_creature = !is_land;
    PermanentVisualSnapshot {
        object_id: ObjectId(object_id),
        owner: PlayerId(owner),
        controller: PlayerId(owner),
        card_def_id: CardDefId(card_def.to_owned()),
        name: name.to_owned(),
        is_token,
        is_commander,
        is_mythic,
        is_land,
        is_creature,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        base_power: is_creature.then_some(2),
        base_toughness: is_creature.then_some(2),
        effective_power: is_creature.then_some(2),
        effective_toughness: is_creature.then_some(2),
        marked_damage: 0,
        counters: BTreeMap::new(),
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role,
        path_aura_id: path_aura_id.map(str::to_owned),
    }
}

fn build_frame(
    local_player: PlayerId,
    seats: &[SeatSnapshotInput],
    clusters: Vec<PermanentCluster>,
    budget: Board3dBudget,
    clarity_mode: TacticalClarityMode,
    camera_focus: CameraFocusTarget,
) -> ArenaTableLayoutFrame {
    let battlefield = build_battlefield_layout(local_player, seats, &clusters, camera_focus);
    let phase_strip = build_phase_strip(
        Phase::PrecombatMain,
        local_player,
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

fn sample_duel_seats() -> Vec<SeatSnapshotInput> {
    vec![make_seat(0, "Seat 0", true), make_seat(1, "Seat 1", false)]
}

fn sample_commander_seats() -> Vec<SeatSnapshotInput> {
    vec![
        make_seat(0, "Seat 0", true),
        make_seat(1, "Seat 1", false),
        make_seat(2, "Seat 2", false),
        make_seat(3, "Seat 3", false),
    ]
}

const fn commander_flags() -> FixtureKind {
    FixtureKind::Commander
}

const fn creature_flags() -> FixtureKind {
    FixtureKind::Creature
}

const fn token_flags() -> FixtureKind {
    FixtureKind::TokenCreature
}

const fn land_flags() -> FixtureKind {
    FixtureKind::Land
}

#[test]
fn initial_frame_spawns_entities_and_wires_components() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![
        make_snapshot(
            1,
            0,
            "cmd_lead",
            "Vanguard Commander",
            commander_flags(),
            CombatRole::Idle,
            Some("preservation"),
        ),
        make_snapshot(
            2,
            0,
            "land_plains",
            "Plains",
            land_flags(),
            CombatRole::Idle,
            None,
        ),
    ];
    let clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );

    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();

    let telemetry = app.world().resource::<BudgetTelemetryResource>();
    assert_eq!(telemetry.active_entities, 2);
    assert_eq!(telemetry.hero_3d_count, 1);
    assert_eq!(telemetry.total_3d_count, 1);
    assert_eq!(telemetry.total_tokens_represented, 2);
    assert_eq!(telemetry.sync_ticks, 1);
    assert!(telemetry.budget_ok);

    let mut q = app
        .world_mut()
        .query::<(&Card3dEntity, &HeroRigController, &SwarmClusterTransform)>();
    let rows: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(rows.len(), 2);

    let commander = rows
        .iter()
        .find(|(c, _, _)| c.object_id == ObjectId(1))
        .expect("commander entity spawned");
    assert_eq!(commander.0.lod_tier, ModelLodTier::Hero3dFull);
    assert_eq!(commander.0.path_aura_id.as_deref(), Some("preservation"));
    assert!(commander.1.cloth_hair_lod_active);
    assert!(commander.1.vfx_aura_active);
    assert_eq!(commander.2.badge_label, "×1");
    assert!((commander.2.current_elevation - 1.0).abs() <= 1.0e-5);
    assert!((commander.2.current_opacity - 1.0).abs() <= 1.0e-5);
}

#[test]
fn swarm_1000_plus_tokens_respects_budget_and_conserves_exact_count() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget {
        max_hero_3d_models: 8,
        max_total_3d_entities: 20,
    };

    let mut snaps = Vec::with_capacity(1_250);
    // 1,000 identical goblin tokens
    for id in 1..=1_000_u64 {
        snaps.push(make_snapshot(
            id,
            0,
            "tok_goblin",
            "Goblin",
            token_flags(),
            CombatRole::Idle,
            Some("destruction"),
        ));
    }
    // 200 distinct soldier tokens on seat 1
    for id in 1_001..=1_200_u64 {
        snaps.push(make_snapshot(
            id,
            1,
            "tok_soldier",
            "Soldier",
            token_flags(),
            CombatRole::Idle,
            None,
        ));
    }
    // 50 distinct unique creatures across the board to pressure the 3D budget cap
    for idx in 0..50_u64 {
        snaps.push(make_snapshot(
            2_000 + idx,
            u32::try_from(idx % 4).expect("seat fits u32"),
            &format!("unique_hero_{idx}"),
            &format!("Hero {idx}"),
            creature_flags(),
            CombatRole::Idle,
            Some("hunt"),
        ));
    }

    let clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let frame = build_frame(
        PlayerId(0),
        &sample_commander_seats(),
        clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();

    let telemetry = app.world().resource::<BudgetTelemetryResource>();
    assert!(telemetry.budget_ok);
    assert!(telemetry.hero_3d_count <= budget.max_hero_3d_models);
    assert!(telemetry.total_3d_count <= budget.max_total_3d_entities);
    assert_eq!(telemetry.hero_3d_count, 8);
    assert_eq!(telemetry.total_3d_count, 20);
    assert_eq!(telemetry.active_entities, 52);
    assert_eq!(telemetry.total_tokens_represented, 1_250);
}

#[test]
fn clarity_toggle_to_tactical_flat_converges_within_150ms() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![
        make_snapshot(
            1,
            0,
            "cmd_lead",
            "Commander",
            commander_flags(),
            CombatRole::Idle,
            Some("harmony"),
        ),
        make_snapshot(
            2,
            0,
            "cr_knight",
            "Knight",
            creature_flags(),
            CombatRole::AttackingPlayer(PlayerId(1)),
            Some("hunt"),
        ),
    ];
    let clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let mut frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame.clone());
    app.update();

    // Advance straight from Cinematic3d -> CombatFocus3d -> TacticalFlatOverlay.
    frame.toggle_clarity_mode();
    frame.toggle_clarity_mode();
    assert_eq!(frame.clarity_mode, TacticalClarityMode::TacticalFlatOverlay);

    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.05;
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update(); // 50 ms

    let clarity = app.world().resource::<ClarityTransitionState>();
    assert_eq!(
        clarity.active_mode,
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert!((clarity.transition_duration_secs - DEFAULT_CLARITY_TRANSITION_SECS).abs() <= 1.0e-6);
    assert!(clarity.progress < 1.0);

    // Intermediate tick should be partially interpolated, not snapped on frame 1.
    let mut q = app.world_mut().query::<&SwarmClusterTransform>();
    for tf in q.iter(app.world()) {
        assert!(tf.current_elevation > 0.0 && tf.current_elevation < 1.0);
        assert!(tf.current_opacity > TACTICAL_GHOST_MAX_OPACITY && tf.current_opacity < 1.0);
    }

    app.update(); // 100 ms
    app.update(); // 150 ms

    let clarity_done = app.world().resource::<ClarityTransitionState>();
    assert!((clarity_done.progress - 1.0).abs() <= 1.0e-6);

    for tf in q.iter(app.world()) {
        assert_eq!(tf.current_elevation, 0.0);
        assert!(tf.current_opacity <= TACTICAL_GHOST_MAX_OPACITY);
        assert!(tf.is_flat_tactical(TACTICAL_GHOST_MAX_OPACITY));
    }

    let events = &app.world().resource::<VfxTriggerQueue>().events;
    assert!(events.iter().any(|ev| matches!(
        ev,
        TabletopSyncEvent::ClarityModeChanged {
            previous: TacticalClarityMode::Cinematic3d,
            next: TacticalClarityMode::TacticalFlatOverlay,
            ..
        }
    )));
}

#[test]
fn combat_focus_vs_cinematic_elevation_and_opacity_targets() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![
        make_snapshot(
            1,
            0,
            "cmd_lead",
            "Commander",
            commander_flags(),
            CombatRole::Idle,
            None,
        ),
        make_snapshot(
            2,
            0,
            "cr_bg",
            "Idle Guard",
            creature_flags(),
            CombatRole::Idle,
            None,
        ),
        make_snapshot(
            3,
            0,
            "cr_atk",
            "Striker",
            creature_flags(),
            CombatRole::AttackingPlayer(PlayerId(1)),
            None,
        ),
    ];

    let cinematic_clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let cinematic_frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        cinematic_clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::CombatLane,
    );
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.2;
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(cinematic_frame);
    app.update();

    let mut q = app
        .world_mut()
        .query::<(&Card3dEntity, &SwarmClusterTransform)>();
    for (_, tf) in q.iter(app.world()) {
        assert!((tf.current_elevation - 1.0).abs() <= 1.0e-5);
        assert!((tf.current_opacity - 1.0).abs() <= 1.0e-5);
    }

    let combat_clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::CombatFocus3d);
    let combat_frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        combat_clusters,
        budget,
        TacticalClarityMode::CombatFocus3d,
        CameraFocusTarget::CombatLane,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(combat_frame);
    app.update();

    let rows: Vec<_> = q.iter(app.world()).collect();
    let focal_cmd = rows
        .iter()
        .find(|(c, _)| c.object_id == ObjectId(1))
        .unwrap();
    let bg_idle = rows
        .iter()
        .find(|(c, _)| c.object_id == ObjectId(2))
        .unwrap();
    let focal_atk = rows
        .iter()
        .find(|(c, _)| c.object_id == ObjectId(3))
        .unwrap();

    assert!((focal_cmd.1.current_opacity - 1.0).abs() <= 1.0e-5);
    assert!((focal_atk.1.current_elevation - 1.0).abs() <= 1.0e-5);
    assert!(bg_idle.1.current_opacity < focal_cmd.1.current_opacity);
    assert!(bg_idle.1.current_elevation < focal_atk.1.current_elevation);
}

#[test]
fn clarity_round_trip_flat_back_to_cinematic_restores_elevation() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![make_snapshot(
        10,
        0,
        "cmd_alpha",
        "Alpha",
        commander_flags(),
        CombatRole::Idle,
        Some("erudition"),
    )];
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.15;

    let flat_clusters =
        cluster_permanents(&snaps, &budget, TacticalClarityMode::TacticalFlatOverlay);
    let flat_frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        flat_clusters,
        budget,
        TacticalClarityMode::TacticalFlatOverlay,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(flat_frame);
    app.update();

    let mut q = app
        .world_mut()
        .query::<(&HeroRigController, &SwarmClusterTransform)>();
    let (rig_flat, tf_flat) = q.single(app.world()).unwrap();
    assert_eq!(tf_flat.current_elevation, 0.0);
    assert!(tf_flat.current_opacity <= TACTICAL_GHOST_MAX_OPACITY);
    assert!(!rig_flat.vfx_aura_active);

    let cin_clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let cin_frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        cin_clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(cin_frame);
    app.update();

    let (rig_cin, tf_cin) = q.single(app.world()).unwrap();
    assert!((tf_cin.current_elevation - 1.0).abs() <= 1.0e-5);
    assert!((tf_cin.current_opacity - 1.0).abs() <= 1.0e-5);
    assert!(rig_cin.vfx_aura_active);
}

#[test]
fn commander_4p_camera_damps_across_all_focus_targets() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let seats = sample_commander_seats();
    let snaps = vec![make_snapshot(
        42,
        2,
        "cmd_seat2",
        "Seat 2 Commander",
        commander_flags(),
        CombatRole::Idle,
        Some("nihility"),
    )];
    let clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.05;

    let targets = [
        CameraFocusTarget::Overview,
        CameraFocusTarget::ActiveSeat(PlayerId(2)),
        CameraFocusTarget::CombatLane,
        CameraFocusTarget::StackCenter,
        CameraFocusTarget::InspectCard(ObjectId(42)),
    ];

    for target in targets {
        let frame = build_frame(
            PlayerId(0),
            &seats,
            clusters.clone(),
            budget,
            TacticalClarityMode::Cinematic3d,
            target,
        );
        app.world_mut()
            .resource_mut::<PendingTableFrame>()
            .set(frame);
        app.update();

        let rig_after_one = app.world().resource::<CommanderCameraRig>().clone();
        assert_eq!(
            rig_after_one.viewport_mode,
            TableViewportMode::CommanderAdaptiveSeats
        );
        assert_eq!(rig_after_one.focus_target, target);
        let dist_after_one = rig_after_one.eye_distance_to_target();

        // Advance several ticks to verify monotonic damped convergence without overshoot.
        for _ in 0..30 {
            app.update();
        }
        let rig_settled = app.world().resource::<CommanderCameraRig>();
        let dist_settled = rig_settled.eye_distance_to_target();
        assert!(dist_settled <= dist_after_one);
        assert!(dist_settled < 0.01);
        assert!(rig_settled.look_at_distance_to_target() < 0.01);
    }
}

#[test]
fn duel_1v1_camera_targets_distinct_from_commander_4p() {
    let (duel_eye, _) = compute_camera_pose(
        TableViewportMode::Duel1v1Vertical,
        CameraFocusTarget::Overview,
        None,
    );
    let (cmd_eye, _) = compute_camera_pose(
        TableViewportMode::CommanderAdaptiveSeats,
        CameraFocusTarget::Overview,
        None,
    );
    assert!(distance_3d(duel_eye, cmd_eye) > 1.0);
}

#[test]
fn removing_clusters_and_player_concede_leave_zero_orphans() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![
        make_snapshot(
            1,
            0,
            "c1",
            "Card 1",
            creature_flags(),
            CombatRole::Idle,
            None,
        ),
        make_snapshot(
            2,
            1,
            "c2",
            "Card 2",
            creature_flags(),
            CombatRole::Idle,
            None,
        ),
        make_snapshot(
            3,
            1,
            "c3",
            "Card 3",
            creature_flags(),
            CombatRole::Idle,
            None,
        ),
    ];
    let frame1 = build_frame(
        PlayerId(0),
        &sample_commander_seats(),
        cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d),
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame1);
    app.update();
    assert_eq!(
        app.world()
            .resource::<BudgetTelemetryResource>()
            .active_entities,
        3
    );

    // Seat 1 concedes -> both of Seat 1's clusters disappear.
    let survivors = vec![snaps[0].clone()];
    let frame2 = build_frame(
        PlayerId(0),
        &sample_commander_seats(),
        cluster_permanents(&survivors, &budget, TacticalClarityMode::Cinematic3d),
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame2);
    app.update();

    let mut q = app.world_mut().query::<(Entity, &Card3dEntity)>();
    let live: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].1.object_id, ObjectId(1));

    let telemetry = app.world().resource::<BudgetTelemetryResource>();
    assert_eq!(telemetry.active_entities, 1);
    assert_eq!(telemetry.total_tokens_represented, 1);

    // Clear entire table -> zero orphan entities remain.
    let frame3 = build_frame(
        PlayerId(0),
        &sample_commander_seats(),
        Vec::new(),
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame3);
    app.update();
    assert_eq!(q.iter(app.world()).count(), 0);
    assert_eq!(
        app.world()
            .resource::<BudgetTelemetryResource>()
            .active_entities,
        0
    );

    let despawn_count = app
        .world()
        .resource::<VfxTriggerQueue>()
        .events
        .iter()
        .filter(|e| matches!(e, TabletopSyncEvent::ClusterDespawned { .. }))
        .count();
    assert_eq!(despawn_count, 3);
}

#[test]
fn cluster_split_triggers_slide_animation_and_emits_split_event() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps: Vec<_> = (1..=10_u64)
        .map(|id| {
            make_snapshot(
                id,
                0,
                "tok_elf",
                "Elf",
                token_flags(),
                CombatRole::Idle,
                None,
            )
        })
        .collect();
    let initial_clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    let source_cluster_id = initial_clusters[0].cluster_id;

    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.05;
    let frame1 = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        initial_clusters.clone(),
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame1);
    app.update();

    let split_clusters = split_cluster(
        &initial_clusters,
        &ClusterSplitRequest {
            cluster_id: source_cluster_id,
            split_count: 4,
            new_role: CombatRole::AttackingPlayer(PlayerId(1)),
        },
    )
    .expect("cluster split succeeds");

    let frame2 = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        split_clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::CombatLane,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame2);
    app.update();

    let mut q = app
        .world_mut()
        .query::<(&Card3dEntity, &SwarmClusterTransform)>();
    let rows: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(rows.len(), 2);

    let split_entity = rows
        .iter()
        .find(|(c, _)| c.cluster_id != source_cluster_id)
        .expect("split cluster spawned");
    assert_eq!(split_entity.1.count, 4);
    assert!(split_entity.1.split_anim_progress > 0.0 && split_entity.1.split_anim_progress < 1.0);

    // Advance remaining 200ms to finish the 250ms split slide animation.
    for _ in 0..4 {
        app.update();
    }
    let settled = q
        .iter(app.world())
        .find(|(c, _)| c.cluster_id != source_cluster_id)
        .expect("split cluster still present");
    assert!((settled.1.split_anim_progress - 1.0).abs() <= 1.0e-5);
    assert_eq!(
        app.world()
            .resource::<BudgetTelemetryResource>()
            .total_tokens_represented,
        10
    );

    assert!(
        app.world()
            .resource::<VfxTriggerQueue>()
            .events
            .iter()
            .any(|ev| matches!(
                ev,
                TabletopSyncEvent::ClusterSplit {
                    source_cluster_id: Some(src),
                    count: 4,
                    ..
                } if *src == source_cluster_id
            ))
    );
}

#[test]
fn rig_clip_switching_resets_clock_and_advances_deterministically() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![make_snapshot(
        7,
        0,
        "cr_duelist",
        "Duelist",
        creature_flags(),
        CombatRole::Idle,
        Some("hunt"),
    )];
    let mut clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.25;

    let frame1 = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters.clone(),
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame1);
    app.update();

    let mut q = app.world_mut().query::<&HeroRigController>();
    let t1 = q.single(app.world()).unwrap().clip_time_secs;
    assert!((t1 - 0.25).abs() <= 1.0e-5);

    clusters[0].champion_3d_model.anim_clip = AnimClipState::AttackStrike;
    let frame2 = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::CombatLane,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame2);
    app.update();

    let rig = q.single(app.world()).unwrap();
    assert_eq!(rig.anim_clip, AnimClipState::AttackStrike);
    // Reset to 0.0 during sync, then advanced by 0.25s in step_hero_rig_and_camera.
    assert!((rig.clip_time_secs - 0.25).abs() <= 1.0e-5);

    // Non-looping AttackStrike clamps at duration_secs.
    for _ in 0..5 {
        app.update();
    }
    let spec = rig_clip_spec(AnimClipState::AttackStrike);
    assert!((q.single(app.world()).unwrap().clip_time_secs - spec.duration_secs).abs() <= 1.0e-5);
}

#[test]
fn path_aura_binding_and_summon_events_emit_to_queue_and_message_bus() {
    #[derive(Resource, Default)]
    struct CollectedMessages(Vec<TabletopSyncEvent>);

    fn collect_messages(
        mut reader: MessageReader<TabletopSyncEvent>,
        mut out: ResMut<CollectedMessages>,
    ) {
        for ev in reader.read() {
            out.0.push(ev.clone());
        }
    }

    let mut app = build_headless_tabletop_3d_app();
    app.init_resource::<CollectedMessages>().add_systems(
        Update,
        collect_messages.after(ef_bevy_table_3d::sync_arena_frame_to_ecs),
    );

    let budget = Board3dBudget::default();
    let snaps = vec![make_snapshot(
        99,
        0,
        "cmd_summon",
        "Herald",
        commander_flags(),
        CombatRole::Idle,
        Some("elation"),
    )];
    let mut clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::Cinematic3d);
    clusters[0].champion_3d_model.anim_clip = AnimClipState::SummonEntry;

    let frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();

    let queue_events = &app.world().resource::<VfxTriggerQueue>().events;
    assert!(queue_events.iter().any(|e| matches!(
        e,
        TabletopSyncEvent::PathAuraBound { path_aura_id, .. } if path_aura_id == "elation"
    )));
    assert!(queue_events.iter().any(|e| matches!(
        e,
        TabletopSyncEvent::SummonTriggered {
            clip: AnimClipState::SummonEntry,
            ..
        }
    )));

    let bus_events = &app.world().resource::<CollectedMessages>().0;
    assert_eq!(bus_events.len(), queue_events.len());
}

#[test]
fn vfx_aura_dims_off_during_tactical_flat_overlay() {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget::default();
    let snaps = vec![make_snapshot(
        5,
        0,
        "cmd_aura",
        "Aura Lord",
        commander_flags(),
        CombatRole::Idle,
        Some("abundance"),
    )];
    let clusters = cluster_permanents(&snaps, &budget, TacticalClarityMode::TacticalFlatOverlay);
    let frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters,
        budget,
        TacticalClarityMode::TacticalFlatOverlay,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();

    let mut q = app.world_mut().query::<&HeroRigController>();
    assert!(!q.single(app.world()).unwrap().vfx_aura_active);
}

#[test]
fn rig_binding_samples_valid_pose_frame_via_ef_rig_anim() {
    let spec = rig_clip_spec(AnimClipState::UltimateBurst);
    let mid_pose = sample_table_rig_pose(AnimClipState::UltimateBurst, spec.duration_secs * 0.5);
    let bone_pose = mid_pose.get(spec.root_bone);
    assert!((bone_pose.translation.y - spec.lift_amplitude).abs() <= 1.0e-4);

    let binding = build_vfx_aura_binding("remembrance", AnimClipState::UltimateBurst);
    assert_eq!(binding.initial_phase, SummonPhase::BossRoar);
    assert!(binding.preview_tint.is_hdr_safe());
}

#[test]
fn budget_telemetry_resource_serde_round_trip() {
    let original = BudgetTelemetryResource {
        active_entities: 52,
        hero_3d_count: 12,
        total_3d_count: 32,
        max_hero_budget: 12,
        max_total_budget: 32,
        budget_ok: true,
        total_tokens_represented: 1_250,
        sync_ticks: 42,
    };
    let json = serde_json::to_string(&original).expect("serialize telemetry");
    let decoded: BudgetTelemetryResource =
        serde_json::from_str(&json).expect("deserialize telemetry");
    assert_eq!(decoded, original);
}

#[test]
fn vfx_trigger_queue_enforces_bounded_retention() {
    let mut queue = VfxTriggerQueue {
        events: Vec::new(),
        max_retained: 2,
    };
    for id in 1..=4_u64 {
        queue.push(TabletopSyncEvent::ClusterDespawned {
            cluster_id: id,
            object_id: ObjectId(id),
        });
    }
    assert_eq!(queue.len(), 2);
    let drained = queue.drain_all();
    assert!(queue.is_empty());
    assert!(matches!(
        drained[0],
        TabletopSyncEvent::ClusterDespawned { cluster_id: 3, .. }
    ));
    assert!(matches!(
        drained[1],
        TabletopSyncEvent::ClusterDespawned { cluster_id: 4, .. }
    ));
}

#[test]
fn over_budget_frame_flags_budget_ok_false_truthfully() {
    let mut app = build_headless_tabletop_3d_app();
    let generous = Board3dBudget {
        max_hero_3d_models: 10,
        max_total_3d_entities: 10,
    };
    let snaps = vec![
        make_snapshot(1, 0, "a", "A", commander_flags(), CombatRole::Idle, None),
        make_snapshot(2, 0, "b", "B", commander_flags(), CombatRole::Idle, None),
    ];
    let clusters = cluster_permanents(&snaps, &generous, TacticalClarityMode::Cinematic3d);
    let strict_budget = Board3dBudget {
        max_hero_3d_models: 1,
        max_total_3d_entities: 1,
    };
    let frame = build_frame(
        PlayerId(0),
        &sample_duel_seats(),
        clusters,
        strict_budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame);
    app.update();

    let telemetry = app.world().resource::<BudgetTelemetryResource>();
    assert_eq!(telemetry.hero_3d_count, 2);
    assert_eq!(telemetry.max_hero_budget, 1);
    assert!(!telemetry.budget_ok);
}
