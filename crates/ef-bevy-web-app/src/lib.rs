//! Thin multi-platform Bevy `0.20.1` runner for **Elysian Fields** wiring
//! [`ef_arena_bevy_gui::ArenaBevyGuiPlugin`] and [`ef_mobile_touch_shell::MobileTouchShell`]
//! across Browser WASM (`webgl2` / `webgpu`), Mobile (`android-game-activity`),
//! and headless native smoke tests.

#![forbid(unsafe_code)]

pub mod app;
pub mod config;
pub mod mobile;
#[cfg(feature = "tabletop-3d")]
pub mod tabletop_web;
pub mod web_viewport_and_storage_bounds;

#[cfg(target_arch = "wasm32")]
pub use app::wasm_main;
pub use app::{
    build_bevy_app, build_headless_web_app, build_mobile_bevy_app, configure_primary_window,
    launch_bevy_web_app, run_mobile_arena_app,
};
pub use config::{
    ABSOLUTE_MAX_DPR_BPS, BevyWebAppConfig, BevyWebAppError, DEFAULT_CANVAS_SELECTOR,
    DEFAULT_MAX_DPR_BPS, DEFAULT_MIN_DPR_BPS, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_TITLE,
    DEFAULT_WINDOW_WIDTH, MAX_CANVAS_HEIGHT, MAX_CANVAS_WIDTH, MIN_CANVAS_HEIGHT, MIN_CANVAS_WIDTH,
    PlatformTarget, ResponsiveCanvasSize, WebBackendSafetyProfile, WebRenderBackend,
    active_render_backend, assert_ascii_hud_label, clamp_dpr_bps, clamp_dpr_scale_factor,
    compute_responsive_canvas_size, sanitize_ascii_hud_label,
};
pub use ef_mobile_touch_shell::{
    FramePacerMode, Handedness, LayoutBreakpoint, PinchZoomCameraState, SafeAreaInsets,
    ShellAction, ViewportMetrics,
};
pub use mobile::{
    MobileShellBridgePlugin, MobileShellResource, MobileTouchActionQueue, SafeAreaInsetsResource,
    route_bevy_touch_inputs,
};
#[cfg(feature = "tabletop-3d")]
pub use tabletop_web::{
    WEB_GLASS_MODAL_COLOR, WebTabletop3dPlugin, WebTabletop3dSyncIndex,
    configure_web_overview_camera, enforce_web_aces_tonemapping, setup_web_arena_fill_lighting,
    setup_web_ui_overlay_camera, sync_web_tabletop_3d_scene,
};
pub use web_viewport_and_storage_bounds::{
    BEVY_WEB_APP_BOUNDS_KANI_HARNESS_COUNT, DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_QUOTA_BYTES,
    MAX_WEB_VIEWPORT_DIM, MIN_WEB_VIEWPORT_DIM, WebStorageQuotaLedger, WebViewportDims,
    WebViewportStorageError, clamp_storage_quota_bytes, clamp_u32, clamp_u64,
    clamp_web_viewport_dim, validate_storage_ledger,
};
