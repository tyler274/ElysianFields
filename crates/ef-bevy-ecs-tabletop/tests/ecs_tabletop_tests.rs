//! Headless Bevy 0.20.1 ECS tests for `ef-bevy-ecs-tabletop`.

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

use accesskit::{Role, Toggled};
use avian3d::prelude::{Collider, RigidBody};
use bevy::a11y::AccessibilityNode;
use bevy::camera::NormalizedRenderTarget;
use bevy::ecs::entity::Entity;
use bevy::math::{Vec2, Vec3};
use bevy::picking::backend::HitData;
use bevy::picking::events::{
    Pointer, PointerClick, PointerDragDrop, PointerDragStart, PointerOut, PointerOver,
};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use bevy::state::state::{NextState, State};
use bevy::transform::components::Transform;
use ef_bevy_ecs_tabletop::{
    CARD_HEIGHT, CARD_THICKNESS, CARD_WIDTH, CardClicked, CardDragStarted, CardDroppedOnTarget,
    CardEntity, CardEntityIndex, CardFocusState, CardHoverState, CardHovered, CardZone,
    CommanderTag, DEFAULT_ARC_APEX, DEFAULT_ARC_SAMPLES, DEFAULT_HOVER_LIFT, InteractionRecordKind,
    ManaSourceTag, TabletopCardPhysics, TabletopCardSlot, TabletopInteractionLog,
    TabletopScreenState, TabletopTimeStep, TapState, TargetableTag, TargetingArcEntity,
    TargetingArcSamples, TargetingSource, TurnStepState, arc_control_points,
    build_headless_ecs_tabletop_app, ecs_snapshot_digest, export_ecs_snapshot,
    ingest_redacted_snapshot, sample_cubic_bezier_arc, spawn_tabletop_card,
};
use ef_commander_live_session::{
    CardView, CombatView, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole, SessionPhase,
};
use ef_mtg_rules::{
    CardDefId, CardKind, Color, CommanderStatus, ManaCost, ManaPool, ObjectId, Phase, PlayerId,
    PlayerStatus, SummoningSickness, TapState as RulesTapState, TargetRequirement, ZoneKind,
};

fn spawn_test_card(
    app: &mut bevy::app::App,
    object_id: u64,
    name: &str,
    seat: u32,
    zone: CardZone,
    pos: Vec3,
) -> Entity {
    let mut commands = app.world_mut().commands();
    let entity = spawn_tabletop_card(
        &mut commands,
        CardEntity::new(ObjectId(object_id), name, PlayerId(seat), zone),
        TabletopCardSlot::new(zone, PlayerId(seat), object_id as usize, pos),
        TapState::Untapped,
    );
    app.world_mut().flush();
    entity
}

fn test_pointer(position: Vec2) -> Pointer {
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 1280,
            height: 720,
        },
        position,
    };
    Pointer::new(PointerId::Mouse, location)
}

fn test_hit(camera: Entity, pos: Vec3) -> HitData {
    HitData::new(camera, 1.0, Some(pos), Some(Vec3::Y))
}

fn sample_card_view(
    object_id: u64,
    name: &str,
    owner: u32,
    kind: CardKind,
    tapped: bool,
    commander: CommanderStatus,
    mana_production: Vec<Color>,
) -> CardView {
    CardView {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId(object_id.to_string()),
        name: name.to_owned(),
        kind,
        timing: ef_mtg_rules::SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production,
        power_toughness: if kind == CardKind::Creature {
            Some((3, 3))
        } else {
            None
        },
        keywords: BTreeSet::new(),
        commander_status: commander,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        owner: PlayerId(owner),
        controller: PlayerId(owner),
        tapped,
        summoning_sickness: SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    }
}

