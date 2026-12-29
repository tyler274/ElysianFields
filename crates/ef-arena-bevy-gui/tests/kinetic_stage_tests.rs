//! Offline integration tests for the live 3D kinetic menu stage and `CameraChoreographer` rig.

use std::fs;
use std::path::Path;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::message::Messages;
use bevy_kinetic_ui::{KineticThemeStyle, MenuTabId, UiSfxEvent};
use ef_arena_bevy_gui::{
    ArenaGuiLaunchConfig, CARD_FAN_COUNT, DesktopHubTab, DesktopModeHubResource,
    KineticMenuStagePlugin, KineticStyleSelection, MODE_MONOLITH_COUNT, MenuStageCameraState,
    MenuStageScreen, PLAY_MODES_DUTCH_ROLL_DEG, PLAY_MODES_PAINTERLY_ROLL_DEG, ReducedMotion,
    STAR_MOTE_COUNT, build_headless_arena_app, compute_stage_frame_state,
    compute_stage_transition_frame,
};
use ef_arena_gui_state::ArenaScreen;

fn step_until_settled(
    state: &mut MenuStageCameraState,
    style: KineticThemeStyle,
    dt: f32,
) -> usize {
    let mut ticks = 0;
    for _ in 0..180 {
        let frame = state.step_frame(style, false, dt);
        ticks += 1;
        assert!(
            frame.is_finite(),
            "frame must remain finite on tick {ticks}"
        );
        if frame.is_settled {
            break;
        }
    }
    ticks
}

#[test]
fn all_screen_transitions_converge_across_all_three_presets() {
    let dt = 1.0 / 60.0;
    for style in KineticThemeStyle::ALL {
        let mut state = MenuStageCameraState::new(style, false);
        assert!(state.last_frame.is_finite());

        let mut snapshots = Vec::new();
        for screen in [
            MenuStageScreen::Home,
            MenuStageScreen::Decks,
            MenuStageScreen::PlayModes,
            MenuStageScreen::Lapidary,
            MenuStageScreen::Story,
            MenuStageScreen::Draft,
            MenuStageScreen::InMatch,
        ] {
            if screen != MenuStageScreen::Home {
                let sfx = state.request_screen(screen);
                assert!(
                    !sfx.is_empty(),
                    "screen switch to {screen:?} under {style:?} must emit UiSfxEvent"
                );
                for event in &sfx {
                    assert!(event.is_valid(), "invalid UiSfxEvent: {event:?}");
                    assert!((-1.0..=1.0).contains(&event.pan));
                    assert!((0.0..=1.0).contains(&event.intensity));
                }
            }
            let ticks = step_until_settled(&mut state, style, dt);
            assert!(
                state.last_frame.is_settled,
                "{style:?} transition to {screen:?} failed to settle in {ticks} ticks"
            );
            assert!(state.last_frame.is_finite());
            assert_eq!(state.last_frame.screen, screen);
            assert_eq!(state.last_frame.mapped_tab, screen.to_menu_tab());
            assert_eq!(state.last_frame.rig.card_fan.len(), CARD_FAN_COUNT);
            assert_eq!(state.last_frame.rig.star_motes.len(), STAR_MOTE_COUNT);
            assert_eq!(state.last_frame.rig.monolith_count, MODE_MONOLITH_COUNT);
            snapshots.push((screen, state.last_frame.clone()));
        }

        // Verify non-zero visual delta along Home -> Decks -> Lapidary -> InMatch.
        let home = &snapshots[0].1;
        let decks = &snapshots[1].1;
        let play_modes = &snapshots[2].1;
        let lapidary = &snapshots[3].1;
        let in_match = &snapshots[6].1;

        assert!(
            home.camera_position_delta(decks) > 1.0,
            "{style:?}: Home -> Decks delta too small"
        );
        assert!(
            decks.camera_position_delta(lapidary) > 1.0,
            "{style:?}: Decks -> Lapidary delta too small"
        );
        assert!(
            lapidary.camera_position_delta(in_match) > 1.0,
            "{style:?}: Lapidary -> InMatch delta too small"
        );

        // PlayModes Dutch tilt verification (7.5 deg default, 30 deg in PainterlySerif).
        let expected_roll = if style == KineticThemeStyle::PainterlySerif {
            PLAY_MODES_PAINTERLY_ROLL_DEG
        } else {
            PLAY_MODES_DUTCH_ROLL_DEG
        };
        assert!(
            (play_modes.camera_roll_deg - expected_roll).abs() < 0.15,
            "{style:?}: expected PlayModes roll {expected_roll}, got {}",
            play_modes.camera_roll_deg
        );
        assert!(
            play_modes.camera_shot.pitch_deg < 0.0,
            "{style:?}: PlayModes must be a low-angle shot"
        );

        // Lapidary must frame tight macro close-up for intaglio gemstone preview.
        assert!(lapidary.camera_shot.focus_distance < 1.8);
        assert!(lapidary.camera_shot.fov_deg <= 30.0);
        assert!(lapidary.rig.centerpiece_gem.intaglio_preview_ready);

        // InMatch must restore crisp unobstructed Arena tabletop framing.
        assert!(in_match.tabletop_visible);
        assert_eq!(in_match.rig.backdrop_opacity, 0.0);
        assert_eq!(
            in_match.rig.centerpiece_gem.transform.scale,
            [0.0, 0.0, 0.0]
        );
    }
}

