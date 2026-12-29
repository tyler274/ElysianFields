//! G146.48 Bevy ECS integration QA tests:
//!
//! 1. Tabletop phase bar renders the live `Stack: <n> | Atk: <n> | Blk: <n>` pill backed directly
//!    by `GuiTableView` match state (`B0004`-safe, pure ASCII, single-line).
//! 2. Lobby readiness strip renders the `Closed` vs `Open` anti-peek privacy caption explaining
//!    `Host Validation Only` vs `Open Decklists`, updating live on visibility toggle.
//! 3. Deckbuilder shows `Clear Kind` when `Lands`/`Nonlands` is active, clears back to `All` on
//!    1-click, and keeps `Reset Filters` visible with zero `B0004` conflicts.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DeckbuilderClearKindButtonMarker, DeckbuilderQuickKindFilter,
    DeckbuilderResetFiltersButtonMarker, LobbyPrivacyCaptionMarker,
    TabletopStackCombatCountsPillMarker, build_headless_arena_app, format_lobby_privacy_caption,
    format_tabletop_stack_combat_counts,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, GuiTableView, LocalPlayerView, PhaseStop, SeatTurnState,
    StackItemView,
};

fn collect_subtree_texts_checked(world: &bevy::ecs::world::World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            out.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            assert!(
                world.get::<Node>(entity).is_some(),
                "parent entity {entity:?} missing Node (B0004 risk)"
            );
            for child in children.iter() {
                stack.push(*child);
            }
        }
    }
    out
}

fn click_action(app: &mut bevy::app::App, action: ArenaButtonAction) {
    let click_ent = app
        .world_mut()
        .spawn((
            action,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(click_ent);
    app.update();
}

#[test]
fn tabletop_phase_bar_renders_live_stack_atk_blk_counts_pill() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    let table = GuiTableView {
        turn_number: 3,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Attackers,
        combat_mode: CombatStepMode::DeclareAttackers,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "Stelle".to_owned(),
            deck_name: "Astral Express".to_owned(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 5,
            land_drops_remaining: 1,
            library_count: 85,
            graveyard_count: 2,
            exile_count: 1,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: Vec::new(),
        stack: vec![
            StackItemView {
                stack_id: 1,
                source_object_id: 101,
                label: "Counterspell".to_owned(),
                controller_seat: 1,
                kind_label: "Spell".to_owned(),
                target_labels: Vec::new(),
                mana_cost: "{U}{U}".to_owned(),
                oracle_preview: "Counter target spell.".to_owned(),
                is_ability: false,
            },
            StackItemView {
                stack_id: 2,
                source_object_id: 102,
                label: "Swords to Plowshares".to_owned(),
                controller_seat: 0,
                kind_label: "Spell".to_owned(),
                target_labels: Vec::new(),
                mana_cost: "{W}".to_owned(),
                oracle_preview: "Exile target creature.".to_owned(),
                is_ability: false,
            },
        ],
        token_clusters: Vec::new(),
        legal_attacker_ids: vec![1, 2, 3],
        legal_blocker_ids: vec![4],
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    };
    let expected = format_tabletop_stack_combat_counts(&table);
    assert_eq!(expected, "Stack: 2 | Atk: 3 | Blk: 1");

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(table);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let pill = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<TabletopStackCombatCountsPillMarker>, With<Node>)>();
        q.single(app.world()).expect("stack/combat counts pill")
    };
    let texts = collect_subtree_texts_checked(app.world(), pill);
    assert_eq!(texts, vec![expected]);
    assert!(texts[0].is_ascii());
}

#[test]
fn lobby_renders_closed_and_open_privacy_rule_caption() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let closed_caption = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<LobbyPrivacyCaptionMarker>>();
        q.single(app.world())
            .expect("lobby privacy caption")
            .0
            .clone()
    };
    assert_eq!(closed_caption, format_lobby_privacy_caption(false));
    assert!(closed_caption.is_ascii());
    assert!(closed_caption.contains("Host Validation Only"));

    click_action(&mut app, ArenaButtonAction::ToggleDecklistVisibility);

    let open_caption = {
        let mut q = app
            .world_mut()
            .query_filtered::<&Text, With<LobbyPrivacyCaptionMarker>>();
        q.single(app.world())
            .expect("open lobby privacy caption")
            .0
            .clone()
    };
    assert_eq!(open_caption, format_lobby_privacy_caption(true));
    assert!(open_caption.is_ascii());
    assert!(open_caption.contains("Open Decklists"));
}

#[test]
fn deckbuilder_clear_kind_and_reset_filters_visibility_and_action() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    // Reset Filters always visible; Clear Kind hidden while filter is All.
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, (With<DeckbuilderResetFiltersButtonMarker>, With<Node>)>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<DeckbuilderClearKindButtonMarker>>()
            .iter(app.world())
            .count(),
        0
    );

    click_action(
        &mut app,
        ArenaButtonAction::DeckbuilderToggleKindFilter(DeckbuilderQuickKindFilter::Lands),
    );
    let (clear_ent, clear_act) = {
        let mut q = app.world_mut().query_filtered::<(
            Entity,
            &ArenaButtonAction,
        ), (With<DeckbuilderClearKindButtonMarker>, With<Node>)>();
        let (e, a) = q.single(app.world()).expect("Clear Kind button visible");
        (e, a.clone())
    };
    assert_eq!(
        clear_act,
        ArenaButtonAction::DeckbuilderToggleKindFilter(DeckbuilderQuickKindFilter::All)
    );
    let clear_texts = collect_subtree_texts_checked(app.world(), clear_ent);
    assert_eq!(clear_texts, vec!["Clear Kind".to_owned()]);
    assert!(clear_texts[0].is_ascii());

    click_action(&mut app, clear_act);
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .deckbuilder_kind_filter,
        DeckbuilderQuickKindFilter::All
    );
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<DeckbuilderClearKindButtonMarker>>()
            .iter(app.world())
            .count(),
        0
    );
}