fn sample_redacted_snapshot(phase: Phase, tapped_land: bool) -> RedactedTableSnapshot {
    let land = sample_card_view(
        10,
        "Island",
        0,
        CardKind::Land,
        tapped_land,
        CommanderStatus::Standard,
        vec![Color::Blue],
    );
    let creature = sample_card_view(
        11,
        "Express Trailblazer",
        0,
        CardKind::Creature,
        false,
        CommanderStatus::Commander,
        Vec::new(),
    );
    let seat0 = PublicSeatView {
        player: PlayerId(0),
        display_name: "Seat 0".to_owned(),
        role: SeatRole::Human,
        deck_id: DeckId::AstralExpress,
        life: 40,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 7,
        library_count: 91,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: vec![land],
        command_zone: vec![creature],
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 1,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    };

    RedactedTableSnapshot {
        viewer: PlayerId(0),
        session_phase: SessionPhase::ActiveGame,
        turn_number: 1,
        phase,
        active_player: PlayerId(0),
        priority_player: Some(PlayerId(0)),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 91,
        seats: vec![seat0],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

#[test]
fn screen_state_defaults_to_main_menu() {
    let app = build_headless_ecs_tabletop_app();
    let state = app.world().resource::<State<TabletopScreenState>>();
    assert_eq!(*state.get(), TabletopScreenState::MainMenu);
}

#[test]
fn screen_state_transitions_cover_all_seven_screens() {
    let mut app = build_headless_ecs_tabletop_app();
    for screen in TabletopScreenState::ALL {
        app.world_mut()
            .resource_mut::<NextState<TabletopScreenState>>()
            .set(screen);
        app.update();
        assert_eq!(
            *app.world().resource::<State<TabletopScreenState>>().get(),
            screen
        );
        assert!(!screen.label().is_empty());
    }
    assert!(TabletopScreenState::InMatch.is_active_tabletop());
    assert!(TabletopScreenState::Mulligan.is_active_tabletop());
    assert!(TabletopScreenState::ColorChallenge.is_active_tabletop());
    assert!(!TabletopScreenState::MainMenu.is_active_tabletop());
}

#[test]
fn screen_state_maps_from_session_phase() {
    assert_eq!(
        TabletopScreenState::from(SessionPhase::Mulligan),
        TabletopScreenState::Mulligan
    );
    assert_eq!(
        TabletopScreenState::from(SessionPhase::ActiveGame),
        TabletopScreenState::InMatch
    );
    assert_eq!(
        TabletopScreenState::from(SessionPhase::GameOver {
            winner: Some(PlayerId(0))
        }),
        TabletopScreenState::MatchSummary
    );
}

#[test]
fn turn_step_state_defaults_to_untap() {
    let app = build_headless_ecs_tabletop_app();
    let state = app.world().resource::<State<TurnStepState>>();
    assert_eq!(*state.get(), TurnStepState::Untap);
}

#[test]
fn turn_step_state_advances_through_all_twelve_steps_and_wraps() {
    let mut app = build_headless_ecs_tabletop_app();
    let mut current = TurnStepState::Untap;
    for (idx, expected) in TurnStepState::ALL_IN_ORDER.iter().enumerate() {
        assert_eq!(current, *expected);
        assert_eq!(current.index(), idx);
        app.world_mut()
            .resource_mut::<NextState<TurnStepState>>()
            .set(current);
        app.update();
        assert_eq!(
            *app.world().resource::<State<TurnStepState>>().get(),
            current
        );

        let (next, wrapped) = current.next_step();
        if idx == 11 {
            assert!(wrapped);
            assert_eq!(next, TurnStepState::Untap);
        } else {
            assert!(!wrapped);
            assert_eq!(next, TurnStepState::ALL_IN_ORDER[idx + 1]);
        }
        current = next;
    }
}

#[test]
fn turn_step_state_round_trips_with_rules_phase() {
    assert_eq!(TurnStepState::ALL_IN_ORDER.len(), Phase::ALL_IN_ORDER.len());
    for (step, phase) in TurnStepState::ALL_IN_ORDER
        .iter()
        .zip(Phase::ALL_IN_ORDER.iter())
    {
        assert_eq!(step.to_phase(), *phase);
        assert_eq!(TurnStepState::from(*phase), *step);
        assert_eq!(Phase::from(*step), *phase);
    }
}

#[test]
fn turn_step_priority_matches_cr_untap_and_cleanup_rules() {
    assert!(!TurnStepState::Untap.grants_normal_priority());
    assert!(!TurnStepState::Cleanup.grants_normal_priority());
    for step in TurnStepState::ALL_IN_ORDER {
        if !matches!(step, TurnStepState::Untap | TurnStepState::Cleanup) {
            assert!(
                step.grants_normal_priority(),
                "{step:?} should grant priority"
            );
        }
    }
}

#[test]
fn spawn_card_attaches_identity_avian_collider_and_rigid_body() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(
        &mut app,
        1,
        "Sol Ring",
        0,
        CardZone::Battlefield,
        Vec3::new(0.2, 0.0, 0.1),
    );
    app.update();

    let world = app.world();
    let card = world.get::<CardEntity>(entity).expect("CardEntity present");
    assert_eq!(card.object_id, ObjectId(1));
    assert_eq!(card.oracle_name, "Sol Ring");
    assert_eq!(card.seat, PlayerId(0));
    assert_eq!(card.zone, CardZone::Battlefield);

    let rb = world.get::<RigidBody>(entity).expect("RigidBody present");
    assert_eq!(*rb, RigidBody::Kinematic);

    let collider = world.get::<Collider>(entity).expect("Collider present");
    let expected = Collider::cuboid(CARD_WIDTH, CARD_THICKNESS, CARD_HEIGHT);
    assert_eq!(
        collider.shape_scaled().shape_type(),
        expected.shape_scaled().shape_type()
    );
}

#[test]
fn card_zone_transition_updates_component_and_rules_conversion() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(&mut app, 2, "Command Tower", 1, CardZone::Hand, Vec3::ZERO);

    if let Some(mut card) = app.world_mut().get_mut::<CardEntity>(entity) {
        card.move_to_zone(CardZone::Battlefield);
    }
    app.update();

    let card = app.world().get::<CardEntity>(entity).expect("card exists");
    assert_eq!(card.zone, CardZone::Battlefield);
    assert_eq!(ZoneKind::from(card.zone), ZoneKind::Battlefield);
}

