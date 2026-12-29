//! Headless Bevy `0.20.1` parity tests covering the three verified modal contracts:
//! `Modes` (`Draft/Story/Weather`), `Politics` (`Truce/Goad/Monarch/Ante`), and
//! `Replay` (`T1..=T8`), including zero `B0004` hierarchy violations.

#![forbid(unsafe_code)]

use bevy::app::App;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, Visibility};
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::system::{Commands, Res};
use bevy::ecs::world::World;
use bevy::ui::Node;
use bevy::ui::widget::Text;
use ef_arena_bevy_gui::{
    DRAFT_PACK_COUNT, DRAFT_PICKS_PER_PACK, DesktopModalParityState, ModalParityHeaderMarker,
    ModalParityModesPanelMarker, ModalParityPoliticsPanelMarker, ModalParityRedactedBadgeMarker,
    ModalParityReplayPanelMarker, ModalParityRootMarker, ModalParitySpoilerBadgeMarker,
    ModalParityStarterProtectionBadgeMarker, ModalParityTab, ReplayPlaybackSpeed,
    STORY_CHAPTER_COUNT, WeatherWetnessTier, spawn_modal_parity_panel, thunder_delay_ms_pure,
};

fn collect_all_texts(world: &mut World) -> Vec<String> {
    world
        .query::<&Text>()
        .iter(world)
        .map(|t| t.0.clone())
        .collect()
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

fn spawn_root_system(mut commands: Commands, state: Res<DesktopModalParityState>) {
    commands
        .spawn((ModalParityHeaderMarker, Node::default()))
        .with_children(|root| {
            spawn_modal_parity_panel(root, &state);
        });
}

fn spawn_panel_app(state: DesktopModalParityState) -> App {
    let mut app = App::new();
    app.insert_resource(state);
    app.add_systems(bevy::app::Startup, spawn_root_system);
    app.update();
    app
}

#[test]
fn modes_modal_covers_draft_rollover_story_firewall_and_thunder_delay() {
    let mut state = DesktopModalParityState {
        active_tab: ModalParityTab::Modes,
        ..Default::default()
    };
    assert_eq!(state.modes.draft_code(), "P1P1");
    assert_eq!(thunder_delay_ms_pure(0), 0);
    assert_eq!(thunder_delay_ms_pure(343), 1_000);
    assert_eq!(thunder_delay_ms_pure(686), 2_000);
    assert_eq!(thunder_delay_ms_pure(85), 247);

    // Advance all 3 * 15 = 45 picks and confirm rollover ends at P3P15 complete.
    let total_picks = usize::from(DRAFT_PACK_COUNT) * usize::from(DRAFT_PICKS_PER_PACK);
    for _ in 0..(total_picks - 1) {
        state.modes.advance_draft_pick();
        assert!(!state.modes.draft_complete);
    }
    assert_eq!(state.modes.draft_code(), "P3P15");
    state.modes.advance_draft_pick();
    assert!(state.modes.draft_complete);
    assert_eq!(state.modes.draft_code(), "P3P15");

    state.modes.set_story_chapter(99);
    assert_eq!(state.modes.story_chapter, STORY_CHAPTER_COUNT);
    state.modes.wetness_tier = WeatherWetnessTier::Storm;
    state.modes.thunder_distance_m = 686;

    let mut app = spawn_panel_app(state);
    assert_zero_b0004_violations(app.world());
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityRootMarker>()
            .iter(app.world())
            .count(),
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
            .query::<&ModalParitySpoilerBadgeMarker>()
            .iter(app.world())
            .count(),
        1
    );

    let texts = collect_all_texts(app.world_mut());
    for t in &texts {
        assert!(t.is_ascii(), "non-ASCII Modes modal text: {t:?}");
    }
    let joined = texts.join("\n");
    assert!(joined.contains("P3P15"));
    assert!(joined.contains("Chapter 6/6"));
    assert!(joined.contains("Spoiler Firewall: Active"));
    assert!(joined.contains("Storm"));
    assert!(joined.contains("2000 ms"));
}

#[test]
fn politics_modal_enforces_truce_expiry_goad_single_monarch_and_starter_protection() {
    let mut state = DesktopModalParityState {
        active_tab: ModalParityTab::Politics,
        ..Default::default()
    };
    state.politics.set_truce(0, 2);
    state.politics.set_truce(1, 1);
    state.politics.set_goaded(2, true);
    assert!(state.politics.transfer_monarch(1));
    assert_eq!(state.politics.active_monarch_count(), 1);
    assert!(state.politics.transfer_monarch(3));
    assert_eq!(state.politics.monarch_holder, Some(3));
    assert_eq!(state.politics.active_monarch_count(), 1);
    assert!(!state.politics.transfer_monarch(9));

    state.politics.tick_truce_turn();
    assert_eq!(state.politics.truce_turns_remaining[0], 1);
    assert_eq!(state.politics.truce_turns_remaining[1], 0);
    state.politics.tick_truce_turn();
    assert_eq!(state.politics.truce_turns_remaining[0], 0);

    state.politics.set_ante_escrow_enabled(true);
    assert!(!state.politics.can_wager_card(true));
    assert!(state.politics.can_wager_card(false));

    let mut app = spawn_panel_app(state);
    assert_zero_b0004_violations(app.world());
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityPoliticsPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityStarterProtectionBadgeMarker>()
            .iter(app.world())
            .count(),
        1
    );

    let texts = collect_all_texts(app.world_mut());
    for t in &texts {
        assert!(t.is_ascii(), "non-ASCII Politics modal text: {t:?}");
    }
    let joined = texts.join("\n");
    assert!(joined.contains("Monarch: P4 (1/1 Active)"));
    assert!(joined.contains("Expired"));
    assert!(joined.contains("Goaded"));
    assert!(joined.contains("Ante Escrow: ON"));
    assert!(joined.contains("Starter Decks Protected"));
}

#[test]
fn replay_modal_enforces_monotonic_scrubber_redaction_and_speed_cycle() {
    let mut state = DesktopModalParityState {
        active_tab: ModalParityTab::Replay,
        ..Default::default()
    };
    assert_eq!(state.replay.turn_label(), "T1");
    assert_eq!(state.replay.transport_label(), "Play");
    assert_eq!(state.replay.speed, ReplayPlaybackSpeed::X1);

    assert!(state.replay.toggle_playing());
    assert_eq!(state.replay.transport_label(), "Pause");
    assert_eq!(state.replay.cycle_speed(), ReplayPlaybackSpeed::X2);
    assert_eq!(state.replay.cycle_speed(), ReplayPlaybackSpeed::X4);
    assert_eq!(state.replay.speed.multiplier(), 4);

    state.replay.set_turn(0);
    assert_eq!(state.replay.turn_label(), "T1");
    state.replay.set_turn(99);
    assert_eq!(state.replay.turn_label(), "T8");
    state.replay.step_forward();
    assert!(!state.replay.playing);
    assert_eq!(state.replay.turn_label(), "T8");

    let mut app = spawn_panel_app(state);
    assert_zero_b0004_violations(app.world());
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityReplayPanelMarker>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&ModalParityRedactedBadgeMarker>()
            .iter(app.world())
            .count(),
        1
    );

    let texts = collect_all_texts(app.world_mut());
    for t in &texts {
        assert!(t.is_ascii(), "non-ASCII Replay modal text: {t:?}");
    }
    let joined = texts.join("\n");
    assert!(joined.contains("T8 / T8"));
    assert!(joined.contains("4x"));
    assert!(joined.contains("Hidden Info Redacted"));
}
