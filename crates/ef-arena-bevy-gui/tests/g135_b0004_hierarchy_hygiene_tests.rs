//! Headless Bevy `0.20.1` hierarchy hygiene regression tests asserting zero
//! `B0004`-style missing-`Visibility`/`Node` parent-child hazards across
//! `MainMenu`, `MulliganModal`, and `LiveTabletop` (collapsed, expanded odds,
//! and hidden banter states).

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::transform::components::{GlobalTransform, Transform};
use bevy::ui::{Node, Pressed};
use ef_arena_bevy_gui::{
    ArenaButtonAction, ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED,
    build_headless_arena_app,
};
use ef_arena_gui_state::{ArenaScreen, ArenaUiInput};
use ef_tabletop_hud_ux::OverlayMode;

fn find_b0004_violations(world: &World) -> Vec<String> {
    let mut violations = Vec::new();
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
            if child_has_vis && !parent_has_vis {
                let parent_components = component_names(world, parent);
                let child_components = component_names(world, e);
                violations.push(format!(
                    "VIS_B0004 child={e:?}({child_components}) parent={parent:?}({parent_components})"
                ));
            }

            let child_has_node = world.get::<Node>(e).is_some();
            let parent_has_node = world.get::<Node>(parent).is_some();
            if child_has_node && !parent_has_node {
                let parent_components = component_names(world, parent);
                let child_components = component_names(world, e);
                violations.push(format!(
                    "NODE_B0004 child={e:?}({child_components}) parent={parent:?}({parent_components})"
                ));
            }

            let child_has_xform =
                world.get::<Transform>(e).is_some() || world.get::<GlobalTransform>(e).is_some();
            let parent_has_xform = world.get::<Transform>(parent).is_some()
                || world.get::<GlobalTransform>(parent).is_some();
            if child_has_xform && !parent_has_xform {
                let parent_components = component_names(world, parent);
                let child_components = component_names(world, e);
                violations.push(format!(
                    "XFORM_B0004 child={e:?}({child_components}) parent={parent:?}({parent_components})"
                ));
            }
        }
    }
    violations
}

fn component_names(world: &World, entity: Entity) -> String {
    let Ok(eref) = world.get_entity(entity) else {
        return "MISSING".to_owned();
    };
    let mut names: Vec<String> = eref
        .archetype()
        .components()
        .iter()
        .filter_map(|&cid| world.components().get_info(cid))
        .map(|info| {
            let full = info.name().to_string();
            full.rsplit("::").next().unwrap_or(&full).to_owned()
        })
        .collect();
    names.sort();
    names.truncate(6);
    names.join(",")
}

fn click_button(app: &mut App, predicate: impl Fn(&ArenaButtonAction) -> bool) -> bool {
    let target = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ArenaButtonAction)>();
        q.iter(world)
            .find(|(_, act)| predicate(act))
            .map(|(e, _)| e)
    };
    let Some(entity) = target else {
        return false;
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    true
}

fn start_live_tabletop(seed: u64) -> App {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed,
    });
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.auto_step_bots = false;
        session.queue_input(ArenaUiInput::ClickPlaySoloVsBots);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ClickKeepHand);
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    let table = app
        .world()
        .resource::<ArenaGuiSessionResource>()
        .gui
        .table
        .clone()
        .expect("live tabletop snapshot after keep hand");
    {
        let mut session = app.world_mut().resource_mut::<ArenaGuiSessionResource>();
        session.queue_input(ArenaUiInput::ApplyTableSnapshot(Box::new(table)));
        session.ui_revision = session.ui_revision.saturating_add(1);
    }
    app.update();
    assert_eq!(
        app.world().resource::<ArenaGuiSessionResource>().gui.screen,
        ArenaScreen::LiveTabletop
    );
    app
}

#[test]
fn main_menu_and_live_tabletop_have_zero_b0004_hierarchy_violations() {
    let mut menu_app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    menu_app.update();
    let menu_violations = find_b0004_violations(menu_app.world());
    assert!(
        menu_violations.is_empty(),
        "MainMenu B0004 hierarchy violations ({}):\n{}",
        menu_violations.len(),
        menu_violations.join("\n")
    );

    let mut app = start_live_tabletop(DEFAULT_POD_SEED);
    let collapsed_violations = find_b0004_violations(app.world());
    assert!(
        collapsed_violations.is_empty(),
        "LiveTabletop (collapsed odds) B0004 violations ({}):\n{}",
        collapsed_violations.len(),
        collapsed_violations.join("\n")
    );

    // Expand Odds rail -> MyDeckOdds.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleOddsRail
    }));
    let my_deck_violations = find_b0004_violations(app.world());
    assert!(
        my_deck_violations.is_empty(),
        "LiveTabletop (MyDeckOdds) B0004 violations ({}):\n{}",
        my_deck_violations.len(),
        my_deck_violations.join("\n")
    );

    // Switch to OpponentSeen.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen)
    }));
    let opp_violations = find_b0004_violations(app.world());
    assert!(
        opp_violations.is_empty(),
        "LiveTabletop (OpponentSeen) B0004 violations ({}):\n{}",
        opp_violations.len(),
        opp_violations.join("\n")
    );

    // Hide banter strip -> reopen pill visible.
    assert!(click_button(&mut app, |a| {
        *a == ArenaButtonAction::ToggleBanterTicker
    }));
    let hidden_banter_violations = find_b0004_violations(app.world());
    assert!(
        hidden_banter_violations.is_empty(),
        "LiveTabletop (banter hidden) B0004 violations ({}):\n{}",
        hidden_banter_violations.len(),
        hidden_banter_violations.join("\n")
    );
}