#[test]
fn card_zone_conversion_covers_all_seven_non_ante_zones() {
    let zones = [
        (CardZone::Library, ZoneKind::Library),
        (CardZone::Hand, ZoneKind::Hand),
        (CardZone::Battlefield, ZoneKind::Battlefield),
        (CardZone::Graveyard, ZoneKind::Graveyard),
        (CardZone::Stack, ZoneKind::Stack),
        (CardZone::Exile, ZoneKind::Exile),
        (CardZone::Command, ZoneKind::Command),
    ];
    for (ecs_zone, rules_zone) in zones {
        assert_eq!(ecs_zone.to_zone_kind(), rules_zone);
        assert_eq!(CardZone::from_zone_kind(rules_zone), ecs_zone);
        assert_eq!(CardZone::from(rules_zone), ecs_zone);
        assert!(!ecs_zone.label().is_empty());
    }
}

#[test]
fn tap_state_toggle_updates_transform_rotation_to_minus_ninety_degrees() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(&mut app, 3, "Forest", 0, CardZone::Battlefield, Vec3::ZERO);

    if let Some(mut tap) = app.world_mut().get_mut::<TapState>(entity) {
        tap.toggle();
    }

    for _ in 0..90 {
        app.update();
    }

    let tf = app.world().get::<Transform>(entity).expect("transform");
    let expected = bevy::math::Quat::from_rotation_y(-FRAC_PI_2);
    assert!(
        tf.rotation.angle_between(expected) < 0.01,
        "rotation did not converge to -90deg: angle={}",
        tf.rotation.angle_between(expected)
    );
}

#[test]
fn tap_state_round_trips_with_rules_tap_state() {
    assert_eq!(TapState::from(RulesTapState::Untapped), TapState::Untapped);
    assert_eq!(TapState::from(RulesTapState::Tapped), TapState::Tapped);
    assert_eq!(
        RulesTapState::from(TapState::Untapped),
        RulesTapState::Untapped
    );
    assert_eq!(RulesTapState::from(TapState::Tapped), RulesTapState::Tapped);
}

#[test]
fn physics_hover_lift_converges_above_rest_height() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(
        &mut app,
        4,
        "Arcane Signet",
        0,
        CardZone::Battlefield,
        Vec3::new(0.0, 0.02, 0.0),
    );

    if let Some(mut physics) = app.world_mut().get_mut::<TabletopCardPhysics>(entity) {
        physics.request_lift();
    }
    for _ in 0..120 {
        app.update();
    }

    let tf = app.world().get::<Transform>(entity).expect("transform");
    let expected = 0.02 + DEFAULT_HOVER_LIFT;
    assert!(
        (tf.translation.y - expected).abs() < 1e-3,
        "got {}",
        tf.translation.y
    );
}

