#![forbid(unsafe_code)]

//! Wave G141 QA covering Bevy 0.20.1 ECS tabletop zone/step bijections,
//! physics and transform sanitization, observer targeting deduplication,
//! AccessKit determinism, and canonical snapshot digest ordering.

use std::collections::BTreeSet;

use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use ef_bevy_ecs_tabletop::a11y::CardAccessibilityTraits;
use ef_bevy_ecs_tabletop::events::MAX_INTERACTION_LOG_LEN;
use ef_bevy_ecs_tabletop::events::{InteractionRecord, InteractionRecordKind};
use ef_bevy_ecs_tabletop::{
    CARD_HEIGHT, CARD_THICKNESS, CARD_WIDTH, CardClicked, CardDragStarted, CardDroppedOnTarget,
    CardEntity, CardFocusState, CardHoverState, CardHovered, CardZone, CommanderTag,
    DEFAULT_ARC_APEX, DEFAULT_ARC_SAMPLES, DEFAULT_HOVER_LIFT, DEFAULT_SPRING_DAMPING,
    DEFAULT_SPRING_STIFFNESS, MAX_ARC_SAMPLES, MAX_TABLETOP_ENTITY_CAP, ManaSourceTag,
    TabletopCardPhysics, TabletopCardSlot, TabletopInteractionLog, TabletopScreenState,
    TabletopTimeStep, TapState, TargetableTag, TargetingArcEntity, TargetingArcSamples,
    TargetingSource, TurnStepState, build_card_a11y_node, build_headless_ecs_tabletop_app,
    ecs_snapshot_digest, export_ecs_snapshot, sample_cubic_bezier_arc, spawn_tabletop_card,
};
use ef_mtg_rules::{ObjectId, PlayerId, ZoneKind};

#[test]
fn zone_and_turn_step_bijection_and_screen_state_parity() {
    let all_zones = [
        CardZone::Library,
        CardZone::Hand,
        CardZone::Battlefield,
        CardZone::Graveyard,
        CardZone::Stack,
        CardZone::Exile,
        CardZone::Command,
    ];
    for zone in all_zones {
        let rules_zone: ZoneKind = zone.into();
        let round_trip: CardZone = rules_zone.into();
        assert_eq!(round_trip, zone);
        assert!(zone.label().is_ascii() && !zone.label().is_empty());
        assert_eq!(zone.to_string(), zone.label());
    }

    // All 12 turn steps match CR 500-514 ordering, wrap exactly once from Cleanup to Untap,
    // and match ef_mtg_rules::Phase priority rules.
    assert_eq!(TurnStepState::ALL_IN_ORDER.len(), 12);
    for (idx, &step) in TurnStepState::ALL_IN_ORDER.iter().enumerate() {
        assert_eq!(step.index(), idx);
        assert!(step.label().is_ascii() && !step.label().is_empty());
        assert_eq!(TurnStepState::from_phase(step.to_phase()), step);
        assert_eq!(
            step.grants_normal_priority(),
            step.to_phase().grants_normal_priority()
        );
        let (next, wrapped) = step.next_step();
        let expected_next = TurnStepState::ALL_IN_ORDER[(idx + 1) % 12];
        assert_eq!(next, expected_next);
        assert_eq!(wrapped, idx == 11);
    }
    assert!(!TurnStepState::Untap.grants_normal_priority());
    assert!(!TurnStepState::Cleanup.grants_normal_priority());
    assert!(TurnStepState::PrecombatMain.grants_normal_priority());

    // TabletopScreenState labels are pure ASCII and only match-active screens report active.
    assert_eq!(TabletopScreenState::ALL.len(), 7);
    let mut active = BTreeSet::new();
    for screen in TabletopScreenState::ALL {
        assert!(screen.label().is_ascii() && !screen.label().is_empty());
        if screen.is_active_tabletop() {
            active.insert(screen);
        }
    }
    assert_eq!(
        active,
        BTreeSet::from([
            TabletopScreenState::Mulligan,
            TabletopScreenState::InMatch,
            TabletopScreenState::ColorChallenge,
        ])
    );

    const {
        assert!(CARD_WIDTH > 0.0);
        assert!(CARD_HEIGHT > CARD_WIDTH);
        assert!(CARD_THICKNESS > 0.0);
        assert!(MAX_ARC_SAMPLES >= DEFAULT_ARC_SAMPLES);
        assert!(MAX_TABLETOP_ENTITY_CAP >= 1);
    }
}

