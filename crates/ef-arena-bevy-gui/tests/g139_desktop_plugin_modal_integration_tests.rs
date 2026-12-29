//! Headless Bevy `0.20.1` integration tests confirming `ModalParityPlugin` is mounted live
//! in `ArenaBevyGuiPlugin` with mutual exclusion, Escape close-all, live overlay sync,
//! and zero `B0004` hierarchy violations.

#![forbid(unsafe_code)]

use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::world::World;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::ui::{Display, Node};
use ef_arena_bevy_gui::modal_parity_panels::{
    ModalParityAction, ModalParityModesPanelMarker, ModalParityOverlayRootMarker,
    ModalParityPoliticsPanelMarker, ModalParityReplayPanelMarker, ModalParityRootMarker,
    ModalParityTab,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, DEFAULT_POD_SEED, DesktopModalParityState, build_headless_arena_app,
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

#[test]
fn desktop_plugin_mounts_modal_parity_overlay_mutually_exclusively_with_escape() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    // Starts closed: overlay root present with Display::None and zero rendered modal nodes.
    let root_node = app
        .world_mut()
        .query_filtered::<&Node, bevy::ecs::query::With<ModalParityOverlayRootMarker>>()
        .single(app.world())
        .expect("ModalParityOverlayRootMarker mounted by ArenaBevyGuiPlugin");
    assert_eq!(root_node.display, Display::None);
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityRootMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_zero_b0004(app.world());

    // Open Modes -> overlay visible, strictly 1 panel.
    app.world_mut()
        .write_message(ModalParityAction::ToggleModal(ModalParityTab::Modes));
    app.update();
    app.update();
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .open_modal_count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityModesPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityPoliticsPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_zero_b0004(app.world());

    // Switch to Politics -> replaces Modes (still strictly 1 panel).
    app.world_mut()
        .write_message(ModalParityAction::OpenModal(ModalParityTab::Politics));
    app.update();
    app.update();
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityModesPanelMarker>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityPoliticsPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_zero_b0004(app.world());

    // Switch to Replay and update state -> still strictly 1 panel.
    app.world_mut()
        .write_message(ModalParityAction::OpenModal(ModalParityTab::Replay));
    app.world_mut()
        .write_message(ModalParityAction::ReplayStepNext);
    app.update();
    app.update();
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .turn_label(),
        "T2"
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityReplayPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_zero_b0004(app.world());

    // Escape closes all parity modals cleanly.
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::Escape);
    app.insert_resource(keys);
    app.update();
    app.update();
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        None
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityRootMarker>()
            .iter(app.world())
            .count(),
        0
    );
    let root_node_after = app
        .world_mut()
        .query_filtered::<&Node, bevy::ecs::query::With<ModalParityOverlayRootMarker>>()
        .single(app.world())
        .expect("ModalParityOverlayRootMarker");
    assert_eq!(root_node_after.display, Display::None);
    assert_zero_b0004(app.world());
}
