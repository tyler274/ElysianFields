//! Headless Bevy `0.20.1` tests for interactive `ModalParityAction` message wiring,
//! mutual exclusion (`<= 1` open modal), state transitions, and zero `B0004` hierarchy violations.

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::system::{Commands, Res};
use bevy::ecs::world::World;
use bevy::ui::Node;
use ef_arena_bevy_gui::{
    DRAFT_PACK_COUNT, DRAFT_PICKS_PER_PACK, DesktopModalParityState, ModalParityAction,
    ModalParityHeaderMarker, ModalParityModesPanelMarker, ModalParityPlugin,
    ModalParityPoliticsPanelMarker, ModalParityReplayPanelMarker, ModalParityRootMarker,
    ModalParityTab, ReplayPlaybackSpeed, STORY_CHAPTER_COUNT, WeatherWetnessTier,
    spawn_open_modal_parity_panel,
};

fn send_action(app: &mut App, action: ModalParityAction) {
    app.world_mut().write_message(action);
    app.update();
}

fn spawn_open_root(mut commands: Commands, state: Res<DesktopModalParityState>) {
    commands
        .spawn((ModalParityHeaderMarker, Node::default()))
        .with_children(|root| {
            spawn_open_modal_parity_panel(root, &state);
        });
}

fn assert_zero_b0004_violations(world: &World) {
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
                "VIS_B0004 violation: child={e:?} parent={parent:?}"
            );
            let child_has_node = world.get::<Node>(e).is_some();
            let parent_has_node = world.get::<Node>(parent).is_some();
            assert!(
                !child_has_node || parent_has_node,
                "NODE_B0004 violation: child={e:?} parent={parent:?}"
            );
        }
    }
}

#[test]
fn modal_mutual_exclusion_and_escape_close_all_work_cleanly() {
    let mut app = App::new();
    app.add_plugins(ModalParityPlugin);
    app.update();

    let state = app.world().resource::<DesktopModalParityState>();
    assert_eq!(state.open_modal, None);
    assert_eq!(state.open_modal_count(), 0);

    // Open Modes -> strictly 1 open.
    send_action(
        &mut app,
        ModalParityAction::OpenModal(ModalParityTab::Modes),
    );
    let state = app.world().resource::<DesktopModalParityState>();
    assert_eq!(state.open_modal, Some(ModalParityTab::Modes));
    assert_eq!(state.open_modal_count(), 1);

    // Toggle Politics -> replaces Modes (still strictly 1 open).
    send_action(
        &mut app,
        ModalParityAction::ToggleModal(ModalParityTab::Politics),
    );
    let state = app.world().resource::<DesktopModalParityState>();
    assert_eq!(state.open_modal, Some(ModalParityTab::Politics));
    assert_eq!(state.active_tab, ModalParityTab::Politics);
    assert_eq!(state.open_modal_count(), 1);

    // Toggle Politics again -> closes cleanly.
    send_action(
        &mut app,
        ModalParityAction::ToggleModal(ModalParityTab::Politics),
    );
    assert_eq!(
        app.world().resource::<DesktopModalParityState>().open_modal,
        None
    );

    // Open Replay, verify zero B0004 when spawning open panel, then CloseAllModals clears.
    send_action(
        &mut app,
        ModalParityAction::OpenModal(ModalParityTab::Replay),
    );
    let mut render_app = App::new();
    render_app.insert_resource(app.world().resource::<DesktopModalParityState>().clone());
    render_app.add_systems(bevy::app::Startup, spawn_open_root);
    render_app.update();
    assert_zero_b0004_violations(render_app.world());
    assert_eq!(
        render_app
            .world_mut()
            .query::<&ModalParityRootMarker>()
            .iter(render_app.world())
            .count(),
        1
    );
    assert_eq!(
        render_app
            .world_mut()
            .query::<&ModalParityReplayPanelMarker>()
            .iter(render_app.world())
            .count(),
        1
    );
    assert_eq!(
        render_app
            .world_mut()
            .query::<&ModalParityModesPanelMarker>()
            .iter(render_app.world())
            .count(),
        0
    );
    assert_eq!(
        render_app
            .world_mut()
            .query::<&ModalParityPoliticsPanelMarker>()
            .iter(render_app.world())
            .count(),
        0
    );

    send_action(&mut app, ModalParityAction::CloseAllModals);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .open_modal_count(),
        0
    );
}

