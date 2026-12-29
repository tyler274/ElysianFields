//! Bevy `0.20.1` application builders and Browser WASM / Mobile entry points.

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::message::Message;
use bevy::input::touch::TouchInput;
use bevy::state::app::StatesPlugin;
use bevy::window::{Window, WindowMode};
use ef_arena_bevy_gui::ArenaBevyGuiPlugin;

use crate::config::{
    BevyWebAppConfig, BevyWebAppError, PlatformTarget, clamp_dpr_scale_factor,
    compute_responsive_canvas_size,
};
use crate::mobile::MobileShellBridgePlugin;

/// Builds the primary [`Window`] descriptor configured for the target platform
/// with adaptive DPR clamping and safe responsive dimensions.
#[must_use]
pub fn configure_primary_window(config: &BevyWebAppConfig) -> Window {
    let sized = compute_responsive_canvas_size(
        config.width,
        config.height,
        config.mobile_viewport.dpi_scale_bps,
        config.max_dpr_bps,
    );
    let safe_dpr = clamp_dpr_scale_factor((sized.dpr_bps as f32) / 10_000.0, config.max_dpr_bps);
    let mut resolution: bevy::window::WindowResolution =
        (sized.logical_width_px, sized.logical_height_px).into();
    resolution.set_scale_factor_override(Some(safe_dpr));

    match config.platform {
        PlatformTarget::BrowserWasm => Window {
            title: config.title.clone(),
            resolution,
            canvas: Some(config.canvas_selector.clone()),
            fit_canvas_to_parent: config.fit_canvas_to_parent,
            prevent_default_event_handling: config.prevent_default_event_handling,
            resizable: true,
            ..Default::default()
        },
        PlatformTarget::MobileTouch => Window {
            title: config.title.clone(),
            resolution,
            mode: WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current),
            decorations: false,
            prevent_default_event_handling: true,
            ..Default::default()
        },
        PlatformTarget::Desktop => Window {
            title: config.title.clone(),
            resolution,
            resizable: true,
            ..Default::default()
        },
    }
}

/// Builds a headless Bevy `0.20.1` `App` with `MinimalPlugins`, `StatesPlugin`,
/// `ArenaBevyGuiPlugin`, and `MobileShellBridgePlugin` for deterministic native tests.
pub fn build_headless_web_app(config: BevyWebAppConfig) -> Result<App, BevyWebAppError> {
    config.validate()?;
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        ArenaBevyGuiPlugin::new(config.arena_launch.clone()),
        MobileShellBridgePlugin::new(
            config.mobile_viewport,
            config.handedness,
            config.frame_pacer_mode,
        ),
    ))
    .add_message::<TouchInput>()
    .insert_resource(config_marker(config));
    app.finish();
    app.cleanup();
    Ok(app)
}

/// Builds a full windowed Bevy `0.20.1` `App` wired with `DefaultPlugins`,
/// [`ArenaBevyGuiPlugin`], and [`MobileShellBridgePlugin`].
#[cfg(any(feature = "webgl2", feature = "webgpu", feature = "mobile"))]
pub fn build_bevy_app(config: BevyWebAppConfig) -> Result<App, BevyWebAppError> {
    use bevy::DefaultPlugins;
    use bevy::app::PluginGroup;
    use bevy::window::WindowPlugin;

    config.validate()?;
    let primary_window = configure_primary_window(&config);

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(primary_window),
        ..Default::default()
    }))
    .add_plugins((
        ArenaBevyGuiPlugin::new(config.arena_launch.clone()),
        MobileShellBridgePlugin::new(
            config.mobile_viewport,
            config.handedness,
            config.frame_pacer_mode,
        ),
        crate::tabletop_web::WebTabletop3dPlugin,
    ))
    .insert_resource(config_marker(config));

    Ok(app)
}

/// Fallback when compiled without a rendering feature; returns the headless app.
#[cfg(not(any(feature = "webgl2", feature = "webgpu", feature = "mobile")))]
pub fn build_bevy_app(config: BevyWebAppConfig) -> Result<App, BevyWebAppError> {
    build_headless_web_app(config)
}

/// Builds a touch-first mobile Bevy `0.20.1` `App` (`android-game-activity` when `mobile` feature is active).
pub fn build_mobile_bevy_app(mut config: BevyWebAppConfig) -> Result<App, BevyWebAppError> {
    config.platform = PlatformTarget::MobileTouch;
    build_bevy_app(config)
}

/// Launches the Browser WASM Bevy `0.20.1` game loop mounted on `config.canvas_selector`.
pub fn launch_bevy_web_app(config: BevyWebAppConfig) -> Result<(), BevyWebAppError> {
    let mut app = build_bevy_app(config)?;
    let _ = app.run();
    Ok(())
}

/// Launches the touch-first Mobile Bevy `0.20.1` game loop (Android `android-game-activity` host).
pub fn run_mobile_arena_app(config: BevyWebAppConfig) -> Result<(), BevyWebAppError> {
    let mut app = build_mobile_bevy_app(config)?;
    let _ = app.run();
    Ok(())
}

/// Bevy resource recording the validated runner configuration active for this `App`.
#[derive(Debug, Clone, bevy::ecs::resource::Resource)]
pub struct ActiveWebAppConfig(pub BevyWebAppConfig);

/// Keeps `Message` trait imported for explicit documentation and future event extensions.
#[allow(dead_code)]
fn assert_touch_input_is_message<T: Message>() {}

fn config_marker(config: BevyWebAppConfig) -> ActiveWebAppConfig {
    assert_touch_input_is_message::<TouchInput>();
    ActiveWebAppConfig(config)
}

/// Automatic `wasm-bindgen` entrypoint mounted on `<canvas id="bevy-canvas">`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn wasm_main() -> Result<(), wasm_bindgen::JsValue> {
    console_error_panic_hook::set_once();

    let config = BevyWebAppConfig::browser_wasm_solo();
    let window = web_sys::window()
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("browser window object is unavailable"))?;
    let document = window
        .document()
        .ok_or_else(|| wasm_bindgen::JsValue::from_str("browser document object is unavailable"))?;
    let canvas_id = config.canvas_element_id();
    if document.get_element_by_id(canvas_id).is_none() {
        let err = BevyWebAppError::CanvasUnavailable {
            selector: config.canvas_selector.clone(),
            reason: format!("no DOM element found with id `{canvas_id}`"),
        };
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&err.to_string()));
        return Err(wasm_bindgen::JsValue::from_str(&err.to_string()));
    }

    web_sys::console::log_1(&wasm_bindgen::JsValue::from_str(&format!(
        "ef-bevy-web-app starting Bevy 0.20.1 ({}) on {}",
        config.render_backend.label(),
        config.canvas_selector
    )));

    launch_bevy_web_app(config).map_err(|err| wasm_bindgen::JsValue::from_str(&err.to_string()))
}