#[test]
fn physics_rest_settle_returns_to_rest_height() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(
        &mut app,
        5,
        "Swamp",
        0,
        CardZone::Battlefield,
        Vec3::new(0.0, 0.0, 0.0),
    );

    if let Some(mut physics) = app.world_mut().get_mut::<TabletopCardPhysics>(entity) {
        physics.request_lift();
    }
    for _ in 0..60 {
        app.update();
    }
    if let Some(mut physics) = app.world_mut().get_mut::<TabletopCardPhysics>(entity) {
        physics.request_rest();
    }
    for _ in 0..150 {
        app.update();
    }

    let physics = app
        .world()
        .get::<TabletopCardPhysics>(entity)
        .expect("physics");
    assert!(physics.current_height.abs() < 1e-3);
    assert!(physics.vertical_velocity.abs() < 1e-3);
}

#[test]
fn physics_slam_applies_downward_impulse_without_tunneling_and_settles() {
    let mut physics = TabletopCardPhysics::new(0.0);
    physics.request_lift();
    physics.current_height = 0.02;
    physics.trigger_slam();
    assert!(physics.vertical_velocity < 0.0);

    let mut min_y = f32::INFINITY;
    for _ in 0..180 {
        physics.step(1.0 / 60.0);
        min_y = min_y.min(physics.current_height);
    }

    assert!(min_y >= -0.0101, "card tunneled below floor: min_y={min_y}");
    assert!(physics.current_height.abs() < 1e-3);
}

#[test]
fn physics_ignores_non_finite_and_zero_dt() {
    let mut physics = TabletopCardPhysics::new(0.05);
    physics.request_lift();
    physics.step(0.0);
    physics.step(-1.0);
    physics.step(f32::NAN);
    physics.step(f32::INFINITY);
    assert_eq!(physics.current_height, 0.05);
    assert_eq!(physics.vertical_velocity, 0.0);
}

#[test]
fn observer_card_hovered_updates_state_and_lifts_card() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(&mut app, 6, "Plains", 0, CardZone::Battlefield, Vec3::ZERO);

    app.world_mut().trigger(CardHovered {
        entity,
        hovered: true,
    });
    assert_eq!(
        *app.world().get::<CardHoverState>(entity).expect("hover"),
        CardHoverState::Hovered
    );
    assert!(
        app.world()
            .get::<TabletopCardPhysics>(entity)
            .expect("physics")
            .target_height
            > 0.0
    );

    app.world_mut().trigger(CardHovered {
        entity,
        hovered: false,
    });
    assert_eq!(
        *app.world().get::<CardHoverState>(entity).expect("hover"),
        CardHoverState::Idle
    );
    assert_eq!(
        app.world()
            .get::<TabletopCardPhysics>(entity)
            .expect("physics")
            .target_height,
        0.0
    );
}

#[test]
fn observer_card_clicked_sets_exclusive_focus() {
    let mut app = build_headless_ecs_tabletop_app();
    let first = spawn_test_card(&mut app, 7, "Card A", 0, CardZone::Battlefield, Vec3::ZERO);
    let second = spawn_test_card(
        &mut app,
        8,
        "Card B",
        0,
        CardZone::Battlefield,
        Vec3::new(0.1, 0.0, 0.0),
    );

    app.world_mut().trigger(CardClicked {
        entity: first,
        toggle_tap: false,
    });
    assert_eq!(
        *app.world().get::<CardFocusState>(first).expect("focus"),
        CardFocusState::Focused
    );
    assert_eq!(
        *app.world().get::<CardFocusState>(second).expect("focus"),
        CardFocusState::Unfocused
    );

    app.world_mut().trigger(CardClicked {
        entity: second,
        toggle_tap: false,
    });
    assert_eq!(
        *app.world().get::<CardFocusState>(first).expect("focus"),
        CardFocusState::Unfocused
    );
    assert_eq!(
        *app.world().get::<CardFocusState>(second).expect("focus"),
        CardFocusState::Focused
    );
}

#[test]
fn observer_card_clicked_with_toggle_tap_toggles_and_slams() {
    let mut app = build_headless_ecs_tabletop_app();
    let entity = spawn_test_card(
        &mut app,
        9,
        "Mountain",
        0,
        CardZone::Battlefield,
        Vec3::ZERO,
    );

    app.world_mut().trigger(CardClicked {
        entity,
        toggle_tap: true,
    });
    assert_eq!(
        *app.world().get::<TapState>(entity).expect("tap"),
        TapState::Tapped
    );
    assert!(
        app.world()
            .get::<TabletopCardPhysics>(entity)
            .expect("physics")
            .vertical_velocity
            < 0.0
    );
}

