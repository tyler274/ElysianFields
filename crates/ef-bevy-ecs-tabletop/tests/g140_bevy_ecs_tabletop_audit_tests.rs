#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-bevy-ecs-tabletop`.
//!
//! Covers:
//! - `sample_cubic_bezier_arc` caps `samples` at `MAX_ARC_SAMPLES` and guards extreme coords.
//! - `TabletopCardPhysics::step` sanitizes non-finite state and stiffness overflow.
//! - `ingest_redacted_snapshot` deduplicates duplicate `ObjectId`s within the same snapshot.
//! - `export_ecs_snapshot` sanitizes corrupted non-finite physics height to `0`.
//! - `TabletopInteractionLog::push` enforces `MAX_INTERACTION_LOG_LEN`.

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::entity::Entity;
use bevy::math::Vec3;
use ef_bevy_ecs_tabletop::events::{
    InteractionRecord, InteractionRecordKind, MAX_INTERACTION_LOG_LEN,
};
use ef_bevy_ecs_tabletop::{
    CardEntity, CardEntityIndex, CardZone, MAX_ARC_SAMPLES, TabletopCardPhysics,
    TabletopInteractionLog, arc_control_points, build_headless_ecs_tabletop_app,
    export_ecs_snapshot, ingest_redacted_snapshot, sample_cubic_bezier_arc,
};
use ef_commander_live_session::{
    CardView, CombatView, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole, SessionPhase,
};
use ef_mtg_rules::{
    CardDefId, CardKind, CommanderStatus, ManaCost, ManaPool, ObjectId, Phase, PlayerId,
    PlayerStatus, SummoningSickness, TargetRequirement,
};

fn make_card(id: u64, name: &str) -> CardView {
    CardView {
        object_id: ObjectId(id),
        card_def_id: CardDefId(id.to_string()),
        name: name.to_owned(),
        kind: CardKind::Creature,
        timing: ef_mtg_rules::SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some((2, 2)),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        owner: PlayerId(0),
        controller: PlayerId(0),
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    }
}

#[test]
fn bezier_arc_caps_samples_and_sanitizes_extreme_coords() {
    let pts = sample_cubic_bezier_arc(Vec3::ZERO, Vec3::X, 0.25, usize::MAX);
    assert_eq!(pts.len(), MAX_ARC_SAMPLES);
    assert!(pts.iter().all(|p| p.is_finite()));

    let ctrl = arc_control_points(Vec3::splat(f32::MAX), Vec3::splat(f32::MAX), f32::MAX);
    assert!(ctrl.iter().all(|p| p.is_finite()));

    let extreme_pts = sample_cubic_bezier_arc(
        Vec3::splat(f32::MAX),
        Vec3::splat(f32::MIN),
        f32::INFINITY,
        12,
    );
    assert_eq!(extreme_pts.len(), 12);
    assert!(extreme_pts.iter().all(|p| p.is_finite()));
}

#[test]
fn physics_step_sanitizes_non_finite_state_and_stiffness_overflow() {
    let mut p = TabletopCardPhysics {
        rest_height: f32::NAN,
        hover_lift: f32::INFINITY,
        current_height: f32::NEG_INFINITY,
        target_height: f32::NAN,
        vertical_velocity: f32::INFINITY,
        spring_stiffness: f32::MAX,
        spring_damping: -5.0,
        ..TabletopCardPhysics::default()
    };
    p.step(1.0 / 60.0);
    assert!(p.rest_height.is_finite());
    assert!(p.hover_lift.is_finite());
    assert!(p.target_height.is_finite());
    assert!(p.current_height.is_finite());
    assert!(p.vertical_velocity.is_finite());
    assert!(p.spring_stiffness.is_finite() && p.spring_stiffness >= 0.0);
    assert!(p.spring_damping.is_finite() && p.spring_damping >= 0.0);

    // Overflow during Euler update falls back cleanly instead of poisoning with NaN/Inf.
    let mut overflow = TabletopCardPhysics::new(0.0);
    overflow.current_height = 1.0e20;
    overflow.spring_stiffness = 1.0e25;
    overflow.step(0.05);
    assert!(overflow.current_height.is_finite());
    assert!(overflow.vertical_velocity.is_finite());
    assert_eq!(overflow.current_height, overflow.target_height);
    assert_eq!(overflow.vertical_velocity, 0.0);
}

#[test]
fn ingest_deduplicates_object_ids_and_export_sanitizes_non_finite_height() {
    let mut app = build_headless_ecs_tabletop_app();
    let seat = PublicSeatView {
        player: PlayerId(0),
        display_name: "Seat 0".to_owned(),
        role: SeatRole::Human,
        deck_id: DeckId::AstralExpress,
        life: 40,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 0,
        library_count: 0,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: vec![make_card(42, "First Copy")],
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    };

    let snapshot = RedactedTableSnapshot {
        viewer: PlayerId(0),
        session_phase: SessionPhase::ActiveGame,
        turn_number: 1,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(0),
        priority_player: Some(PlayerId(0)),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 0,
        seats: vec![seat],
        stack_top_to_bottom: Vec::new(),
        // Duplicate ObjectId(42) in exile_zone must update canonical entity, not spawn a second one.
        exile_zone: vec![make_card(42, "Updated Copy")],
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 1,
    };

    ingest_redacted_snapshot(app.world_mut(), &snapshot);

    let mut q = app.world_mut().query::<(Entity, &CardEntity)>();
    let entities: Vec<(Entity, ObjectId, String, CardZone)> = q
        .iter(app.world())
        .map(|(e, c)| (e, c.object_id, c.oracle_name.clone(), c.zone))
        .collect();
    assert_eq!(entities.len(), 1);
    assert_eq!(entities[0].1, ObjectId(42));
    assert_eq!(entities[0].2, "Updated Copy");
    assert_eq!(entities[0].3, CardZone::Exile);

    let index = app.world().resource::<CardEntityIndex>();
    assert_eq!(index.by_object_id.len(), 1);
    assert_eq!(index.by_object_id.get(&ObjectId(42)), Some(&entities[0].0));

    // Corrupt physics height to NaN and verify export emits 0 cleanly.
    if let Some(mut phys) = app
        .world_mut()
        .get_mut::<TabletopCardPhysics>(entities[0].0)
    {
        phys.current_height = f32::NAN;
    }
    let exported = export_ecs_snapshot(app.world_mut());
    assert_eq!(exported.cards[0].height_tenths_mm, 0);
}

#[test]
fn interaction_log_caps_records() {
    let mut log = TabletopInteractionLog::default();
    let entity = Entity::from_raw_u32(1).expect("valid entity");
    for _ in 0..(MAX_INTERACTION_LOG_LEN + 25) {
        log.push(InteractionRecord {
            kind: InteractionRecordKind::Hovered,
            source: entity,
            target: None,
        });
    }
    assert_eq!(log.records().len(), MAX_INTERACTION_LOG_LEN);
}
