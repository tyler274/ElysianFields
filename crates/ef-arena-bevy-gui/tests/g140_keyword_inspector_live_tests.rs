//! Headless Bevy `0.20.1` live integration tests confirming `KeywordInspectorPlugin`
//! is mounted in `ArenaBevyGuiPlugin`, starts hidden (`Display::None`), fits `1440x900`,
//! auto-clears on screen transitions, and keeps `0` `B0004` hierarchy violations.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Display, Node, Val};
use ef_arena_bevy_gui::keyword_inspector_strip::{
    CoreKeywordId, KeywordInspectorAction, KeywordInspectorCardTitleMarker,
    KeywordInspectorEntryMarker, KeywordInspectorPanelMarker, KeywordInspectorState,
    KeywordInspectorStripRootMarker,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED, build_headless_arena_app,
};
use ef_arena_gui_state::{
    ArenaScreen, ArenaUiInput, CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView,
    LegalityStatus, LocalPlayerView, PhaseStop, SeatTurnState,
};

fn assert_zero_b0004(world: &World) {
    for archetype in world.archetypes().iter() {
        for entity_ref in archetype.entities() {
            let e = entity_ref.id();
            let Some(child_of) = world.get::<ChildOf>(e) else {
                continue;
            };
            let parent = child_of.parent();
            let child_has_vis = world.get::<Visibility>(e).is_some()
                || world.get::<InheritedVisibility>(e).is_some()
                || world.get::<ViewVisibility>(e).is_some();
            let parent_has_vis = world.get::<Visibility>(parent).is_some()
                || world.get::<InheritedVisibility>(parent).is_some()
                || world.get::<ViewVisibility>(parent).is_some();
            assert!(
                !child_has_vis || parent_has_vis,
                "VIS_B0004 child={e:?} parent={parent:?}"
            );
            let child_has_node = world.get::<Node>(e).is_some();
            let parent_has_node = world.get::<Node>(parent).is_some();
            assert!(
                !child_has_node || parent_has_node,
                "NODE_B0004 child={e:?} parent={parent:?}"
            );
        }
    }
}

fn px(val: Val) -> f32 {
    match val {
        Val::Px(v) => v,
        _ => panic!("expected Val::Px, got {val:?}"),
    }
}

#[test]
fn desktop_plugin_mounts_keyword_inspector_hidden_and_clears_on_screen_change() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    // Starts hidden with zero inner nodes and fits inside 1440x900.
    let root_node = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("KeywordInspectorStripRootMarker mounted by ArenaBevyGuiPlugin");
    assert_eq!(root_node.display, Display::None);
    assert!(px(root_node.right) + px(root_node.width) <= 1440.0);
    assert!(px(root_node.bottom) < 900.0);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_zero_b0004(app.world());

    // Emit InspectCard -> panel becomes visible with matching keyword entries.
    app.world_mut()
        .write_message(KeywordInspectorAction::InspectCard {
            card_name: "Starlight Sentinel".to_owned(),
            rules_text: "Flying, vigilance, ward {2}. When it enters, scry 2.".to_owned(),
        });
    app.update();
    app.update();
    assert!(app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorEntryMarker>()
            .iter(app.world())
            .count(),
        4
    );
    let shown = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("KeywordInspectorStripRootMarker")
        .display;
    assert_eq!(shown, Display::Flex);
    assert_zero_b0004(app.world());

    // Screen transition auto-clears active tooltip cleanly.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::LiveTabletop;
    app.update();
    app.update();
    assert!(!app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    let hidden = app
        .world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("KeywordInspectorStripRootMarker")
        .display;
    assert_eq!(hidden, Display::None);
    assert_zero_b0004(app.world());
}

