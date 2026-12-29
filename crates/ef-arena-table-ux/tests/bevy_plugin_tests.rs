#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::camera::NormalizedRenderTarget;
use bevy::gizmos::config::GizmoConfigStore;
use bevy::picking::backend::HitData;
use bevy::picking::events::{Pointer, PointerClick, PointerOut, PointerOver};
use bevy::picking::pointer::{Location, PointerButton, PointerId};
use ef_arena_table_ux::bevy_plugin::{
    ArenaTableUxBevyPlugin, SetArrowFilterModeEvent, SetTableLayoutFrameEvent, TableClusterEntity,
    TableUxState, ToggleTableClarityEvent, arrow_kind_color,
};
use ef_arena_table_ux::{
    ArenaTableLayoutFrame, ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget,
    DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, FullControlMode, PermanentVisualSnapshot,
    SeatSnapshotInput, TableArrow, TacticalClarityMode, build_arrow_set, build_battlefield_layout,
    build_hand_fan, build_phase_strip, build_stack_overlay, cluster_permanents,
};
use ef_mtg_rules::{CardDefId, ObjectId, Phase, PlayerId, SummoningSickness, TapState};

fn sample_frame() -> ArenaTableLayoutFrame {
    let budget = Board3dBudget::default();
    let perms = vec![
        PermanentVisualSnapshot {
            object_id: ObjectId(101),
            owner: PlayerId(0),
            controller: PlayerId(0),
            card_def_id: CardDefId::new("card_knight"),
            name: "Astral Knight".to_owned(),
            is_token: true,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(2),
            base_toughness: Some(2),
            effective_power: Some(2),
            effective_toughness: Some(2),
            marked_damage: 0,
            counters: Default::default(),
            keywords: Default::default(),
            attachment_signature: vec![],
            combat_role: Default::default(),
            path_aura_id: None,
        },
        PermanentVisualSnapshot {
            object_id: ObjectId(202),
            owner: PlayerId(1),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("card_cmdr"),
            name: "Bronya".to_owned(),
            is_token: false,
            is_commander: true,
            is_mythic: true,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(3),
            base_toughness: Some(4),
            effective_power: Some(3),
            effective_toughness: Some(4),
            marked_damage: 0,
            counters: Default::default(),
            keywords: Default::default(),
            attachment_signature: vec![],
            combat_role: Default::default(),
            path_aura_id: None,
        },
    ];
    let clusters = cluster_permanents(&perms, &budget, TacticalClarityMode::Cinematic3d);
    let arrows = vec![TableArrow {
        arrow_id: 1,
        kind: ArrowKind::AttackRed,
        source_cluster_id: None,
        source_object_id: ObjectId(101),
        target_player_id: Some(PlayerId(1)),
        target_object_id: Some(ObjectId(202)),
        count: 1,
        total_damage: 2,
        is_lethal: false,
        label: "1x -> Bronya".to_owned(),
        is_highlighted: false,
    }];
    let arrow_set = build_arrow_set(
        &arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    let seats = vec![
        SeatSnapshotInput {
            player_id: PlayerId(0),
            display_name: "P0".to_owned(),
            life: 40,
            commander_damage_received: Default::default(),
            hand_count: 7,
            library_count: 90,
            graveyard_count: 0,
            mana_pool: Default::default(),
            static_badges: vec![],
            seat_color_hex: "#4FA3FF".to_owned(),
            is_active_turn: true,
            has_priority: true,
        },
        SeatSnapshotInput {
            player_id: PlayerId(1),
            display_name: "P1".to_owned(),
            life: 40,
            commander_damage_received: Default::default(),
            hand_count: 7,
            library_count: 90,
            graveyard_count: 0,
            mana_pool: Default::default(),
            static_badges: vec![],
            seat_color_hex: "#FF6B6B".to_owned(),
            is_active_turn: false,
            has_priority: false,
        },
    ];
    let battlefield =
        build_battlefield_layout(PlayerId(0), &seats, &clusters, CameraFocusTarget::Overview);
    let hand_fan = build_hand_fan(&[]);
    let phase_strip = build_phase_strip(
        Phase::PrecombatMain,
        PlayerId(0),
        &[],
        FullControlMode::Off,
        vec![],
        vec![],
    );
    let stack_overlay = build_stack_overlay(&[]);

    ArenaTableLayoutFrame {
        clarity_mode: TacticalClarityMode::Cinematic3d,
        budget,
        clusters,
        stack_overlay,
        battlefield,
        hand_fan,
        peripheral_dock: Default::default(),
        phase_strip,
        arrows: arrow_set,
        hover_inspector: None,
        active_sfx_cues: vec![],
    }
}

#[test]
fn table_ux_plugin_syncs_clusters_handles_picking_and_gizmo_filter() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ArenaTableUxBevyPlugin));
    app.update();

    let _ = arrow_kind_color(ArrowKind::AttackRed);
    let _ = arrow_kind_color(ArrowKind::BlockCyan);
    let _ = arrow_kind_color(ArrowKind::SpellTargetGold);
    let _ = arrow_kind_color(ArrowKind::TriggerLinkPurple);
    let _ = GizmoConfigStore::default();

    app.world_mut().write_message(SetTableLayoutFrameEvent {
        frame: sample_frame(),
    });
    app.update();

    let entities: Vec<(bevy::ecs::entity::Entity, u64)> = app
        .world_mut()
        .query::<(bevy::ecs::entity::Entity, &TableClusterEntity)>()
        .iter(app.world())
        .map(|(e, c)| (e, c.representative_id))
        .collect();
    assert_eq!(entities.len(), 2);

    let (target_entity, rep_id) = entities[0];
    let dummy_pointer = Pointer::new(
        PointerId::Mouse,
        Location {
            target: NormalizedRenderTarget::None {
                width: 1280,
                height: 720,
            },
            position: bevy::math::Vec2::ZERO,
        },
    );
    let dummy_hit = HitData::new(
        bevy::ecs::entity::Entity::PLACEHOLDER,
        1.0,
        Some(bevy::math::Vec3::ZERO),
        Some(bevy::math::Vec3::Y),
    );

    // Simulate pointer over/click/out observers directly.
    app.world_mut().trigger(PointerOver {
        entity: target_entity,
        pointer: dummy_pointer.clone(),
        hit: dummy_hit.clone(),
    });
    assert_eq!(
        app.world().resource::<TableUxState>().hovered_object_id,
        Some(rep_id)
    );

    app.world_mut().trigger(PointerClick {
        entity: target_entity,
        pointer: dummy_pointer.clone(),
        button: PointerButton::Primary,
        hit: dummy_hit.clone(),
        duration: std::time::Duration::from_millis(50),
        count: 1,
    });
    assert_eq!(
        app.world().resource::<TableUxState>().selected_object_id,
        Some(rep_id)
    );

    app.world_mut().trigger(PointerOut {
        entity: target_entity,
        pointer: dummy_pointer,
        hit: dummy_hit,
    });
    assert_eq!(
        app.world().resource::<TableUxState>().hovered_object_id,
        None
    );

    // Toggle clarity mode and filter arrows.
    app.world_mut().write_message(ToggleTableClarityEvent);
    app.world_mut().write_message(SetArrowFilterModeEvent {
        mode: ArrowFilterMode::CombatOnly,
        auto_filter_threshold: 4,
    });
    app.update();

    let state = app.world().resource::<TableUxState>();
    assert_eq!(
        state.active_clarity_mode(),
        TacticalClarityMode::CombatFocus3d
    );
    assert_eq!(state.arrow_filter_mode, ArrowFilterMode::CombatOnly);
}