#[test]
fn observer_card_drag_started_attaches_targeting_source_and_arc() {
    let mut app = build_headless_ecs_tabletop_app();
    let source = spawn_test_card(
        &mut app,
        12,
        "Lightning Bolt",
        0,
        CardZone::Hand,
        Vec3::new(0.0, 0.0, 0.3),
    );

    app.world_mut().trigger(CardDragStarted {
        entity: source,
        origin: Vec3::new(0.0, 0.0, 0.3),
    });
    app.update();

    assert_eq!(
        *app.world().get::<CardHoverState>(source).expect("hover"),
        CardHoverState::Dragged
    );
    assert!(app.world().get::<TargetingSource>(source).is_some());

    let mut q = app.world_mut().query::<&TargetingArcEntity>();
    let arcs: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(arcs.len(), 1);
    assert_eq!(arcs[0].source, source);
}

#[test]
fn observer_card_dropped_on_legal_target_updates_targeting_source_and_arc() {
    let mut app = build_headless_ecs_tabletop_app();
    let source = spawn_test_card(
        &mut app,
        13,
        "Path to Exile",
        0,
        CardZone::Hand,
        Vec3::new(0.0, 0.0, 0.25),
    );
    let target = spawn_test_card(
        &mut app,
        14,
        "Target Creature",
        1,
        CardZone::Battlefield,
        Vec3::new(0.3, 0.0, -0.2),
    );
    app.world_mut().entity_mut(target).insert(TargetableTag);

    app.world_mut().trigger(CardDragStarted {
        entity: source,
        origin: Vec3::new(0.0, 0.0, 0.25),
    });
    app.world_mut().trigger(CardDroppedOnTarget {
        entity: source,
        target,
        drop_position: Vec3::new(0.3, 0.0, -0.2),
    });
    app.update();

    assert_eq!(
        *app.world().get::<CardHoverState>(source).expect("hover"),
        CardHoverState::Idle
    );
    let src = app
        .world()
        .get::<TargetingSource>(source)
        .expect("targeting source");
    assert_eq!(src.target_entity, Some(target));

    let samples = app.world().resource::<TargetingArcSamples>();
    let arc_data = samples.arcs.get(&source).expect("sampled arc");
    assert_eq!(arc_data.target_entity, Some(target));
    assert_eq!(arc_data.points.len(), DEFAULT_ARC_SAMPLES);

    let log = app.world().resource::<TabletopInteractionLog>();
    assert_eq!(
        log.records().back().map(|r| r.kind),
        Some(InteractionRecordKind::DroppedAccepted)
    );
}

#[test]
fn observer_card_dropped_on_illegal_target_is_rejected() {
    let mut app = build_headless_ecs_tabletop_app();
    let source = spawn_test_card(&mut app, 15, "Disenchant", 0, CardZone::Hand, Vec3::ZERO);
    let illegal = spawn_test_card(
        &mut app,
        16,
        "Shroud Relic",
        1,
        CardZone::Battlefield,
        Vec3::new(0.2, 0.0, -0.2),
    );

    app.world_mut().trigger(CardDragStarted {
        entity: source,
        origin: Vec3::ZERO,
    });
    app.world_mut().trigger(CardDroppedOnTarget {
        entity: source,
        target: illegal,
        drop_position: Vec3::new(0.2, 0.0, -0.2),
    });
    app.update();

    let src = app
        .world()
        .get::<TargetingSource>(source)
        .expect("targeting source");
    assert_eq!(src.target_entity, None);

    let log = app.world().resource::<TabletopInteractionLog>();
    assert_eq!(
        log.records().back().map(|r| r.kind),
        Some(InteractionRecordKind::DroppedRejected)
    );
}

#[test]
fn bevy_picking_pointer_over_and_out_bridge_to_card_hovered() {
    let mut app = build_headless_ecs_tabletop_app();
    let cam = app.world_mut().spawn_empty().id();
    let card = spawn_test_card(&mut app, 17, "Opt", 0, CardZone::Hand, Vec3::ZERO);

    app.world_mut().trigger(PointerOver {
        entity: card,
        pointer: test_pointer(Vec2::new(100.0, 200.0)),
        hit: test_hit(cam, Vec3::ZERO),
    });
    app.update();
    assert_eq!(
        *app.world().get::<CardHoverState>(card).expect("hover"),
        CardHoverState::Hovered
    );

    app.world_mut().trigger(PointerOut {
        entity: card,
        pointer: test_pointer(Vec2::new(100.0, 200.0)),
        hit: test_hit(cam, Vec3::ZERO),
    });
    app.update();
    assert_eq!(
        *app.world().get::<CardHoverState>(card).expect("hover"),
        CardHoverState::Idle
    );
}

