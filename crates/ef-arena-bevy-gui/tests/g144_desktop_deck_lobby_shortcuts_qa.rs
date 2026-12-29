//! G144.89 Bevy ECS integration QA tests:
//!
//! 1. Desktop Deckbuilder 3-archetype quick-load strip imports each offline preset
//!    (`midrange_ramp`, `tempo_control`, `rule0_showcase`), updates active readout,
//!    populates live analytics, and flags legality issues on Rule-0 Showcase.
//! 2. Desktop Lobby readiness strip renders `[LOCAL POD READY]`, `[CLOSED DECKLISTS]`,
//!    and `[STARTERS SAFE]`, and updates live to `[OPEN DECKLISTS]` on toggle.
//! 3. Desktop Tabletop shortcut legend footer sits below `BottomHudBarMarker` without
//!    modifying `BottomRightDockMarker` and lists strictly bound desktop hotkeys.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource,
    DECKBUILDER_ARCHETYPE_PRESETS, DeckArchetypeButtonMarker, DeckArchetypeReadoutMarker,
    DeckArchetypeStripMarker, G143AnalyticsHoverState, LobbyReadinessBadgeMarker,
    LobbyReadinessReadoutMarker, LobbyReadinessStripMarker, TABLETOP_SHORTCUT_LEGEND,
    TabletopActivePhaseBadgeMarker, TabletopShortcutReadoutMarker, TabletopShortcutStripMarker,
    build_headless_arena_app, format_deck_archetype_readout, ui::BottomHudBarMarker,
};
use ef_arena_gui_state::{
    ArenaScreen, CombatStepMode, GuiTableView, LocalPlayerView, PhaseStop, SeatTurnState,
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

fn minimal_table_view() -> GuiTableView {
    GuiTableView {
        turn_number: 1,
        active_seat: 0,
        priority_seat: 0,
        current_phase: PhaseStop::Main1,
        combat_mode: CombatStepMode::None,
        local_player: LocalPlayerView {
            seat: 0,
            player_name: "Stelle".to_owned(),
            deck_name: "Astral Express".to_owned(),
            life: 40,
            poison: 0,
            commander_tax: 0,
            commander_damage_taken: BTreeMap::new(),
            mana_pool_summary: String::new(),
            available_mana: 4,
            land_drops_remaining: 1,
            library_count: 92,
            graveyard_count: 0,
            exile_count: 0,
            hand: Vec::new(),
            battlefield: Vec::new(),
            commanders: Vec::new(),
            graveyard_preview: Vec::new(),
            exile_preview: Vec::new(),
            turn_state: SeatTurnState::ActiveWithPriority,
        },
        opponents: Vec::new(),
        stack: Vec::new(),
        token_clusters: Vec::new(),
        legal_attacker_ids: Vec::new(),
        legal_blocker_ids: Vec::new(),
        legal_target_ids: Vec::new(),
        auto_tap_preview_ids: Vec::new(),
        action_log_entries: Vec::new(),
        winner_seat: None,
    }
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
fn deckbuilder_three_archetype_quick_load_strip_imports_and_updates_readout() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let mut strip_q = app
        .world_mut()
        .query_filtered::<Entity, (With<DeckArchetypeStripMarker>, With<Node>)>();
    let strips: Vec<Entity> = strip_q.iter(app.world()).collect();
    assert_eq!(strips.len(), 1, "expected one DeckArchetypeStripMarker");
    let strip_texts = collect_subtree_texts_checked(app.world(), strips[0]);
    assert!(
        strip_texts.iter().all(|t| t.is_ascii()),
        "non-ASCII text in archetype strip: {strip_texts:?}"
    );
    assert!(
        strip_texts.iter().any(|t| t == "[STARTERS SAFE]"),
        "missing [STARTERS SAFE] badge in {strip_texts:?}"
    );
    assert!(
        strip_texts.iter().any(|t| t == "3-Archetype Quick-Load"),
        "missing strip title in {strip_texts:?}"
    );

    let mut btn_q = app
        .world_mut()
        .query_filtered::<(Entity, &DeckArchetypeButtonMarker, &ArenaButtonAction), With<Node>>();
    let mut buttons: Vec<(&'static str, ArenaButtonAction)> = btn_q
        .iter(app.world())
        .map(|(_, m, a)| (m.0, a.clone()))
        .collect();
    buttons.sort_by_key(|(id, _)| *id);
    assert_eq!(buttons.len(), DECKBUILDER_ARCHETYPE_PRESETS.len());
    for preset in DECKBUILDER_ARCHETYPE_PRESETS {
        assert!(
            buttons.iter().any(|(id, act)| *id == preset.id
                && *act == ArenaButtonAction::LoadDeckArchetype(preset.id)),
            "missing button for preset {}",
            preset.id
        );
    }

    for preset in DECKBUILDER_ARCHETYPE_PRESETS {
        click_action(&mut app, ArenaButtonAction::LoadDeckArchetype(preset.id));

        let active_id = app
            .world()
            .resource::<ArenaGuiSessionResource>()
            .active_deck_archetype;
        assert_eq!(active_id, Some(preset.id));

        let mut readout_q = app
            .world_mut()
            .query_filtered::<&Text, With<DeckArchetypeReadoutMarker>>();
        let readout = readout_q
            .single(app.world())
            .expect("single DeckArchetypeReadoutMarker")
            .0
            .clone();
        assert_eq!(readout, format_deck_archetype_readout(Some(preset.id)));
        assert!(readout.is_ascii());
        assert!(readout.contains(preset.label));

        let (total_cards, curve_total, is_legal, error_count) = {
            let session = app.world().resource::<ArenaGuiSessionResource>();
            let state = app.world().resource::<G143AnalyticsHoverState>();
            let preview = state
                .deck_analytics
                .as_ref()
                .expect("deck analytics populated after archetype load");
            let c_sum: usize = preview.curve_buckets.iter().map(|b| b.count).sum();
            (
                preview.analytics.total_cards,
                c_sum,
                session.deckbuilder.legality.is_legal,
                session.deckbuilder.legality.error_count,
            )
        };
        assert_eq!(
            total_cards, 100,
            "preset {} should import 100 cards, got {total_cards}",
            preset.id
        );
        assert!(
            curve_total > 0,
            "expected non-zero mana curve for {}",
            preset.id
        );
        if preset.id == "rule0_showcase" {
            assert!(
                !is_legal && error_count > 0,
                "Rule-0 Showcase should flag Mana Crypt / off-color legality errors"
            );
        }
    }

    click_action(&mut app, ArenaButtonAction::LoadStarterPrecon);
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .active_deck_archetype,
        None,
        "LoadStarterPrecon should clear active archetype label"
    );
}

#[test]
fn lobby_readiness_strip_reflects_pod_format_visibility_and_rule0_diffs() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let mut strip_q = app
        .world_mut()
        .query_filtered::<Entity, (With<LobbyReadinessStripMarker>, With<Node>)>();
    let strip = strip_q
        .single(app.world())
        .expect("single LobbyReadinessStripMarker");
    let texts = collect_subtree_texts_checked(app.world(), strip);
    assert!(texts.iter().all(|t| t.is_ascii()));
    assert!(texts.iter().any(|t| t == "[LOCAL POD READY]"));
    assert!(texts.iter().any(|t| t == "[CLOSED DECKLISTS]"));
    assert!(texts.iter().any(|t| t == "[STARTERS SAFE]"));

    let mut badge_q = app
        .world_mut()
        .query_filtered::<Entity, (With<LobbyReadinessBadgeMarker>, With<Node>)>();
    assert_eq!(badge_q.iter(app.world()).count(), 3);

    let mut readout_q = app
        .world_mut()
        .query_filtered::<&Text, With<LobbyReadinessReadoutMarker>>();
    let closed_readout = readout_q
        .single(app.world())
        .expect("single LobbyReadinessReadoutMarker")
        .0
        .clone();
    assert!(closed_readout.contains("Seats:"));
    assert!(closed_readout.contains("Format:"));
    assert!(closed_readout.contains("Decklists: CLOSED"));
    assert!(closed_readout.contains("Rule-0 Diffs:"));

    click_action(&mut app, ArenaButtonAction::ToggleDecklistVisibility);

    let mut strip_q = app
        .world_mut()
        .query_filtered::<Entity, (With<LobbyReadinessStripMarker>, With<Node>)>();
    let strip = strip_q
        .single(app.world())
        .expect("single LobbyReadinessStripMarker after toggle");
    let open_texts = collect_subtree_texts_checked(app.world(), strip);
    assert!(open_texts.iter().all(|t| t.is_ascii()));
    assert!(open_texts.iter().any(|t| t == "[OPEN DECKLISTS]"));

    let mut readout_q = app
        .world_mut()
        .query_filtered::<&Text, With<LobbyReadinessReadoutMarker>>();
    let open_readout = readout_q
        .single(app.world())
        .expect("single LobbyReadinessReadoutMarker after toggle")
        .0
        .clone();
    assert!(open_readout.contains("Decklists: OPEN"));
}

