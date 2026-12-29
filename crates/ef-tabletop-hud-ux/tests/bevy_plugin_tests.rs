use std::collections::{BTreeMap, BTreeSet};

use bevy::MinimalPlugins;
use bevy::app::App;
use ef_arena_table_ux::{CombatRole, FullControlMode, PermanentVisualSnapshot};
use ef_mtg_rules::{
    CardDefId, Color, ManaCost, ManaSymbol, ObjectId, PlayerId, StepOrPhase, SummoningSickness,
    TapState,
};
use ef_tabletop_hud_ux::{
    AutoTapPreviewBadge, GroupedStackBadge, HintGuidanceMode, HudActionErrorEvent,
    HudPreviewAutoTapEvent, HudSyncPriorityEvent, HudUpdateGroupingEvent, ManaSourceState,
    PriorityHudRequest, PriorityMarkerBadge, TabletopHudUxBevyPlugin, TabletopHudUxState,
};

#[test]
fn tabletop_hud_plugin_syncs_priority_grouping_and_autotap() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TabletopHudUxBevyPlugin));
    app.update();

    let initial_badges = app
        .world_mut()
        .query::<&PriorityMarkerBadge>()
        .iter(app.world())
        .count();
    assert_eq!(initial_badges, 2);

    // Trigger a 4-player priority update, 64-token grouping batch, and auto-tap preview.
    app.world_mut().write_message(HudSyncPriorityEvent {
        request: PriorityHudRequest {
            active_step: StepOrPhase::PrecombatMain,
            active_player: PlayerId(1),
            priority_player: PlayerId(2),
            seat_ids: vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)],
            full_control: FullControlMode::SingleTurnCtrl,
            hold_priority_players: BTreeSet::from([PlayerId(2)]),
            enabled_stops: Vec::new(),
            auto_tap_preview_ids: vec![ObjectId(1)],
            hint_mode: HintGuidanceMode::NewPlayerHandHeld,
        },
        stack_entries: Vec::new(),
        legal_actions: Vec::new(),
    });

    let tokens: Vec<PermanentVisualSnapshot> = (1..=64u64)
        .map(|id| PermanentVisualSnapshot {
            object_id: ObjectId(id),
            owner: PlayerId(0),
            controller: PlayerId(0),
            card_def_id: CardDefId("soldier_token".to_owned()),
            name: "Soldier Token".to_owned(),
            is_token: true,
            is_commander: false,
            is_mythic: false,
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
            path_aura_id: None,
        })
        .collect();
    app.world_mut()
        .write_message(HudUpdateGroupingEvent { permanents: tokens });

    app.world_mut().write_message(HudPreviewAutoTapEvent {
        sources: vec![
            ManaSourceState::basic_land(ObjectId(1), "Plains", Color::White),
            ManaSourceState::pain_land(ObjectId(2), "Adarkar Wastes", Color::White, Color::Blue),
        ],
        cost: ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
    });
    app.update();

    let state = app.world().resource::<TabletopHudUxState>();
    assert_eq!(state.grouping.as_ref().unwrap().input_permanent_count, 64);
    assert!(state.grouping.as_ref().unwrap().all_member_ids_preserved);
    assert_eq!(state.autotap_preview.as_ref().unwrap().total_life_cost, 0);

    let priority_badges = app
        .world_mut()
        .query::<&PriorityMarkerBadge>()
        .iter(app.world())
        .count();
    assert_eq!(priority_badges, 4);

    let group_badges: Vec<_> = app
        .world_mut()
        .query::<&GroupedStackBadge>()
        .iter(app.world())
        .collect();
    assert_eq!(group_badges.len(), 1);
    assert_eq!(group_badges[0].total_count, 64);

    let autotap_badges: Vec<_> = app
        .world_mut()
        .query::<&AutoTapPreviewBadge>()
        .iter(app.world())
        .collect();
    assert_eq!(autotap_badges.len(), 1);
    assert_eq!(autotap_badges[0].total_life_cost, 0);

    // Invalid empty seat list emits error message without panicking.
    app.world_mut().write_message(HudSyncPriorityEvent {
        request: PriorityHudRequest {
            active_step: StepOrPhase::PrecombatMain,
            active_player: PlayerId(0),
            priority_player: PlayerId(0),
            seat_ids: Vec::new(),
            full_control: FullControlMode::Off,
            hold_priority_players: BTreeSet::new(),
            enabled_stops: Vec::new(),
            auto_tap_preview_ids: Vec::new(),
            hint_mode: HintGuidanceMode::NewPlayerHandHeld,
        },
        stack_entries: Vec::new(),
        legal_actions: Vec::new(),
    });
    app.update();
    assert!(
        app.world()
            .resource::<TabletopHudUxState>()
            .last_error
            .is_some()
    );
    let _ = app
        .world()
        .resource::<bevy::ecs::message::Messages<HudActionErrorEvent>>();

    // Every rendered Bevy UI Text node must be ASCII-only to avoid default-font tofu boxes.
    let mut text_q = app.world_mut().query::<&bevy::ui::widget::Text>();
    for text in text_q.iter(app.world()) {
        assert!(text.0.is_ascii(), "non-ASCII Bevy Text node: {:?}", text.0);
    }
}