#[test]
fn bevy_picking_pointer_click_bridges_to_card_clicked() {
    let mut app = build_headless_ecs_tabletop_app();
    let cam = app.world_mut().spawn_empty().id();
    let card = spawn_test_card(&mut app, 18, "Brainstorm", 0, CardZone::Hand, Vec3::ZERO);

    app.world_mut().trigger(PointerClick {
        entity: card,
        pointer: test_pointer(Vec2::new(64.0, 64.0)),
        button: PointerButton::Primary,
        hit: test_hit(cam, Vec3::ZERO),
        duration: Duration::from_millis(80),
        count: 1,
    });
    app.update();
    assert_eq!(
        *app.world().get::<CardFocusState>(card).expect("focus"),
        CardFocusState::Focused
    );
}

#[test]
fn bevy_picking_pointer_drag_start_and_drop_bridge_to_targeting_arc() {
    let mut app = build_headless_ecs_tabletop_app();
    let cam = app.world_mut().spawn_empty().id();
    let source = spawn_test_card(&mut app, 19, "Swords", 0, CardZone::Hand, Vec3::ZERO);
    let target = spawn_test_card(
        &mut app,
        20,
        "Golem",
        1,
        CardZone::Battlefield,
        Vec3::new(0.4, 0.0, -0.3),
    );
    app.world_mut().entity_mut(target).insert(TargetableTag);

    app.world_mut().trigger(PointerDragStart {
        entity: source,
        pointer: test_pointer(Vec2::new(10.0, 10.0)),
        button: PointerButton::Primary,
        hit: test_hit(cam, Vec3::ZERO),
    });
    app.world_mut().trigger(PointerDragDrop {
        entity: target,
        pointer: test_pointer(Vec2::new(50.0, 50.0)),
        button: PointerButton::Primary,
        dropped: source,
        hit: test_hit(cam, Vec3::new(0.4, 0.0, -0.3)),
    });
    app.update();

    let src = app
        .world()
        .get::<TargetingSource>(source)
        .expect("targeting source");
    assert_eq!(src.target_entity, Some(target));
}

#[test]
fn cubic_bezier_arc_endpoints_and_apex_match_geometry() {
    let start = Vec3::new(-0.5, 0.0, 0.3);
    let end = Vec3::new(0.5, 0.0, -0.3);
    let points = sample_cubic_bezier_arc(start, end, DEFAULT_ARC_APEX, 25);

    assert_eq!(points.len(), 25);
    assert_eq!(points[0], start);
    assert_eq!(points[24], end);
    let mid = points[12];
    assert!(
        (mid.y - DEFAULT_ARC_APEX).abs() < 1e-3,
        "midpoint apex expected {DEFAULT_ARC_APEX}, got {}",
        mid.y
    );

    let ctrl = arc_control_points(start, end, DEFAULT_ARC_APEX);
    assert_eq!(ctrl[0], start);
    assert_eq!(ctrl[3], end);
}

#[test]
fn cubic_bezier_arc_handles_zero_one_and_non_finite_inputs() {
    let start = Vec3::new(0.0, 0.0, 0.0);
    let end = Vec3::new(1.0, 0.0, 0.0);
    assert!(sample_cubic_bezier_arc(start, end, 0.2, 0).is_empty());
    assert_eq!(sample_cubic_bezier_arc(start, end, 0.2, 1), vec![start]);

    let safe = sample_cubic_bezier_arc(
        Vec3::new(f32::NAN, 0.0, 0.0),
        Vec3::new(1.0, f32::INFINITY, 0.0),
        f32::NAN,
        8,
    );
    assert_eq!(safe.len(), 8);
    assert!(safe.iter().all(|p| p.is_finite()));
}

