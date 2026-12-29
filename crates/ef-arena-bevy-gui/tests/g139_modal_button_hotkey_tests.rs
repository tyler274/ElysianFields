//! Headless Bevy `0.20.1` tests for the non-overlapping `Modes [F7]`, `Politics [F8]`,
//! and `Replay [F9]` toggle bar and hotkey wiring driving `ModalParityAction`.

#![forbid(unsafe_code)]

use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::ui::widget::Text;
use bevy::ui::{Display, Node, Pressed, Val};
use ef_arena_bevy_gui::modal_parity_panels::{
    ModalParityModesPanelMarker, ModalParityOverlayRootMarker, ModalParityPoliticsPanelMarker,
    ModalParityReplayPanelMarker, ModalParityRootMarker, ModalParityTab,
    ModalParityToggleBarMarker, ModalParityToggleButtonMarker,
};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, DEFAULT_POD_SEED, DesktopModalParityState,
    build_headless_arena_app,
};
use ef_arena_gui_state::ArenaScreen;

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

fn press_key(app: &mut bevy::app::App, key: KeyCode) {
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(key);
    app.insert_resource(keys);
    app.update();
    // Clear key after 1 tick so just_pressed fires exactly once, matching real keyboard input.
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.update();
}

fn click_toggle(app: &mut bevy::app::App, tab: ModalParityTab) {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ModalParityToggleButtonMarker)>();
        q.iter(world)
            .find(|(_, m)| m.0 == tab)
            .map(|(e, _)| e)
            .expect("toggle button entity")
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    app.update();
    // Remove Pressed so subsequent clicks fire Added<Pressed> cleanly.
    app.world_mut().entity_mut(entity).remove::<Pressed>();
    app.update();
}

#[test]
fn toggle_bar_spawns_three_compact_buttons_with_zero_b0004_and_1440x900_fit() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();
    assert_zero_b0004(app.world());

    let (bar_entity, bar_node) = app
        .world_mut()
        .query_filtered::<(Entity, &Node), With<ModalParityToggleBarMarker>>()
        .single(app.world())
        .expect("ModalParityToggleBarMarker");
    let bar_top = px(bar_node.top);
    let bar_height = px(bar_node.height);
    let bar_left = px(bar_node.left);
    assert_eq!(bar_node.display, Display::None);
    assert!((0.0..1440.0).contains(&bar_left));
    assert!(bar_top >= 0.0 && bar_top + bar_height <= 900.0);
    assert!(bar_height > 0.0);

    let overlay_node = app
        .world_mut()
        .query_filtered::<&Node, With<ModalParityOverlayRootMarker>>()
        .single(app.world())
        .expect("ModalParityOverlayRootMarker");
    let overlay_top = px(overlay_node.top);
    let overlay_width = px(overlay_node.width);
    assert!(
        bar_top + bar_height <= overlay_top,
        "toggle bar bottom ({}) must sit strictly above modal overlay top ({overlay_top})",
        bar_top + bar_height
    );
    assert!(px(overlay_node.left) + overlay_width <= 1440.0);
    assert_eq!(overlay_node.display, Display::None);

    let texts = collect_subtree_texts(app.world(), bar_entity);
    for expected in ["Modes [F7]", "Politics [F8]", "Replay [F9]"] {
        assert!(
            texts.iter().any(|t| t == expected),
            "missing toggle label {expected:?} in {texts:?}"
        );
    }
    for t in &texts {
        assert!(t.is_ascii(), "non-ASCII toggle bar text: {t:?}");
    }
}

#[test]
fn clicking_toggle_buttons_and_pressing_f7_f8_f9_escape_enforces_mutual_exclusion() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    // Click Modes button.
    click_toggle(&mut app, ModalParityTab::Modes);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Modes)
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityModesPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_zero_b0004(app.world());

    // Click Politics button -> switches mutually exclusively.
    click_toggle(&mut app, ModalParityTab::Politics);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Politics)
    );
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

    // Press F9 -> switches to Replay.
    press_key(&mut app, KeyCode::F9);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Replay)
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityReplayPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );

    // Press F7 twice -> opens Modes then toggles closed.
    press_key(&mut app, KeyCode::F7);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Modes)
    );
    press_key(&mut app, KeyCode::F7);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        None
    );

    // Press F8 -> opens Politics; Escape closes all.
    press_key(&mut app, KeyCode::F8);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Politics)
    );
    press_key(&mut app, KeyCode::Escape);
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
    assert_zero_b0004(app.world());
}

#[test]
fn toggle_bar_and_overlay_reposition_per_screen_to_clear_pass14_overlaps() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    let assert_layout =
        |app: &mut bevy::app::App, expected_bar_display: Display, bar_top: f32, ov_top: f32| {
            let bar = app
                .world_mut()
                .query_filtered::<&Node, With<ModalParityToggleBarMarker>>()
                .single(app.world())
                .expect("ModalParityToggleBarMarker");
            assert_eq!(bar.display, expected_bar_display);
            assert_eq!(px(bar.left), 12.0);
            assert_eq!(px(bar.top), bar_top);

            let ov = app
                .world_mut()
                .query_filtered::<&Node, With<ModalParityOverlayRootMarker>>()
                .single(app.world())
                .expect("ModalParityOverlayRootMarker");
            assert_eq!(px(ov.left), 12.0);
            assert_eq!(px(ov.top), ov_top);
        };

    // MainMenu: bar hidden to clear ELYSIAN FIELDS watermark; F7 hotkey still opens overlay at y=74.
    assert_layout(&mut app, Display::None, 46.0, 74.0);
    press_key(&mut app, KeyCode::F7);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Modes)
    );
    let main_menu_ov_display = app
        .world_mut()
        .query_filtered::<&Node, With<ModalParityOverlayRootMarker>>()
        .single(app.world())
        .expect("ModalParityOverlayRootMarker")
        .display;
    assert_eq!(main_menu_ov_display, Display::Flex);
    press_key(&mut app, KeyCode::Escape);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        None
    );
    assert_zero_b0004(app.world());

    // LiveTabletop: shifted below banter ticker (y=86), overlay at y=114.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::LiveTabletop;
    app.update();
    assert_layout(&mut app, Display::Flex, 86.0, 114.0);
    assert_zero_b0004(app.world());

    // Deckbuilder: bar hidden to clear Save Deck; F7 hotkey still opens overlay at y=74.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::Deckbuilder;
    app.update();
    assert_layout(&mut app, Display::None, 46.0, 74.0);
    press_key(&mut app, KeyCode::F7);
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        Some(ModalParityTab::Modes)
    );
    let ov_display = app
        .world_mut()
        .query_filtered::<&Node, With<ModalParityOverlayRootMarker>>()
        .single(app.world())
        .expect("ModalParityOverlayRootMarker")
        .display;
    assert_eq!(ov_display, Display::Flex);
    press_key(&mut app, KeyCode::Escape);

    // MultiplayerLobby & MulliganModal: bar hidden to clear Lobby header / mulligan modal.
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::MultiplayerLobby;
    app.update();
    assert_layout(&mut app, Display::None, 46.0, 74.0);
    app.world_mut()
        .resource_mut::<ArenaGuiSessionResource>()
        .gui
        .screen = ArenaScreen::MulliganModal;
    app.update();
    assert_layout(&mut app, Display::None, 46.0, 74.0);
    assert_zero_b0004(app.world());
}