#[test]
fn tabletop_shortcut_legend_strip_matches_bound_keys_and_phase() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(minimal_table_view());
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let world = app.world_mut();
    let hud_parent = world
        .query_filtered::<&ChildOf, With<BottomHudBarMarker>>()
        .single(world)
        .expect("BottomHudBarMarker")
        .parent();
    let (strip_entity, strip_parent) = world
        .query_filtered::<(Entity, &ChildOf), (With<TabletopShortcutStripMarker>, With<Node>)>()
        .single(world)
        .expect("TabletopShortcutStripMarker");
    assert_eq!(
        strip_parent.parent(),
        hud_parent,
        "shortcut strip should be a sibling of BottomHudBarMarker"
    );
    let strip_texts = collect_subtree_texts_checked(world, strip_entity);
    assert!(strip_texts.iter().all(|t| t.is_ascii()));

    let phase_entity = world
        .query_filtered::<Entity, (With<TabletopActivePhaseBadgeMarker>, With<Node>)>()
        .single(world)
        .expect("TabletopActivePhaseBadgeMarker");
    let phase_texts = collect_subtree_texts_checked(world, phase_entity);
    assert_eq!(
        phase_texts,
        vec![format!("Phase: {}", PhaseStop::Main1.short_label())]
    );

    let legend_text = world
        .query_filtered::<&Text, With<TabletopShortcutReadoutMarker>>()
        .single(world)
        .expect("TabletopShortcutReadoutMarker")
        .0
        .clone();
    assert_eq!(legend_text, TABLETOP_SHORTCUT_LEGEND);
    for expected_key in [
        "Space Pass",
        "F2 Stack",
        "F6 Turn",
        "Ctrl Full Ctrl",
        "F7 Modes",
        "F8 Politics",
        "F9 Replay",
        "Esc Close",
    ] {
        assert!(
            legend_text.contains(expected_key),
            "missing bound hotkey `{expected_key}` in `{legend_text}`"
        );
    }
    for unbound in ["Q Full Control", "Z Zones", "G Glossary", "Z Undo"] {
        assert!(
            !legend_text.contains(unbound),
            "legend must not advertise unbound desktop key `{unbound}`"
        );
    }
}