#[test]
fn sync_targeting_arcs_deduplicates_duplicate_source_arcs() {
    let mut app = build_headless_ecs_tabletop_app();
    let source = spawn_test_card(&mut app, 21, "Shock", 0, CardZone::Hand, Vec3::ZERO);
    let target = spawn_test_card(
        &mut app,
        22,
        "Bear",
        1,
        CardZone::Battlefield,
        Vec3::new(0.5, 0.0, 0.0),
    );

    app.world_mut().spawn(TargetingArcEntity::new(
        source,
        Some(target),
        Vec3::ZERO,
        Vec3::new(0.5, 0.0, 0.0),
        DEFAULT_ARC_APEX,
        12,
    ));
    app.world_mut().spawn(TargetingArcEntity::new(
        source,
        Some(target),
        Vec3::ZERO,
        Vec3::new(0.5, 0.0, 0.0),
        DEFAULT_ARC_APEX,
        12,
    ));

    app.update();

    let mut q = app.world_mut().query::<&TargetingArcEntity>();
    assert_eq!(q.iter(app.world()).count(), 1);
    assert_eq!(app.world().resource::<TargetingArcSamples>().arcs.len(), 1);
}

#[test]
fn a11y_node_sync_populates_label_role_tap_focus_and_tags() {
    let mut app = build_headless_ecs_tabletop_app();
    let card = spawn_test_card(
        &mut app,
        23,
        "Atraxa, Praetors' Voice",
        2,
        CardZone::Battlefield,
        Vec3::ZERO,
    );
    app.world_mut()
        .entity_mut(card)
        .insert((CommanderTag, ManaSourceTag, TargetableTag));

    app.world_mut().trigger(CardClicked {
        entity: card,
        toggle_tap: true,
    });
    app.world_mut().trigger(CardHovered {
        entity: card,
        hovered: true,
    });
    app.update();

    let a11y = app
        .world()
        .get::<AccessibilityNode>(card)
        .expect("AccessibilityNode");
    assert_eq!(a11y.0.role(), Role::Button);
    let label = a11y.0.label().expect("label");
    assert!(label.contains("Atraxa, Praetors' Voice"));
    assert!(label.contains("battlefield"));
    assert!(label.contains("seat 2"));
    assert!(label.contains("commander"));
    assert_eq!(a11y.0.toggled(), Some(Toggled::True));
    assert_eq!(a11y.0.is_selected(), Some(true));
    let state_desc = a11y.0.state_description().expect("state description");
    assert!(state_desc.contains("tapped"));
    assert!(state_desc.contains("hovered"));
    assert!(state_desc.contains("focused"));
    let desc = a11y.0.description().expect("description");
    assert!(desc.contains("mana source"));
    assert!(desc.contains("legal target"));
}

#[test]
fn ingest_redacted_snapshot_and_ecs_digest_are_deterministic() {
    let snap = sample_redacted_snapshot(Phase::PrecombatMain, true);

    let mut app_a = build_headless_ecs_tabletop_app();
    let mut app_b = build_headless_ecs_tabletop_app();

    // Ensure both apps share identical fixed timestep.
    app_a.world_mut().resource_mut::<TabletopTimeStep>().dt_secs = 1.0 / 60.0;
    app_b.world_mut().resource_mut::<TabletopTimeStep>().dt_secs = 1.0 / 60.0;

    ingest_redacted_snapshot(app_a.world_mut(), &snap);
    ingest_redacted_snapshot(app_b.world_mut(), &snap);
    app_a.update();
    app_b.update();

    // Re-ingest same snapshot to confirm zero duplicate entities.
    ingest_redacted_snapshot(app_a.world_mut(), &snap);
    app_a.update();

    assert_eq!(
        app_a
            .world()
            .resource::<CardEntityIndex>()
            .by_object_id
            .len(),
        2
    );
    assert_eq!(
        *app_a.world().resource::<State<TabletopScreenState>>().get(),
        TabletopScreenState::InMatch
    );
    assert_eq!(
        *app_a.world().resource::<State<TurnStepState>>().get(),
        TurnStepState::PrecombatMain
    );

    let digest_a = ecs_snapshot_digest(app_a.world_mut());
    let digest_b = ecs_snapshot_digest(app_b.world_mut());
    assert_eq!(digest_a, digest_b);

    let exported = export_ecs_snapshot(app_a.world_mut());
    assert_eq!(exported.cards.len(), 2);
    assert_eq!(exported.cards[0].oracle_name, "Island");
    assert_eq!(exported.cards[0].tap_state, TapState::Tapped);
    assert!(exported.cards[0].is_mana_source);
    assert_eq!(exported.cards[1].oracle_name, "Express Trailblazer");
    assert!(exported.cards[1].is_commander);
}