#[test]
fn reduced_motion_snaps_camera_and_rig_in_one_tick() {
    for style in KineticThemeStyle::ALL {
        let mut state = MenuStageCameraState::new(style, true);
        for target in [
            MenuStageScreen::Decks,
            MenuStageScreen::PlayModes,
            MenuStageScreen::Lapidary,
            MenuStageScreen::Story,
            MenuStageScreen::Draft,
            MenuStageScreen::InMatch,
            MenuStageScreen::Home,
        ] {
            let sfx = state.request_screen(target);
            assert!(!sfx.is_empty());
            for event in &sfx {
                assert!(event.is_valid());
            }
            let frame = state.step_frame(style, true, 1.0 / 60.0);
            assert!(
                frame.is_settled,
                "{style:?} reduced motion did not snap to {target:?} in 1 tick"
            );
            assert_eq!(frame.wipe_progress, 1.0);
            assert_eq!(frame.flash_intensity, 0.0);
            let target_shot = state
                .choreographer
                .pose_table
                .landing_shot(target.to_menu_tab());
            assert!((frame.camera_shot.pitch_deg - target_shot.pitch_deg).abs() < 1e-4);
            assert!((frame.camera_shot.roll_deg - target_shot.roll_deg).abs() < 1e-4);
            assert!((frame.camera_shot.fov_deg - target_shot.fov_deg).abs() < 1e-4);
            assert!((frame.camera_shot.focus_distance - target_shot.focus_distance).abs() < 1e-4);
        }

        // Pure helper must also snap in a single step.
        let instant = compute_stage_frame_state(MenuStageScreen::Lapidary, style, true, 1.0 / 60.0);
        assert!(instant.is_settled);
        assert!(instant.rig.centerpiece_gem.intaglio_preview_ready);
    }
}

#[test]
fn pure_stage_frame_computation_is_deterministic_and_bijective() {
    assert_eq!(MenuStageScreen::ALL.len(), MenuTabId::ALL.len());
    for screen in MenuStageScreen::ALL {
        let tab = screen.to_menu_tab();
        assert_eq!(MenuStageScreen::from_menu_tab(tab), screen);
    }

    let a = compute_stage_transition_frame(
        MenuStageScreen::Home,
        MenuStageScreen::Decks,
        KineticThemeStyle::StickerOrbit,
        false,
        0.12,
    );
    let b = compute_stage_transition_frame(
        MenuStageScreen::Home,
        MenuStageScreen::Decks,
        KineticThemeStyle::StickerOrbit,
        false,
        0.12,
    );
    assert_eq!(a.camera_position, b.camera_position);
    assert_eq!(a.camera_target, b.camera_target);
    assert_eq!(a.rig, b.rig);
    assert_eq!(a.sfx_emitted, b.sfx_emitted);

    assert_eq!(
        MenuStageScreen::from_arena_screen(ArenaScreen::Deckbuilder, DesktopHubTab::None),
        MenuStageScreen::Decks
    );
    assert_eq!(
        MenuStageScreen::from_arena_screen(ArenaScreen::LiveTabletop, DesktopHubTab::None),
        MenuStageScreen::InMatch
    );
    assert_eq!(
        MenuStageScreen::from_arena_screen(ArenaScreen::MainMenu, DesktopHubTab::CosmeticsPlaymats),
        MenuStageScreen::Lapidary
    );
    assert_eq!(
        MenuStageScreen::from_arena_screen(ArenaScreen::MainMenu, DesktopHubTab::StoryCampaign),
        MenuStageScreen::Story
    );
    assert_eq!(
        MenuStageScreen::from_arena_screen(ArenaScreen::MainMenu, DesktopHubTab::DraftSealed),
        MenuStageScreen::Draft
    );
}