#[test]
fn physics_and_transform_sanitization_and_slam_floor() {
    let nan_slot = TabletopCardSlot::new(
        CardZone::Battlefield,
        PlayerId(0),
        0,
        Vec3::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
    );
    assert_eq!(nan_slot.rest_position, Vec3::ZERO);

    let mut physics = TabletopCardPhysics::new(f32::NAN);
    assert_eq!(physics.rest_height, 0.0);
    assert_eq!(physics.current_height, 0.0);
    assert_eq!(physics.target_height, 0.0);

    // Corrupt every mutable physics field and verify step() self-heals to finite bounds.
    physics.rest_height = f32::INFINITY;
    physics.hover_lift = f32::NEG_INFINITY;
    physics.target_height = f32::NAN;
    physics.current_height = f32::NAN;
    physics.vertical_velocity = f32::INFINITY;
    physics.spring_stiffness = -50.0;
    physics.spring_damping = f32::NAN;
    physics.step(f32::INFINITY);
    assert_eq!(physics.rest_height, 0.0);
    assert_eq!(physics.hover_lift, DEFAULT_HOVER_LIFT);
    assert_eq!(physics.spring_stiffness, DEFAULT_SPRING_STIFFNESS);
    assert_eq!(physics.spring_damping, DEFAULT_SPRING_DAMPING);
    assert!(physics.current_height.is_finite());
    assert!(physics.target_height.is_finite());
    assert!(physics.vertical_velocity.is_finite());

    // Slam impulse must never tunnel below rest_height - 0.01.
    let mut slam = TabletopCardPhysics::new(0.25);
    slam.trigger_slam();
    for _ in 0..120 {
        slam.step(1.0 / 60.0);
        assert!(slam.current_height.is_finite());
        assert!(slam.current_height >= slam.rest_height - 0.01 - 1e-6);
    }
    assert!((slam.current_height - slam.rest_height).abs() < 1e-3);

    // Targeting arc construction sanitizes non-finite endpoints/apex and sampler caps samples.
    let mut app = build_headless_ecs_tabletop_app();
    let entity = app.world_mut().spawn_empty().id();
    let arc = TargetingArcEntity::new(
        entity,
        None,
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(0.0, f32::INFINITY, 0.0),
        f32::NEG_INFINITY,
        MAX_ARC_SAMPLES + 500,
    );
    assert_eq!(arc.start, Vec3::ZERO);
    assert_eq!(arc.end, Vec3::ZERO);
    assert_eq!(arc.apex_height, 0.0);
    assert_eq!(arc.sample_count, MAX_ARC_SAMPLES);
    assert!(
        sample_cubic_bezier_arc(Vec3::ZERO, Vec3::X, DEFAULT_ARC_APEX, 0).is_empty(),
        "0 samples yields empty polyline"
    );
    assert_eq!(
        sample_cubic_bezier_arc(Vec3::Y, Vec3::X, DEFAULT_ARC_APEX, 1),
        vec![Vec3::Y]
    );
    assert_eq!(
        sample_cubic_bezier_arc(Vec3::ZERO, Vec3::X, DEFAULT_ARC_APEX, MAX_ARC_SAMPLES + 500).len(),
        MAX_ARC_SAMPLES
    );

    // Live ECS tick recovers non-finite translation (X/Y/Z), rotation, and scale.
    let card_entity = app
        .world_mut()
        .spawn((
            CardEntity::new(ObjectId(55), "Island", PlayerId(0), CardZone::Battlefield),
            TabletopCardSlot::new(CardZone::Battlefield, PlayerId(0), 0, Vec3::ZERO),
            TapState::Tapped,
            CardHoverState::Idle,
            CardFocusState::Unfocused,
            TabletopCardPhysics::new(0.0),
            Transform {
                translation: Vec3::new(f32::NAN, f32::INFINITY, 0.5),
                rotation: Quat::from_xyzw(f32::NAN, f32::NAN, f32::NAN, f32::NAN),
                scale: Vec3::new(f32::NAN, 1.0, f32::NEG_INFINITY),
            },
        ))
        .id();
    let card_entity_z = app
        .world_mut()
        .spawn((
            CardEntity::new(ObjectId(56), "Plains", PlayerId(0), CardZone::Battlefield),
            TabletopCardSlot::new(CardZone::Battlefield, PlayerId(0), 1, Vec3::ZERO),
            TapState::Untapped,
            CardHoverState::Idle,
            CardFocusState::Unfocused,
            TabletopCardPhysics::new(0.0),
            Transform {
                translation: Vec3::new(1.25, 0.0, f32::NEG_INFINITY),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
        ))
        .id();
    app.world_mut().resource_mut::<TabletopTimeStep>().dt_secs = 1.0 / 60.0;
    app.update();
    let tf = app
        .world()
        .get::<Transform>(card_entity)
        .expect("transform present");
    assert_eq!(tf.translation.x, 0.0);
    assert!(tf.translation.y.is_finite());
    assert_eq!(tf.translation.z, 0.5);
    assert!(tf.rotation.is_finite());
    assert_eq!(tf.scale, Vec3::ONE);
    let tf_z = app
        .world()
        .get::<Transform>(card_entity_z)
        .expect("transform present");
    assert_eq!(tf_z.translation.x, 1.25);
    assert_eq!(tf_z.translation.z, 0.0);
    assert_eq!(tf_z.scale, Vec3::ONE);
}

#[test]
fn observer_targeting_dedup_interaction_log_cap_and_a11y_determinism() {
    let mut app = build_headless_ecs_tabletop_app();
    let mut commands = app.world_mut().commands();
    let source = spawn_tabletop_card(
        &mut commands,
        CardEntity::new(
            ObjectId(1),
            "Lightning Bolt",
            PlayerId(0),
            CardZone::Battlefield,
        ),
        TabletopCardSlot::new(
            CardZone::Battlefield,
            PlayerId(0),
            0,
            Vec3::new(-0.5, 0.0, 0.0),
        ),
        TapState::Untapped,
    );
    let illegal_target = spawn_tabletop_card(
        &mut commands,
        CardEntity::new(ObjectId(2), "Emblem", PlayerId(1), CardZone::Command),
        TabletopCardSlot::new(CardZone::Command, PlayerId(1), 0, Vec3::new(0.5, 0.0, 0.0)),
        TapState::Untapped,
    );
    let legal_target = spawn_tabletop_card(
        &mut commands,
        CardEntity::new(
            ObjectId(3),
            "Grizzly Bears",
            PlayerId(1),
            CardZone::Battlefield,
        ),
        TabletopCardSlot::new(
            CardZone::Battlefield,
            PlayerId(1),
            0,
            Vec3::new(1.0, 0.0, 0.0),
        ),
        TapState::Untapped,
    );
    app.world_mut().flush();
    app.world_mut()
        .entity_mut(legal_target)
        .insert((TargetableTag, ManaSourceTag));
    app.world_mut().entity_mut(source).insert(CommanderTag);

    // Trigger hover, click (tap toggle), and double drag-start to verify canonical arc dedup.
    app.world_mut().trigger(CardHovered {
        entity: source,
        hovered: true,
    });
    app.world_mut().trigger(CardClicked {
        entity: source,
        toggle_tap: true,
    });
    app.world_mut().trigger(CardDragStarted {
        entity: source,
        origin: Vec3::new(f32::NAN, 0.0, 0.0),
    });
    app.world_mut().trigger(CardDragStarted {
        entity: source,
        origin: Vec3::new(-0.5, 0.0, 0.0),
    });
    app.update();

    assert_eq!(app.world().get::<TapState>(source), Some(&TapState::Tapped));
    assert_eq!(
        app.world().get::<CardHoverState>(source),
        Some(&CardHoverState::Dragged)
    );
    let arc_count = app
        .world_mut()
        .query::<&TargetingArcEntity>()
        .iter(app.world())
        .count();
    assert_eq!(arc_count, 1, "repeated drag start must not duplicate arcs");

    // Dropping onto an untargetable entity must fail closed and clear target_entity.
    app.world_mut().trigger(CardDroppedOnTarget {
        entity: source,
        target: illegal_target,
        drop_position: Vec3::new(0.5, 0.0, 0.0),
    });
    app.update();
    assert_eq!(
        app.world()
            .get::<TargetingSource>(source)
            .and_then(|s| s.target_entity),
        None
    );

    // Dropping onto a TargetableTag entity locks the target and updates canonical arc samples.
    app.world_mut().trigger(CardDroppedOnTarget {
        entity: source,
        target: legal_target,
        drop_position: Vec3::new(1.0, 0.0, 0.0),
    });
    // Manually spawn a duplicate arc for the same source to exercise sync_targeting_arcs dedup.
    app.world_mut().spawn(TargetingArcEntity::new(
        source,
        Some(legal_target),
        Vec3::new(-0.5, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        DEFAULT_ARC_APEX,
        DEFAULT_ARC_SAMPLES,
    ));
    app.update();

    let remaining_arcs = app
        .world_mut()
        .query::<&TargetingArcEntity>()
        .iter(app.world())
        .count();
    assert_eq!(remaining_arcs, 1, "sync_targeting_arcs must deduplicate");
    let samples = app.world().resource::<TargetingArcSamples>();
    assert_eq!(samples.arcs.len(), 1);
    assert_eq!(samples.arcs[&source].target_entity, Some(legal_target));

    // Ring buffer caps TabletopInteractionLog at MAX_INTERACTION_LOG_LEN.
    let mut log = app.world_mut().resource_mut::<TabletopInteractionLog>();
    log.clear();
    for _ in 0..(MAX_INTERACTION_LOG_LEN + 25) {
        log.push(InteractionRecord {
            kind: InteractionRecordKind::Hovered,
            source,
            target: None,
        });
    }
    assert_eq!(log.records().len(), MAX_INTERACTION_LOG_LEN);

    // AccessKit node output is deterministic and includes role traits cleanly.
    let card = app.world().get::<CardEntity>(source).expect("source card");
    let node = build_card_a11y_node(
        card,
        CardAccessibilityTraits {
            tap_state: TapState::Tapped,
            hover_state: CardHoverState::Hovered,
            focus_state: CardFocusState::Inspected,
            is_commander: true,
            is_mana_source: true,
            is_targetable: true,
        },
    );
    assert_eq!(node.role(), accesskit::Role::Button);
    assert_eq!(
        node.label(),
        Some("Lightning Bolt (battlefield, seat 0) [commander]")
    );
    assert_eq!(node.toggled(), Some(accesskit::Toggled::True));
    assert_eq!(node.is_selected(), Some(true));
    assert_eq!(node.state_description(), Some("tapped, hovered, inspected"));
    assert_eq!(node.description(), Some("mana source, legal target"));
}

#[test]
fn snapshot_digest_canonical_ordering_and_height_quantization() {
    let mut app_a = build_headless_ecs_tabletop_app();
    let mut app_b = build_headless_ecs_tabletop_app();

    let specs = [
        (
            ObjectId(10),
            "Sol Ring",
            PlayerId(0),
            CardZone::Battlefield,
            TapState::Untapped,
        ),
        (
            ObjectId(2),
            "Forest",
            PlayerId(1),
            CardZone::Battlefield,
            TapState::Tapped,
        ),
        (
            ObjectId(30),
            "Swords to Plowshares",
            PlayerId(2),
            CardZone::Stack,
            TapState::Untapped,
        ),
    ];

    {
        let mut cmds = app_a.world_mut().commands();
        for (id, name, seat, zone, tap) in specs {
            spawn_tabletop_card(
                &mut cmds,
                CardEntity::new(id, name, seat, zone),
                TabletopCardSlot::new(zone, seat, 0, Vec3::ZERO),
                tap,
            );
        }
        app_a.world_mut().flush();
    }
    {
        let mut cmds = app_b.world_mut().commands();
        for (id, name, seat, zone, tap) in specs.into_iter().rev() {
            spawn_tabletop_card(
                &mut cmds,
                CardEntity::new(id, name, seat, zone),
                TabletopCardSlot::new(zone, seat, 0, Vec3::ZERO),
                tap,
            );
        }
        app_b.world_mut().flush();
    }

    let snap_a = export_ecs_snapshot(app_a.world_mut());
    let snap_b = export_ecs_snapshot(app_b.world_mut());
    assert_eq!(snap_a, snap_b);
    assert_eq!(
        snap_a.cards.iter().map(|c| c.object_id).collect::<Vec<_>>(),
        vec![ObjectId(2), ObjectId(10), ObjectId(30)]
    );
    assert_eq!(
        ecs_snapshot_digest(app_a.world_mut()),
        ecs_snapshot_digest(app_b.world_mut())
    );

    // Non-finite physics heights quantize safely without panicking.
    let mut q = app_a
        .world_mut()
        .query::<(&CardEntity, &mut TabletopCardPhysics)>();
    for (card, mut phys) in q.iter_mut(app_a.world_mut()) {
        phys.current_height = match card.object_id.0 {
            2 => f32::NAN,
            10 => f32::INFINITY,
            _ => f32::NEG_INFINITY,
        };
    }
    let corrupted_snap = export_ecs_snapshot(app_a.world_mut());
    assert_eq!(corrupted_snap.cards[0].height_tenths_mm, 0);
    assert_eq!(corrupted_snap.cards[1].height_tenths_mm, 0);
    assert_eq!(corrupted_snap.cards[2].height_tenths_mm, 0);
}
