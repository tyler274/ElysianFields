#![cfg(feature = "bevy-plugin")]

use bevy::app::App;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::math::Vec2;
use bevy::state::state::State;
use ef_mobile_touch_shell::{
    Handedness, LayoutBreakpoint, MobileHandednessCommand, MobileLayoutBreakpointState,
    MobilePowerUpdateCommand, MobileResizeCommand, MobileSafeAreaResource, MobileTouchActionQueue,
    MobileTouchShellBevyPlugin, MobileTouchShellResource, PowerInput, RecognizedGesture,
    SafeAreaInsets, ShellAction, ViewportMetrics,
};

#[test]
fn plugin_routes_touch_tap_into_action_queue() {
    let mut app = App::new();
    app.add_plugins(MobileTouchShellBevyPlugin::default());

    app.world_mut().write_message(TouchInput {
        phase: TouchPhase::Started,
        position: Vec2::new(600.0, 400.0),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 1,
    });
    app.world_mut().write_message(TouchInput {
        phase: TouchPhase::Ended,
        position: Vec2::new(602.0, 402.0),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 1,
    });
    app.update();

    let shell_res = app.world().resource::<MobileTouchShellResource>();
    assert_eq!(shell_res.touch_events_routed, 2);
    let mut queue = app.world_mut().resource_mut::<MobileTouchActionQueue>();
    let actions = queue.drain_all();
    assert!(matches!(
        actions.as_slice(),
        [ShellAction::Gesture(RecognizedGesture::TapInspect { .. })]
    ));
}

#[test]
fn resize_and_safe_area_update_breakpoint_state() {
    let mut app = App::new();
    app.add_plugins(MobileTouchShellBevyPlugin::default());

    app.world_mut().write_message(MobileResizeCommand {
        viewport: ViewportMetrics::tablet_default(),
    });
    app.update();
    app.update();

    let state = app.world().resource::<State<MobileLayoutBreakpointState>>();
    assert_eq!(*state.get(), MobileLayoutBreakpointState::Tablet);
    let shell_res = app.world().resource::<MobileTouchShellResource>();
    assert_eq!(shell_res.breakpoint, LayoutBreakpoint::Tablet);

    app.world_mut()
        .resource_mut::<MobileSafeAreaResource>()
        .insets = SafeAreaInsets {
        top_px: 64,
        right_px: 12,
        bottom_px: 32,
        left_px: 12,
    };
    app.update();
    let shell_res = app.world().resource::<MobileTouchShellResource>();
    assert_eq!(shell_res.shell.layout.viewport.insets.top_px, 64);
}

#[test]
fn handedness_and_power_commands_apply_cleanly() {
    let mut app = App::new();
    app.add_plugins(MobileTouchShellBevyPlugin::default());

    app.world_mut().write_message(MobileHandednessCommand {
        handedness: Handedness::LeftHanded,
    });
    app.world_mut().write_message(MobilePowerUpdateCommand {
        input: PowerInput {
            battery_pct: 12,
            charging: false,
            low_power_os_flag: true,
            temperature_deci_c: 440,
            device_max_refresh_hz: 120,
            now_ms: 1000,
        },
    });
    app.update();

    let shell_res = app.world().resource::<MobileTouchShellResource>();
    assert_eq!(shell_res.shell.handedness, Handedness::LeftHanded);
    assert!(shell_res.last_error.is_none());
}

#[test]
fn pinch_zoom_and_long_press_update_camera_controller_state() {
    let mut app = App::new();
    app.add_plugins(MobileTouchShellBevyPlugin::default());

    app.world_mut().write_message(TouchInput {
        phase: TouchPhase::Started,
        position: Vec2::new(500.0, 300.0),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 1,
    });
    app.world_mut().write_message(TouchInput {
        phase: TouchPhase::Started,
        position: Vec2::new(600.0, 300.0),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 2,
    });
    app.world_mut().write_message(TouchInput {
        phase: TouchPhase::Moved,
        position: Vec2::new(750.0, 300.0),
        window: bevy::ecs::entity::Entity::PLACEHOLDER,
        force: None,
        id: 2,
    });
    app.update();

    let shell_res = app.world().resource::<MobileTouchShellResource>();
    assert!(shell_res.camera.current_zoom_bps > 10_000);
    assert!(shell_res.camera.format_zoom_hud().is_ascii());

    let mut shell_res_mut = app.world_mut().resource_mut::<MobileTouchShellResource>();
    shell_res_mut.reset_camera();
    assert_eq!(shell_res_mut.camera.current_zoom_bps, 10_000);
}
