//! Bevy 0.20.1 ECS Tabletop Entity Pool & Batch-Sync QA (G140.44).
//!
//! Verifies:
//! - Bounded entity-pool clamping, saturation exhaustion, underflow rejection, and
//!   multi-cycle occupancy conservation.
//! - Multi-tick dirty-entity batch-sync draining with exact `synced + deferred == dirty_total`
//!   conservation, cap clamping (`1..=MAX_SYNC_BATCH`), `u32::MAX` safety, and mismatch errors.
//! - Headless Bevy `0.20.1` snapshot ingest across a 4-seat `RedactedTableSnapshot`:
//!   exact `CardEntityIndex` tracking, in-place entity reuse on update, clean despawn on
//!   card removal, and deterministic `ecs_snapshot_digest` across independent apps.
//! - Bezier targeting arc endpoint/finiteness invariants and safe physics stepping.

use std::collections::{BTreeMap, BTreeSet};

use bevy::math::Vec3;
use bevy::state::state::State;
use ef_bevy_ecs_tabletop::{
    CardEntityIndex, DEFAULT_ARC_APEX, DEFAULT_ARC_SAMPLES, DEFAULT_SYNC_BATCH,
    DEFAULT_TABLETOP_ENTITY_CAP, MAX_SYNC_BATCH, MAX_TABLETOP_ENTITY_CAP, MIN_SYNC_BATCH,
    MIN_TABLETOP_ENTITY_CAP, TabletopEntityPoolState, TabletopPoolBoundsError, TabletopScreenState,
    TabletopTimeStep, TapState, TurnStepState, arc_control_points, build_headless_ecs_tabletop_app,
    clamp_entity_pool_cap_pure, clamp_sync_batch_pure, ecs_snapshot_digest, export_ecs_snapshot,
    ingest_redacted_snapshot, plan_batch_sync_pure, sample_cubic_bezier_arc,
    validate_sync_accounting_pure,
};
use ef_commander_live_session::{
    CardView, CombatView, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole, SessionPhase,
};
use ef_mtg_rules::{
    CardDefId, CardKind, Color, CommanderStatus, ManaCost, ManaPool, ObjectId, Phase, PlayerId,
    PlayerStatus, SummoningSickness, TargetRequirement,
};

fn card_view(
    object_id: u64,
    name: &str,
    owner: u32,
    kind: CardKind,
    tapped: bool,
    commander_status: CommanderStatus,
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
            Some((2, 2))
        } else {
            None
        },
        keywords: BTreeSet::new(),
        commander_status,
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

fn four_seat_snapshot(
    turn_number: u32,
    tapped_land: bool,
    include_extra_token: bool,
) -> RedactedTableSnapshot {
    let mut seats = Vec::with_capacity(4);
    for seat_idx in 0..4_u32 {
        let base_id = u64::from(seat_idx + 1) * 100;
        let mut battlefield = vec![card_view(
            base_id + 1,
            "Command Tower",
            seat_idx,
            CardKind::Land,
            seat_idx == 0 && tapped_land,
            CommanderStatus::Standard,
            vec![Color::Blue, Color::Red],
        )];
        if include_extra_token && seat_idx == 0 {
            battlefield.push(card_view(
                base_id + 2,
                "Treasure Token",
                seat_idx,
                CardKind::Artifact,
                false,
                CommanderStatus::Standard,
                vec![Color::White],
            ));
        }
        let commander = card_view(
            base_id,
            &format!("Commander Seat {seat_idx}"),
            seat_idx,
            CardKind::Creature,
            false,
            CommanderStatus::Commander,
            Vec::new(),
        );
        seats.push(PublicSeatView {
            player: PlayerId(seat_idx),
            display_name: format!("Seat {seat_idx}"),
            role: SeatRole::Human,
            deck_id: DeckId::AstralExpress,
            life: 40,
            poison_counters: 0,
            status: PlayerStatus::Active,
            hand_count: 7,
            library_count: 90,
            graveyard_count: 0,
            graveyard: Vec::new(),
            battlefield,
            command_zone: vec![commander],
            commander_tax: BTreeMap::new(),
            mana_pool: ManaPool::default(),
            land_drops_used: 0,
            max_land_drops: 1,
            mulligans_taken: 0,
            has_kept_hand: true,
            awaiting_bottom_count: 0,
        });
    }

    let viewer_hand = vec![card_view(
        901,
        "Counterspell",
        0,
        CardKind::Instant,
        false,
        CommanderStatus::Standard,
        Vec::new(),
    )];

    RedactedTableSnapshot {
        viewer: PlayerId(0),
        session_phase: SessionPhase::ActiveGame,
        turn_number,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(0),
        priority_player: Some(PlayerId(0)),
        winner: None,
        viewer_hand,
        viewer_library_count: 90,
        seats,
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: u64::from(turn_number),
    }
}