#[test]
fn modes_politics_and_replay_actions_drive_all_state_transitions() {
    let mut app = App::new();
    app.add_plugins(ModalParityPlugin);
    app.update();

    // Modes: draft rollover, story chapter clamp, weather wetness & thunder delay.
    let total_picks = usize::from(DRAFT_PACK_COUNT) * usize::from(DRAFT_PICKS_PER_PACK);
    for _ in 0..total_picks {
        send_action(&mut app, ModalParityAction::DraftAdvancePick);
    }
    send_action(&mut app, ModalParityAction::StorySetChapter(42));
    send_action(
        &mut app,
        ModalParityAction::WeatherSetWetness(WeatherWetnessTier::Storm),
    );
    send_action(&mut app, ModalParityAction::WeatherSetDistanceMeters(686));
    {
        let state = app.world().resource::<DesktopModalParityState>();
        assert_eq!(state.modes.draft_code(), "P3P15");
        assert!(state.modes.draft_complete);
        assert_eq!(state.modes.story_chapter, STORY_CHAPTER_COUNT);
        assert!(state.modes.spoiler_firewall_active);
        assert_eq!(state.modes.wetness_tier, WeatherWetnessTier::Storm);
        assert_eq!(state.modes.thunder_delay_ms(), 2_000);
    }

    // Politics: truce create/tick/auto-expire, goad toggle, single Monarch, Ante protection.
    send_action(
        &mut app,
        ModalParityAction::PoliticsSetTruce { seat: 0, turns: 2 },
    );
    send_action(
        &mut app,
        ModalParityAction::PoliticsSetTruce { seat: 1, turns: 1 },
    );
    send_action(&mut app, ModalParityAction::PoliticsToggleGoad { seat: 2 });
    send_action(
        &mut app,
        ModalParityAction::PoliticsTransferMonarch { seat: 1 },
    );
    send_action(
        &mut app,
        ModalParityAction::PoliticsTransferMonarch { seat: 3 },
    );
    send_action(&mut app, ModalParityAction::PoliticsToggleAnteEscrow);
    send_action(&mut app, ModalParityAction::PoliticsTickTruceTurn);
    {
        let state = app.world().resource::<DesktopModalParityState>();
        assert_eq!(state.politics.truce_turns_remaining[0], 1);
        assert_eq!(state.politics.truce_turns_remaining[1], 0);
        assert!(state.politics.goaded_seats[2]);
        assert_eq!(state.politics.monarch_holder, Some(3));
        assert_eq!(state.politics.active_monarch_count(), 1);
        assert!(state.politics.ante_escrow_enabled);
        assert!(!state.politics.can_wager_card(true));
        assert!(state.politics.can_wager_card(false));
    }
    send_action(&mut app, ModalParityAction::PoliticsTickTruceTurn);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .politics
            .truce_turns_remaining[0],
        0
    );

    // Replay: step back/next, play/pause, speed cycle.
    send_action(&mut app, ModalParityAction::ReplayStepBack);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .turn_label(),
        "T1"
    );
    send_action(&mut app, ModalParityAction::ReplayStepNext);
    send_action(&mut app, ModalParityAction::ReplayStepNext);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .turn_label(),
        "T3"
    );
    send_action(&mut app, ModalParityAction::ReplayStepBack);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .turn_label(),
        "T2"
    );
    send_action(&mut app, ModalParityAction::ReplayPlay);
    assert!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .playing
    );
    send_action(&mut app, ModalParityAction::ReplayPause);
    assert!(
        !app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .playing
    );
    send_action(&mut app, ModalParityAction::ReplayTogglePlaying);
    assert!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .playing
    );
    send_action(&mut app, ModalParityAction::ReplayCycleSpeed);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .speed,
        ReplayPlaybackSpeed::X2
    );
    send_action(&mut app, ModalParityAction::ReplayCycleSpeed);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .speed,
        ReplayPlaybackSpeed::X4
    );
    send_action(&mut app, ModalParityAction::ReplayCycleSpeed);
    assert_eq!(
        app.world()
            .resource::<DesktopModalParityState>()
            .replay
            .speed,
        ReplayPlaybackSpeed::X1
    );
}
