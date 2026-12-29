//! Headless Bevy `0.20.1` UI tests for the `LiveTabletop` Auto-Pass / Full Control
//! status badge and `G126LiveSettingsAutopassState` live refresh wiring.

#![forbid(unsafe_code)]

use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Overflow, Pressed};
use ef_arena_bevy_gui::g73_suite::ArenaFullSuiteResource;
use ef_arena_bevy_gui::g76_ux::G76UxResource;
use ef_arena_bevy_gui::ui::{AutoPassHudBadgeMarker, TopToolbarMarker};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    UpdateG126LiveSettingsCommand, build_headless_arena_app, format_autopass_hud_badge,
};
use ef_arena_gui_state::ArenaScreen;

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

fn collect_subtree_texts(world: &World, root: Entity) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if let Some(txt) = world.get::<Text>(cur) {
            out.push(txt.0.clone());
        }
        if let Some(children) = world.get::<Children>(cur) {
            for ch in children.iter() {
                stack.push(*ch);
            }
        }
    }
    out
}

fn badge_text(app: &mut bevy::app::App) -> String {
    let (entity, node) = app
        .world_mut()
        .query_filtered::<(Entity, &Node), With<AutoPassHudBadgeMarker>>()
        .single(app.world())
        .expect("AutoPassHudBadgeMarker");
    assert_eq!(node.overflow, Overflow::clip());
    let texts = collect_subtree_texts(app.world(), entity);
    assert_eq!(texts.len(), 1, "expected single badge label: {texts:?}");
    assert!(texts[0].is_ascii(), "badge label must be pure ASCII");
    texts.into_iter().next().expect("label present")
}

fn bump_ui_revision(app: &mut bevy::app::App) {
    let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
    session.ui_revision = session.ui_revision.saturating_add(1);
}

#[test]
fn autopass_badge_formatter_enforces_full_control_precedence() {
    assert_eq!(format_autopass_hud_badge(true, false), "Auto-Pass: ON");
    assert_eq!(format_autopass_hud_badge(false, false), "Auto-Pass: OFF");
    assert_eq!(
        format_autopass_hud_badge(true, true),
        "Full Control / Manual"
    );
    assert_eq!(
        format_autopass_hud_badge(false, true),
        "Full Control / Manual"
    );
}

#[test]
fn live_tabletop_autopass_badge_tracks_suite_g76_and_g126_with_zero_b0004() {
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
    assert_zero_b0004(app.world());

    let toolbar_node = app
        .world_mut()
        .query_filtered::<&Node, With<TopToolbarMarker>>()
        .single(app.world())
        .expect("TopToolbarMarker");
    assert_eq!(toolbar_node.overflow, Overflow::clip());
    assert_eq!(badge_text(&mut app), "Auto-Pass: ON");

    // Disable smart auto-pass on local seat -> Auto-Pass: OFF.
    let local_seat = app.world().resource::<ArenaGuiSessionResource>().local_seat;
    app.world_mut()
        .resource_mut::<ArenaFullSuiteResource>()
        .toggle_auto_pass_when_no_legal_moves(local_seat);
    bump_ui_revision(&mut app);
    app.update();
    assert_eq!(badge_text(&mut app), "Auto-Pass: OFF");
    assert_zero_b0004(app.world());

    // Toggle G76 Full Control ON -> Full Control / Manual.
    app.world_mut()
        .resource_mut::<G76UxResource>()
        .toggle_full_control();
    bump_ui_revision(&mut app);
    app.update();
    assert_eq!(badge_text(&mut app), "Full Control / Manual");

    // Turn G76 Full Control OFF -> returns to Auto-Pass: OFF.
    app.world_mut()
        .resource_mut::<G76UxResource>()
        .toggle_full_control();
    bump_ui_revision(&mut app);
    app.update();
    assert_eq!(badge_text(&mut app), "Auto-Pass: OFF");

    // Re-enable suite Auto-Pass -> Auto-Pass: ON.
    app.world_mut()
        .resource_mut::<ArenaFullSuiteResource>()
        .toggle_auto_pass_when_no_legal_moves(local_seat);
    bump_ui_revision(&mut app);
    app.update();
    assert_eq!(badge_text(&mut app), "Auto-Pass: ON");

    // G126 live command setting full_control_hold refreshes badge automatically without manual bump.
    app.world_mut()
        .write_message(UpdateG126LiveSettingsCommand {
            full_control_hold: Some(true),
            ..UpdateG126LiveSettingsCommand::default()
        });
    app.update();
    app.update();
    assert_eq!(badge_text(&mut app), "Full Control / Manual");
    assert_zero_b0004(app.world());

    // Clearing G126 full_control_hold restores Auto-Pass: ON automatically.
    app.world_mut()
        .write_message(UpdateG126LiveSettingsCommand {
            autopass_enabled: Some(true),
            full_control_hold: Some(false),
            ..UpdateG126LiveSettingsCommand::default()
        });
    app.update();
    app.update();
    assert_eq!(badge_text(&mut app), "Auto-Pass: ON");
    assert_zero_b0004(app.world());
}