#[test]
fn entity_pool_clamping_saturation_and_underflow_guards() {
    let raw_caps = [
        0_u32,
        MIN_TABLETOP_ENTITY_CAP,
        DEFAULT_TABLETOP_ENTITY_CAP,
        MAX_TABLETOP_ENTITY_CAP,
        u32::MAX,
    ];
    let mut prev = 0_u32;
    for raw in raw_caps {
        let clamped = clamp_entity_pool_cap_pure(raw);
        assert!((MIN_TABLETOP_ENTITY_CAP..=MAX_TABLETOP_ENTITY_CAP).contains(&clamped));
        assert!(clamped >= prev, "pool cap clamping must be monotonic");
        prev = clamped;
    }

    let mut pool = TabletopEntityPoolState::new(8);
    assert_eq!(pool.max_entities, 8);
    assert_eq!(pool.active, 0);
    assert_eq!(
        pool.despawn_one_checked(),
        Err(TabletopPoolBoundsError::EntityPoolUnderflow)
    );

    for cycle in 0..3_u32 {
        for expected in 1..=8_u32 {
            pool = pool
                .spawn_one_checked()
                .unwrap_or_else(|e| panic!("cycle {cycle} spawn {expected} failed: {e:?}"));
            assert_eq!(pool.active, expected);
        }
        assert_eq!(
            pool.spawn_one_checked(),
            Err(TabletopPoolBoundsError::EntityPoolExhausted {
                active: 8,
                max_entities: 8,
            })
        );
        for expected in (0..8_u32).rev() {
            pool = pool
                .despawn_one_checked()
                .unwrap_or_else(|e| panic!("cycle {cycle} despawn {expected} failed: {e:?}"));
            assert_eq!(pool.active, expected);
        }
        assert_eq!(
            pool.despawn_one_checked(),
            Err(TabletopPoolBoundsError::EntityPoolUnderflow)
        );
    }
}

#[test]
fn batch_sync_multi_tick_drain_and_accounting_conservation() {
    assert_eq!(clamp_sync_batch_pure(0), MIN_SYNC_BATCH);
    assert_eq!(
        clamp_sync_batch_pure(DEFAULT_SYNC_BATCH),
        DEFAULT_SYNC_BATCH
    );
    assert_eq!(clamp_sync_batch_pure(u32::MAX), MAX_SYNC_BATCH);

    // Multi-tick drain of 1_000 dirty entities under DEFAULT_SYNC_BATCH (128).
    let mut remaining = 1_000_u32;
    let mut total_synced = 0_u32;
    let mut ticks = 0_u32;
    while remaining > 0 {
        let plan = plan_batch_sync_pure(remaining, DEFAULT_SYNC_BATCH);
        assert!(plan.is_conserved());
        assert!(plan.synced <= plan.batch_cap);
        assert_eq!(
            validate_sync_accounting_pure(plan.dirty_total, plan.synced, plan.deferred),
            Ok(remaining)
        );
        total_synced += plan.synced;
        remaining = plan.deferred;
        ticks += 1;
    }
    assert_eq!(total_synced, 1_000);
    assert_eq!(ticks, 8);

    // Boundary cases: empty queue, u32::MAX queue, zero/max batch caps.
    for (dirty, raw_cap) in [
        (0_u32, 0_u32),
        (0, u32::MAX),
        (u32::MAX, 0),
        (u32::MAX, MAX_SYNC_BATCH),
        (u32::MAX, u32::MAX),
    ] {
        let plan = plan_batch_sync_pure(dirty, raw_cap);
        assert!(plan.is_conserved());
        assert!(plan.synced <= MAX_SYNC_BATCH);
        assert_eq!(
            validate_sync_accounting_pure(plan.dirty_total, plan.synced, plan.deferred),
            Ok(dirty)
        );
    }

    assert_eq!(
        validate_sync_accounting_pure(500, 300, 199),
        Err(TabletopPoolBoundsError::SyncAccountingMismatch {
            sum: 499,
            dirty_total: 500,
        })
    );
}

