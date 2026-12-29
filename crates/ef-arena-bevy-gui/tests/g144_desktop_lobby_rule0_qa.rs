//! G144.39 Bevy ECS integration QA tests:
//! 1. Desktop Lobby Decklist Visibility toggle pill (`[OPEN / CLOSED]`) flips live
//!    visibility, syncs `rule0_draft_decklist_visibility` and `G143Rule0DiffBannerMarker`,
//!    and stays `B0004`-safe and pure ASCII.
//! 2. Desktop Lobby 1-click Rule-0 "Ban Sol Ring" preview toggle updates the live Rule-0
//!    diff banner and `[STARTERS SAFE]` / `[CHECK STARTERS]` badge without exceeding Bevy's
//!    16-parameter system limit.

#![forbid(unsafe_code)]

use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::Children;
use bevy::ecs::query::With;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, G143AnalyticsHoverState,
    G143Rule0DiffBannerMarker, LobbyVisibilityTogglePillMarker, Rule0BanSolRingPillMarker,
    build_headless_arena_app,
};
use ef_arena_gui_state::ArenaScreen;
use ef_format_ruleset_engine::DecklistVisibility;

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
    let ent = app
        .world_mut()
        .spawn((
            action,
            #[allow(deprecated)]
            bevy::ui::Interaction::Pressed,
        ))
        .id();
    app.update();
    app.world_mut().despawn(ent);
    app.update();
}

#[test]
fn lobby_visibility_toggle_pill_syncs_open_closed_and_rule0_diff() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.rule0_panel_open = false;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let (init_texts, init_action) = {
        let mut q = app.world_mut().query_filtered::<(
            Entity,
            &ArenaButtonAction,
        ), (With<LobbyVisibilityTogglePillMarker>, With<Node>)>();
        let rows: Vec<_> = q.iter(app.world()).map(|(e, a)| (e, a.clone())).collect();
        assert_eq!(rows.len(), 1);
        (
            collect_subtree_texts_checked(app.world(), rows[0].0),
            rows[0].1.clone(),
        )
    };
    assert_eq!(init_action, ArenaButtonAction::ToggleDecklistVisibility);
    assert_eq!(init_texts, vec!["Decklists: [CLOSED]".to_owned()]);
    assert!(init_texts[0].is_ascii());

    click_action(&mut app, ArenaButtonAction::ToggleDecklistVisibility);

    {
        let session = app.world().resource::<ArenaGuiSessionResource>();
        assert_eq!(session.decklist_visibility, DecklistVisibility::Open);
        assert_eq!(
            session.rule0_draft_decklist_visibility,
            DecklistVisibility::Open
        );
        assert_eq!(
            session.active_ruleset.decklist_visibility,
            DecklistVisibility::Open
        );
    }
    let open_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<LobbyVisibilityTogglePillMarker>, With<Node>)>();
        let e = q.single(app.world()).expect("visibility pill");
        collect_subtree_texts_checked(app.world(), e)
    };
    assert_eq!(open_texts, vec!["Decklists: [OPEN]".to_owned()]);

    let banner_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<G143Rule0DiffBannerMarker>, With<Node>)>();
        let e = q.single(app.world()).expect("rule0 diff banner");
        collect_subtree_texts_checked(app.world(), e)
    };
    assert!(banner_texts.iter().all(|t| t.is_ascii()));
    assert!(
        banner_texts.iter().any(|t| t == "[STARTERS SAFE]"),
        "expected [STARTERS SAFE] in {banner_texts:?}"
    );
    // Immediate visibility toggle applies to both active_ruleset and draft cleanly.
    assert!(
        banner_texts
            .iter()
            .any(|t| t.to_ascii_lowercase().contains("no changes")),
        "expected committed visibility toggle to show no pending draft drift in {banner_texts:?}"
    );

    // Toggle back CLOSED cleanly.
    click_action(&mut app, ArenaButtonAction::ToggleDecklistVisibility);
    assert_eq!(
        app.world()
            .resource::<ArenaGuiSessionResource>()
            .decklist_visibility,
        DecklistVisibility::Closed
    );
}

#[test]
fn lobby_ban_sol_ring_pill_updates_rule0_diff_and_starter_badge() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.gui.screen = ArenaScreen::MultiplayerLobby;
        session.rule0_panel_open = false;
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();

    let (init_texts, init_action) = {
        let mut q = app.world_mut().query_filtered::<(
            Entity,
            &ArenaButtonAction,
        ), (With<Rule0BanSolRingPillMarker>, With<Node>)>();
        let rows: Vec<_> = q.iter(app.world()).map(|(e, a)| (e, a.clone())).collect();
        assert_eq!(rows.len(), 1);
        (
            collect_subtree_texts_checked(app.world(), rows[0].0),
            rows[0].1.clone(),
        )
    };
    assert_eq!(
        init_action,
        ArenaButtonAction::Rule0ToggleHouseBanCard("Sol Ring".to_owned())
    );
    assert_eq!(init_texts, vec!["Rule-0: Ban Sol Ring".to_owned()]);
    assert!(
        app.world()
            .resource::<G143AnalyticsHoverState>()
            .starter_floor_safe
    );

    click_action(
        &mut app,
        ArenaButtonAction::Rule0ToggleHouseBanCard("Sol Ring".to_owned()),
    );

    let state = app.world().resource::<G143AnalyticsHoverState>();
    let diff = state.rule0_diff.as_ref().expect("rule0 diff present");
    assert!(diff.added_bans.iter().any(|c| c == "sol ring"));
    assert!(state.rule0_summary_line.is_ascii());
    let expected_badge = if state.starter_floor_safe {
        "[STARTERS SAFE]"
    } else {
        "[CHECK STARTERS]"
    };

    let pill_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<Rule0BanSolRingPillMarker>, With<Node>)>();
        let e = q.single(app.world()).expect("ban sol ring pill");
        collect_subtree_texts_checked(app.world(), e)
    };
    assert_eq!(pill_texts, vec!["Ban Sol Ring: ON".to_owned()]);

    let banner_texts = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, (With<G143Rule0DiffBannerMarker>, With<Node>)>();
        let e = q.single(app.world()).expect("rule0 diff banner");
        collect_subtree_texts_checked(app.world(), e)
    };
    assert!(banner_texts.iter().all(|t| t.is_ascii()));
    assert!(
        banner_texts.iter().any(|t| t == expected_badge),
        "expected {expected_badge} in {banner_texts:?}"
    );
    assert!(
        banner_texts
            .iter()
            .any(|t| t.to_ascii_lowercase().contains("sol ring") || t.contains("ban")),
        "expected Sol Ring ban diff in {banner_texts:?}"
    );

    // Click again to remove the preview ban cleanly.
    click_action(
        &mut app,
        ArenaButtonAction::Rule0ToggleHouseBanCard("Sol Ring".to_owned()),
    );
    let restored = app.world().resource::<G143AnalyticsHoverState>();
    assert!(
        !restored
            .rule0_diff
            .as_ref()
            .expect("restored diff")
            .added_bans
            .iter()
            .any(|c| c == "sol ring")
    );
}
