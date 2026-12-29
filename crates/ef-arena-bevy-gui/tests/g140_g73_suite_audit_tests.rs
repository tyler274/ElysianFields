//! Targeted regression tests for `ef_arena_bevy_gui::g73_suite` audit hardening.

#![forbid(unsafe_code)]

use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Pressed};
use ef_arena_bevy_gui::g73_suite::ArenaFullSuiteResource;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    DesktopHubTab, build_headless_arena_app,
};
use ef_arena_gui_state::ArenaScreen;
use ef_live_match_spectator_hud::BroadcastAccessMode;
use ef_stack_trigger_ux::{
    LegalMovesSummary, PhaseId as StackPhaseId, PriorityHoldMode, SeatId as StackSeatId,
};

fn click_button(app: &mut bevy::app::App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, action)| predicate(action))
            .map(|(entity, _)| entity)
    };
    let Some(entity) = entity else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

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

fn live_app() -> bevy::app::App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    app.update();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::PlaySoloVsBots
    }));
    assert!(click_button(&mut app, |a| *a == ArenaButtonAction::KeepHand));
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
    app
}

#[test]
fn seat_clamping_and_reset_for_new_match_preserve_preferences() {
    let mut suite = ArenaFullSuiteResource::new();

    // Out-of-range seat indices clamp consistently to seat index 3 (Seat 4).
    assert!(suite.toggle_step_stop(9, StackPhaseId::DeclareAttackers));
    assert!(suite.seat_prefs[3].has_phase_stop(StackSeatId(3), StackPhaseId::DeclareAttackers));
    assert!(!suite.seat_prefs[3].has_phase_stop(StackSeatId(9), StackPhaseId::DeclareAttackers));

    assert_eq!(
        suite.toggle_full_control(250),
        PriorityHoldMode::HoldFullControl
    );
    assert_eq!(
        suite.seat_prefs[3].mode(),
        PriorityHoldMode::HoldFullControl
    );
    assert!(!suite.evaluate_seat_auto_pass(250, false, &LegalMovesSummary::default()));

    // Out-of-range start seat clamps to Seat 3 instead of wrapping to Seat 0.
    let no_moves = LegalMovesSummary::default();
    assert_eq!(
        suite.evaluate_next_priority_seat(9, [false; 4], [no_moves; 4]),
        Some(StackSeatId(3))
    );

    // Populate transient match state, then reset for a new match.
    suite.set_auto_pass_when_no_legal_moves(1, false);
    suite.demo_push_stack_spell();
    suite.demo_enqueue_triggers();
    suite.active_stack_phase = StackPhaseId::DeclareAttackers;
    suite.suite_status_message = Some("transient".to_owned());
    let deck_count_before = suite.deck_vault.deck_count();

    suite.reset_for_new_match();

    assert_eq!(suite.stack_priority.stack_len(), 0);
    assert_eq!(suite.pending_trigger_count(0), 0);
    assert_eq!(suite.active_stack_phase, StackPhaseId::FirstMain);
    assert!(suite.suite_status_message.is_none());
    // Persistent preferences and vault decks remain intact.
    assert!(!suite.auto_pass_when_no_legal_moves(1));
    assert_eq!(
        suite.seat_prefs[3].mode(),
        PriorityHoldMode::HoldFullControl
    );
    assert_eq!(suite.deck_vault.deck_count(), deck_count_before);
}

#[test]
fn spectator_sync_is_monotonic_across_restart_and_bookmarks_survive_eviction() {
    let app = live_app();
    let base_table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("live table snapshot exists");

    let mut suite = ArenaFullSuiteResource::new();
    suite.toggle_spectator_caster_live();

    // Advance to turn 5, then simulate a new match restarting at turn 1 with a u8::MAX seat ID.
    let mut t5 = base_table.clone();
    t5.turn_number = 5;
    suite.sync_from_live_table(&t5);
    let after_t5 = suite
        .spectator_hud
        .latest_view(BroadcastAccessMode::CasterLive)
        .expect("frame after turn 5");

    let mut restart_t1 = base_table.clone();
    restart_t1.turn_number = 1;
    restart_t1.local_player.seat = u8::MAX;
    suite.sync_from_live_table(&restart_t1);
    let after_restart = suite
        .spectator_hud
        .latest_view(BroadcastAccessMode::CasterLive)
        .expect("frame after restart");

    assert!(after_restart.tick > after_t5.tick);
    assert!(after_restart.timestamp_secs > after_t5.timestamp_secs);

    // Push past the 128-frame ring-buffer capacity so seeded tick 40 is evicted.
    for turn in 2..=140_u32 {
        let mut frame = base_table.clone();
        frame.turn_number = turn;
        suite.sync_from_live_table(&frame);
    }

    let bms_before = suite.spectator_hud.bookmarks().len();
    suite.add_demo_spectator_bookmark();
    assert_eq!(suite.spectator_hud.bookmarks().len(), bms_before + 1);
    assert!(
        suite
            .suite_status_message
            .as_deref()
            .is_some_and(|m| m.starts_with("Added bookmark bm-"))
    );
}

#[test]
fn diagnostics_are_pure_ascii_and_g73_panels_keep_zero_b0004() {
    let mut suite = ArenaFullSuiteResource::new();

    suite.apply_search_query("t:creature \u{2014} \x07");
    let msg = suite
        .suite_status_message
        .as_deref()
        .expect("search status");
    assert!(msg.is_ascii() && !msg.contains('\x07'));

    suite.select_sleeve("bad-\u{00e9}-\x1b");
    let msg = suite
        .suite_status_message
        .as_deref()
        .expect("sleeve status");
    assert!(msg.is_ascii() && !msg.contains('\x1b'));

    suite.select_playmat("bad-\u{2603}-\n");
    let msg = suite
        .suite_status_message
        .as_deref()
        .expect("playmat status");
    assert!(msg.is_ascii() && !msg.contains('\n'));

    // Verify mounted G73 drawer has zero B0004.
    let mut app = live_app();
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleTabletopDrawer
    }));
    assert_zero_b0004(app.world());

    // Verify Spectator tab and Deckbuilder search strip from main menu have zero B0004
    // and pure-ASCII G73 search labels.
    let mut menu_app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    menu_app.update();
    menu_app.update();
    assert!(click_button(&mut menu_app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::SpectatorHud)
    }));
    assert_zero_b0004(menu_app.world());
    assert!(click_button(&mut menu_app, |a| {
        *a == ArenaButtonAction::HubOpenTab(DesktopHubTab::None)
    }));

    assert!(click_button(&mut menu_app, |a| {
        *a == ArenaButtonAction::OpenDeckbuilder
    }));
    menu_app
        .world_mut()
        .resource_mut::<ArenaFullSuiteResource>()
        .apply_search_query("r:mythic \u{2014}");
    {
        let mut session = menu_app
            .world_mut()
            .resource_mut::<ArenaGuiSessionResource>();
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    menu_app.update();
    menu_app.update();
    assert_zero_b0004(menu_app.world());

    let world = menu_app.world_mut();
    let mut q = world.query::<&Text>();
    let search_lines: Vec<&str> = q
        .iter(world)
        .map(|t| t.0.as_str())
        .filter(|s| s.starts_with("Scryfall Search:"))
        .collect();
    assert!(!search_lines.is_empty());
    for line in search_lines {
        assert!(line.is_ascii(), "non-ASCII search label: {line:?}");
    }
}
