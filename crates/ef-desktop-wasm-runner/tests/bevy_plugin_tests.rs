#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::entity::Entity;
use bevy::state::state::State;
use bevy::window::{PrimaryWindow, Window, WindowResized};
use ef_desktop_wasm_runner::{
    CANONICAL_WASM_SUBPATH, DesktopWasmRunnerBevyPlugin, DesktopWasmRunnerResource, LaunchConfig,
    LaunchProfileKind, MAX_WINDOW_HEIGHT, MAX_WINDOW_WIDTH, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
    RunnerApplyConfigCommand, RunnerLifecycleState, RunnerTransitionCommand, RunnerViewportState,
    WindowResolution, primary_window_descriptor,
};

#[test]
fn runner_plugin_validates_config_syncs_window_and_tracks_lifecycle_states() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(DesktopWasmRunnerBevyPlugin::default());

    let initial_cfg = app
        .world()
        .resource::<DesktopWasmRunnerResource>()
        .config
        .clone();
    let window_entity = app
        .world_mut()
        .spawn((primary_window_descriptor(&initial_cfg), PrimaryWindow))
        .id();

    app.update();
    assert_eq!(
        *app.world().resource::<State<RunnerLifecycleState>>().get(),
        RunnerLifecycleState::Ready
    );

    // Transition to Running and emit a WindowResized event exceeding bounds (must clamp).
    app.world_mut().write_message(RunnerTransitionCommand {
        target: RunnerLifecycleState::Running,
    });
    app.world_mut().write_message(WindowResized {
        window: window_entity,
        width: 99_999.0,
        height: 10.0,
    });
    // First update queues NextState in Update; second update commits StateTransition.
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<RunnerLifecycleState>>().get(),
        RunnerLifecycleState::Running
    );
    let vp = app.world().resource::<RunnerViewportState>();
    assert_eq!(vp.resolution.width, MAX_WINDOW_WIDTH);
    assert_eq!(vp.resolution.height, MIN_WINDOW_HEIGHT);
    assert_eq!(vp.resize_events_applied, 1);

    // Apply Wasm /elysianfields config and confirm PrimaryWindow updates.
    let wasm_cfg = LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    app.world_mut().write_message(RunnerApplyConfigCommand {
        config: wasm_cfg.clone(),
    });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<RunnerLifecycleState>>().get(),
        RunnerLifecycleState::Ready
    );
    let vp = app.world().resource::<RunnerViewportState>();
    assert_eq!(vp.subpath.as_deref(), Some(CANONICAL_WASM_SUBPATH));
    assert!(vp.fit_canvas_to_parent);
    assert_eq!(vp.resolution, wasm_cfg.resolution);

    let win = app
        .world()
        .get::<Window>(window_entity)
        .expect("primary window present");
    assert!(win.fit_canvas_to_parent);
    assert_eq!(win.resolution.physical_width(), wasm_cfg.resolution.width);
    assert_eq!(win.resolution.physical_height(), wasm_cfg.resolution.height);
}

#[test]
fn invalid_config_fails_closed_without_clobbering_active_config() {
    let valid_cfg = LaunchConfig::default_for_profile(LaunchProfileKind::DesktopNativeWindow);
    let mut app = App::new();
    app.add_plugins(DesktopWasmRunnerBevyPlugin::with_config(valid_cfg.clone()));
    app.update();

    let mut bad_cfg =
        LaunchConfig::default_for_profile(LaunchProfileKind::WasmBrowserElysianFields);
    bad_cfg.subpath = Some("/elysianfields/../escape".to_owned());
    app.world_mut()
        .write_message(RunnerApplyConfigCommand { config: bad_cfg });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<RunnerLifecycleState>>().get(),
        RunnerLifecycleState::Error
    );
    let runner = app.world().resource::<DesktopWasmRunnerResource>();
    assert!(runner.last_error.is_some());
    assert_eq!(runner.config, valid_cfg);

    // Invalid oversized initial config boots directly into Error state.
    let mut oversized =
        LaunchConfig::default_for_profile(LaunchProfileKind::DesktopRenderOffscreen);
    oversized.resolution = WindowResolution::new(MAX_WINDOW_WIDTH + 1, MAX_WINDOW_HEIGHT + 1);
    let mut bad_app = App::new();
    bad_app.add_plugins(DesktopWasmRunnerBevyPlugin::with_config(oversized));
    bad_app.update();
    assert_eq!(
        *bad_app
            .world()
            .resource::<State<RunnerLifecycleState>>()
            .get(),
        RunnerLifecycleState::Error
    );
    assert!(
        bad_app
            .world()
            .resource::<DesktopWasmRunnerResource>()
            .last_error
            .is_some()
    );

    // Clamping lower bound check.
    bad_app.world_mut().write_message(WindowResized {
        window: Entity::PLACEHOLDER,
        width: 1.0,
        height: f32::NAN,
    });
    bad_app.update();
    assert_eq!(
        bad_app
            .world()
            .resource::<RunnerViewportState>()
            .resize_events_applied,
        0
    );
    bad_app.world_mut().write_message(WindowResized {
        window: Entity::PLACEHOLDER,
        width: 1.0,
        height: 1.0,
    });
    bad_app.update();
    let vp = bad_app.world().resource::<RunnerViewportState>();
    assert_eq!(vp.resolution.width, MIN_WINDOW_WIDTH);
    assert_eq!(vp.resolution.height, MIN_WINDOW_HEIGHT);
}