fn sample_card(object_id: u64, name: &str, oracle_text: &str) -> GuiCardView {
    GuiCardView {
        object_id,
        name: name.to_owned(),
        mana_cost: "{2}{W}{B}".to_owned(),
        mana_value: 4,
        type_line: "Creature - Angel".to_owned(),
        oracle_text: oracle_text.to_owned(),
        power: Some(3),
        toughness: Some(4),
        controller_seat: 0,
        owner_seat: 0,
        zone: CardZone::Hand,
        legality: LegalityStatus::Playable,
        tapped: false,
        kind_flag: CardKindFlag::Standard,
        token_count: 1,
        commander_tax: 0,
        counters: BTreeMap::new(),
        badges: Vec::new(),
        art_key: format!("cards/{object_id}"),
        color_identity: "WB".to_owned(),
    }
}

fn inspector_display(app: &mut bevy::app::App) -> Display {
    app.world_mut()
        .query_filtered::<&Node, With<KeywordInspectorStripRootMarker>>()
        .single(app.world())
        .expect("KeywordInspectorStripRootMarker")
        .display
}

#[test]
fn live_inspected_card_syncs_keywords_and_clears_on_unhover_and_screen_change() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    assert_eq!(inspector_display(&mut app), Display::None);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_zero_b0004(app.world());

    let keyword_card = sample_card(
        4201,
        "Seraph of the Horizon",
        "Flying, vigilance, deathtouch. Ward {2}.",
    );
    let vanilla_card = sample_card(4202, "Field Squire", "A loyal squire stands guard.");

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let table = GuiTableView {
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
                library_count: 90,
                graveyard_count: 0,
                exile_count: 0,
                hand: vec![keyword_card, vanilla_card],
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
        };
        session.gui.screen = ArenaScreen::LiveTabletop;
        session.gui.table = Some(table);
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(4201)));
    }
    app.update();
    app.update();

    {
        let state = app.world().resource::<KeywordInspectorState>();
        assert!(state.visible);
        assert_eq!(state.card_name.as_deref(), Some("Seraph of the Horizon"));
        assert_eq!(
            state.matched_keywords,
            vec![
                CoreKeywordId::Flying,
                CoreKeywordId::Vigilance,
                CoreKeywordId::Deathtouch,
                CoreKeywordId::Ward,
            ]
        );
    }
    assert_eq!(inspector_display(&mut app), Display::Flex);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorEntryMarker>()
            .iter(app.world())
            .count(),
        4
    );
    for title in app
        .world_mut()
        .query_filtered::<&Text, With<KeywordInspectorCardTitleMarker>>()
        .iter(app.world())
    {
        assert_eq!(title.0, "Seraph of the Horizon");
        assert!(title.0.is_ascii());
    }
    assert_zero_b0004(app.world());

    // Hovering a vanilla card hides the strip cleanly.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(4202)));
    }
    app.update();
    app.update();
    assert!(!app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(inspector_display(&mut app), Display::None);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_zero_b0004(app.world());

    // Re-hovering keyword card shows it again; clearing hover hides it again.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(4201)));
    }
    app.update();
    app.update();
    assert_eq!(inspector_display(&mut app), Display::Flex);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorEntryMarker>()
            .iter(app.world())
            .count(),
        4
    );

    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        let _ = session.gui.apply(ArenaUiInput::HoverCard(None));
    }
    app.update();
    app.update();
    assert!(!app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(inspector_display(&mut app), Display::None);
    assert_zero_b0004(app.world());

    // Deckbuilder screen also syncs inspected_card(); leaving to MatchSummary clears cleanly.
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::Deckbuilder;
        let _ = session.gui.apply(ArenaUiInput::HoverCard(Some(4201)));
    }
    app.update();
    app.update();
    assert!(app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(inspector_display(&mut app), Display::Flex);
    assert_zero_b0004(app.world());

    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::MatchSummary;
    app.update();
    app.update();
    assert!(!app.world().resource::<KeywordInspectorState>().visible);
    assert_eq!(inspector_display(&mut app), Display::None);
    assert_eq!(
        app.world_mut()
            .query::<&KeywordInspectorPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_zero_b0004(app.world());
}