#[test]
fn headless_ecs_snapshot_ingest_update_despawn_and_digest_determinism() {
    let mut app_a = build_headless_ecs_tabletop_app();
    let mut app_b = build_headless_ecs_tabletop_app();

    let snap_v1 = four_seat_snapshot(1, false, true);
    ingest_redacted_snapshot(app_a.world_mut(), &snap_v1);
    ingest_redacted_snapshot(app_b.world_mut(), &snap_v1);
    app_a.update();
    app_b.update();

    // Only public zones are ingested: 4 commanders + 4 Command Towers + 1 Treasure Token = 9.
    // Hidden viewer_hand card (ObjectId 901) must never leak into the shared ECS world.
    let index_a = app_a.world().resource::<CardEntityIndex>().clone();
    assert_eq!(index_a.by_object_id.len(), 9);
    assert!(
        !index_a.by_object_id.contains_key(&ObjectId(901)),
        "hidden viewer_hand card must not be ingested into public ECS index"
    );
    let land_entity_before = index_a.by_object_id[&ObjectId(101)];
    let token_id = ObjectId(102);
    assert!(index_a.by_object_id.contains_key(&token_id));

    let digest_a = ecs_snapshot_digest(app_a.world_mut());
    let digest_b = ecs_snapshot_digest(app_b.world_mut());
    let ecs_a = export_ecs_snapshot(app_a.world_mut());
    let ecs_b = export_ecs_snapshot(app_b.world_mut());
    assert_eq!(ecs_a.cards.len(), 9);
    assert_eq!(ecs_a, ecs_b);
    assert_eq!(digest_a, digest_b);

    // Re-ingest updated snapshot: land tapped, token removed.
    let snap_v2 = four_seat_snapshot(2, true, false);
    ingest_redacted_snapshot(app_a.world_mut(), &snap_v2);
    app_a.update();

    let index_after = app_a.world().resource::<CardEntityIndex>().clone();
    assert_eq!(index_after.by_object_id.len(), 8);
    assert_eq!(
        index_after.by_object_id[&ObjectId(101)],
        land_entity_before,
        "existing card entity must be reused in place"
    );
    assert!(
        !index_after.by_object_id.contains_key(&token_id),
        "removed card entity must be despawned from index"
    );
    assert_eq!(
        app_a.world().get::<TapState>(land_entity_before),
        Some(&TapState::Tapped)
    );

    let digest_v2 = ecs_snapshot_digest(app_a.world_mut());
    assert_ne!(digest_v2, digest_a);
}

#[test]
fn headless_ecs_states_arc_endpoints_and_physics_dt_safety() {
    let mut app = build_headless_ecs_tabletop_app();
    assert_eq!(
        *app.world().resource::<State<TabletopScreenState>>().get(),
        TabletopScreenState::default()
    );
    assert_eq!(
        *app.world().resource::<State<TurnStepState>>().get(),
        TurnStepState::default()
    );

    let start = Vec3::new(-1.0, 0.05, 0.5);
    let end = Vec3::new(1.5, 0.05, -0.8);
    let control = arc_control_points(start, end, DEFAULT_ARC_APEX);
    assert_eq!(control[0], start);
    assert_eq!(control[3], end);
    let samples = sample_cubic_bezier_arc(start, end, DEFAULT_ARC_APEX, DEFAULT_ARC_SAMPLES);
    assert_eq!(samples.len(), DEFAULT_ARC_SAMPLES);
    assert!((samples[0] - start).length() < 1e-4);
    assert!((samples[samples.len() - 1] - end).length() < 1e-4);
    for pt in &samples {
        assert!(pt.is_finite());
    }

    // Physics stepping stays finite across degenerate dt values (0.0, NaN, large spike).
    ingest_redacted_snapshot(app.world_mut(), &four_seat_snapshot(1, true, false));
    for dt in [0.0_f32, f32::NAN, -1.0, 10.0, 1.0 / 60.0] {
        app.world_mut().resource_mut::<TabletopTimeStep>().dt_secs = dt;
        app.update();
    }
    let snap = export_ecs_snapshot(app.world_mut());
    assert_eq!(snap.cards.len(), 8);
}
