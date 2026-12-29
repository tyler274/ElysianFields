//! Targeted regression tests for `ef_arena_bevy_gui::plugin` audit hardening.

#![forbid(unsafe_code)]

use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::ui::Node;
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED, build_headless_arena_app,
};
use ef_arena_gui_state::{ArenaScreen, GuiActionIntent, ToastSeverity};
use ef_commander_dedicated_server::SeatDecklistView;
use ef_format_ruleset_engine::DecklistVisibility;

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

fn sample_seat_decklist(seat: u8, name: &str) -> SeatDecklistView {
    SeatDecklistView {
        seat,
        player_name: name.to_owned(),
        deck_validated: true,
        deck_card_count: 100,
        custom_deck_name: Some("Secret Combo".to_owned()),
        decklist_redacted: false,
        visible_decklist: Some(ef_mtg_deckbuilder::DeckList::default()),
    }
}

#[test]
fn diagnostics_scrub_non_ascii_and_control_bytes() {
    let mut session = ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default());

    session.push_rules_error("ERR_\u{2014}\x07", "bad msg \u{00d7}\n\x1b".to_owned());
    let last_err = session.last_error.as_deref().expect("last_error set");
    assert!(last_err.is_ascii());
    assert!(!last_err.contains('\n') && !last_err.contains('\x1b'));
    let toast = session.gui.toasts.last().expect("error toast pushed");
    assert!(toast.code.is_ascii() && !toast.code.contains('\x07'));
    assert_eq!(toast.message, last_err);

    session.push_toast_notice(
        "INFO_\u{00e9}",
        "ok \u{2603}\r\t".to_owned(),
        ToastSeverity::Info,
    );
    let info_toast = session.gui.toasts.last().expect("info toast pushed");
    assert!(info_toast.code.is_ascii());
    assert!(info_toast.message.is_ascii());
    assert!(!info_toast.message.contains('\r') && !info_toast.message.contains('\t'));
}

#[test]
fn disconnect_and_return_to_menu_clear_cached_decklists_fail_closed() {
    let mut session = ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default());
    session.local_seat = 0;
    session.apply_seat_decklists(
        DecklistVisibility::Open,
        vec![
            sample_seat_decklist(0, "Stelle"),
            sample_seat_decklist(1, "Opponent"),
        ],
    );
    assert_eq!(session.seat_decklists.len(), 2);

    session.dedicated_connected = true;
    session.dedicated_reconnect_token = Some("tok-123".to_owned());
    session.disconnect_dedicated_server();
    assert!(!session.dedicated_connected);
    assert!(session.dedicated_reconnect_token.is_none());
    assert!(session.seat_decklists.is_empty());

    // Re-populate and verify ReturnToMenu clears cached decklists and solo bot lists.
    session.apply_seat_decklists(
        DecklistVisibility::Open,
        vec![sample_seat_decklist(1, "Opponent")],
    );
    session.solo_bot_decklists.insert(1, Vec::new());
    session.gui.screen = ArenaScreen::LiveTabletop;
    session.dispatch_intent(GuiActionIntent::ReturnToMenu);
    assert!(session.seat_decklists.is_empty());
    assert!(session.solo_bot_decklists.is_empty());
    assert!(session.last_spectator_snapshot.is_none());
}

#[test]
fn plugin_boots_headless_with_zero_b0004_and_safe_apply_seat_redaction() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    app.update();
    assert_zero_b0004(app.world());

    let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
    session.local_seat = 0;
    session.apply_seat_decklists(
        DecklistVisibility::Closed,
        vec![
            sample_seat_decklist(0, "Stelle"),
            sample_seat_decklist(1, "HiddenOpp"),
        ],
    );
    assert!(!session.seat_decklists[0].decklist_redacted);
    assert!(session.seat_decklists[1].decklist_redacted);
    assert!(session.seat_decklists[1].custom_deck_name.is_none());
    assert!(session.seat_decklists[1].visible_decklist.is_none());
}