#[test]
fn headless_plugin_emits_bounded_ui_sfx_events_on_screen_switches() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, KineticMenuStagePlugin::default()));
    app.finish();
    app.cleanup();

    app.update();
    assert_eq!(
        app.world().resource::<MenuStageCameraState>().active_screen,
        MenuStageScreen::Home
    );

    // Toggle style and switch screen inside ECS.
    {
        let mut style = app.world_mut().resource_mut::<KineticStyleSelection>();
        let next = style.cycle();
        assert_eq!(next, KineticThemeStyle::PunkCutout);
    }
    {
        let mut stage = app.world_mut().resource_mut::<MenuStageCameraState>();
        let _ = stage.request_screen(MenuStageScreen::Decks);
    }
    app.update();

    let events: Vec<UiSfxEvent> = app
        .world()
        .resource::<Messages<UiSfxEvent>>()
        .iter_current_update_messages()
        .copied()
        .collect();
    assert!(
        !events.is_empty(),
        "ECS Update must emit UiSfxEvent into Messages<UiSfxEvent>"
    );
    for event in &events {
        assert!(event.is_valid(), "out-of-bounds event: {event:?}");
    }

    // Verify ReducedMotion resource snaps cleanly through ECS Update.
    app.world_mut().resource_mut::<ReducedMotion>().enabled = true;
    let _ = app
        .world_mut()
        .resource_mut::<MenuStageCameraState>()
        .request_screen(MenuStageScreen::InMatch);
    app.update();
    let frame = &app.world().resource::<MenuStageCameraState>().last_frame;
    assert!(frame.is_settled);
    assert!(frame.tabletop_visible);
    assert_eq!(frame.rig.backdrop_opacity, 0.0);
}

#[test]
fn full_headless_arena_app_mounts_kinetic_menu_stage_cleanly() {
    let mut app = build_headless_arena_app(ArenaGuiLaunchConfig::default());
    app.update();

    assert!(app.world().contains_resource::<MenuStageCameraState>());
    assert!(app.world().contains_resource::<KineticStyleSelection>());
    assert!(app.world().contains_resource::<ReducedMotion>());

    assert_eq!(
        app.world().resource::<MenuStageCameraState>().active_screen,
        MenuStageScreen::Home
    );

    app.world_mut()
        .resource_mut::<DesktopModeHubResource>()
        .active_tab = DesktopHubTab::CosmeticsPlaymats;
    app.update();
    assert_eq!(
        app.world().resource::<MenuStageCameraState>().active_screen,
        MenuStageScreen::Lapidary
    );
}

#[test]
fn kinetic_stage_files_are_pure_ascii_and_clean_room() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = [
        manifest_dir.join("src/kinetic_stage.rs"),
        manifest_dir.join("tests/kinetic_stage_tests.rs"),
        manifest_dir.join("../../docs/game/KINETIC_MENU_3D_STAGE_INTEGRATION.md"),
    ];
    let forbidden = [
        concat!("/", "home/"),
        concat!("d", "ab-"),
        concat!("p-d", "ab-"),
        concat!("nihi", "lux"),
    ];

    for path in &files {
        let content = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
        assert!(
            content.is_ascii(),
            "non-ASCII character detected in {}",
            path.display()
        );
        let lower = content.to_ascii_lowercase();
        for term in forbidden {
            assert!(
                !lower.contains(term),
                "forbidden clean-room token '{term}' found in {}",
                path.display()
            );
        }
    }
}
