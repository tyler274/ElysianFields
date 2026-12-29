//! Headless Bevy `0.20.1` click-simulation tests for interactive inner action buttons
//! inside the Desktop `Modes`, `Politics`, and `Replay` modal parity panels.

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::query::With;
use bevy::ecs::world::World;
use bevy::ui::widget::Text;
use bevy::ui::{Node, Pressed};
use ef_arena_bevy_gui::modal_parity_panels::{
    ModalParityAction, ModalParityInnerButtonMarker, ModalParityRootMarker, ModalParityTab,
    ModalParityToggleButtonMarker, ReplayPlaybackSpeed, WeatherWetnessTier,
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

fn click_toggle(app: &mut App, tab: ModalParityTab) {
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
    app.world_mut().entity_mut(entity).remove::<Pressed>();
    app.update();
}

fn click_inner(app: &mut App, action: ModalParityAction) {
    let entity = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &ModalParityInnerButtonMarker)>();
        q.iter(world)
            .find(|(_, m)| m.0 == action)
            .map(|(e, _)| e)
            .unwrap_or_else(|| panic!("inner button missing for {action:?}"))
    };
    app.world_mut().entity_mut(entity).insert(Pressed);
    app.update();
    if app.world().get_entity(entity).is_ok() {
        app.world_mut().entity_mut(entity).remove::<Pressed>();
    }
    app.update();
}

fn assert_all_texts_ascii(world: &mut World) {
    let root = world
        .query_filtered::<Entity, With<ModalParityRootMarker>>()
        .single(world)
        .expect("ModalParityRootMarker");
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if let Some(t) = world.get::<Text>(cur) {
            assert!(t.0.is_ascii(), "non-ASCII modal parity text: {:?}", t.0);
        }
        if let Some(children) = world.get::<Children>(cur) {
            for ch in children.iter() {
                stack.push(*ch);
            }
        }
    }
}

#[test]
fn modes_inner_controls_click_cleanly_with_zero_b0004() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    click_toggle(&mut app, ModalParityTab::Modes);
    assert_zero_b0004(app.world());
    assert_all_texts_ascii(app.world_mut());

    click_inner(&mut app, ModalParityAction::DraftAdvancePick);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .modes
            .draft_code(),
        "P1P2"
    );

    click_inner(&mut app, ModalParityAction::DraftReset);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .modes
            .draft_code(),
        "P1P1"
    );

    click_inner(&mut app, ModalParityAction::StoryNextChapter);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .modes
            .story_chapter,
        2
    );

    click_inner(&mut app, ModalParityAction::WeatherStrikeLightning);
    {
        let state = app.world().resource::<DesktopModalParityState>();
        assert_eq!(state.modes.wetness_tier, WeatherWetnessTier::Storm);
        assert_eq!(state.modes.thunder_distance_m, 686);
        assert_eq!(state.modes.thunder_delay_ms(), 2_000);
    }
    assert_zero_b0004(app.world());
}

#[test]
fn politics_and_replay_inner_controls_click_cleanly_with_zero_b0004() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::SoloVsBots {
        player_name: "Stelle".to_owned(),
        deck_id: "astral-express".to_owned(),
        seed: DEFAULT_POD_SEED,
    });
    app.update();

    // Politics panel buttons.
    click_toggle(&mut app, ModalParityTab::Politics);
    assert_zero_b0004(app.world());
    assert_all_texts_ascii(app.world_mut());

    click_inner(&mut app, ModalParityAction::PoliticsAddTruce);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining[0],
        2
    );
    click_inner(&mut app, ModalParityAction::PoliticsTickTruceTurn);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining[0],
        1
    );
    click_inner(&mut app, ModalParityAction::PoliticsToggleGoad { seat: 0 });
    assert!(
        app.world()
            .resource::<DesktopModalParityState>()
            .politics
            .goaded_seats[0]
    );
    click_inner(&mut app, ModalParityAction::PoliticsTransferCrownNext);
    {
        let state = app.world().resource::<DesktopModalParityState>();
        assert_eq!(state.politics.monarch_holder, Some(0));
        assert_eq!(state.politics.active_monarch_count(), 1);
    }
    click_inner(&mut app, ModalParityAction::PoliticsTransferCrownNext);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .politics
            .monarch_holder,
        Some(1)
    );
    click_inner(&mut app, ModalParityAction::PoliticsToggleAnteEscrow);
    {
        let state = app.world().resource::<DesktopModalParityState>();
        assert!(state.politics.ante_escrow_enabled);
        assert!(!state.politics.can_wager_card(true));
    }
    assert_zero_b0004(app.world());

    // Replay panel buttons.
    click_toggle(&mut app, ModalParityTab::Replay);
    assert_zero_b0004(app.world());
    assert_all_texts_ascii(app.world_mut());

    click_inner(&mut app, ModalParityAction::ReplayStepNext);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .turn_label(),
        "T2"
    );
    click_inner(&mut app, ModalParityAction::ReplayStepBack);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .turn_label(),
        "T1"
    );
    click_inner(&mut app, ModalParityAction::ReplayTogglePlaying);
    assert!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .playing
    );
    click_inner(&mut app, ModalParityAction::ReplayCycleSpeed);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .speed,
        ReplayPlaybackSpeed::X2
    );
    assert_zero_b0004(app.world());
}
