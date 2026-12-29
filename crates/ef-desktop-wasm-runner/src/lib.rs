#![forbid(unsafe_code)]
//! Unified Desktop (`x11`/`wayland`, AppKit, Win32) and WebAssembly (`/elysianfields`)
//! launch profile validator, argv/env parser, and deterministic smoke runner bridging
//! `ef-playable-shell`, `ef-interactive-duel`, and `ef-live-window-bridge`.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod canvas_and_frame_step_bounds;
pub mod profile;
pub mod runner;
pub mod validation;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    DesktopWasmRunnerBevyPlugin, DesktopWasmRunnerResource, RunnerApplyConfigCommand,
    RunnerLifecycleState, RunnerSystemSet, RunnerTransitionCommand, RunnerViewportState,
    primary_window_descriptor,
};
pub use canvas_and_frame_step_bounds::{
    ClampedCanvasMetrics, DEFAULT_DPR_SCALE_BPS, DEFAULT_FRAME_STEP_US,
    DESKTOP_WASM_BOUNDS_KANI_HARNESS_COUNT, MAX_CANVAS_DIM, MAX_DPR_SCALE_BPS, MAX_FRAME_STEP_US,
    MIN_CANVAS_DIM, MIN_DPR_SCALE_BPS, MIN_FRAME_STEP_US, RunnerBoundsError, clamp_canvas_dim,
    clamp_canvas_resolution, clamp_dpr_scale_bps, clamp_frame_step_us, clamp_u32, clamp_u64,
    compute_canvas_metrics_clamped, default_desktop_canvas_metrics,
    scale_canvas_dim_by_dpr_clamped, validate_canvas_and_step_params,
};

pub use profile::{
    DEFAULT_DESKTOP_HEIGHT, DEFAULT_DESKTOP_WIDTH, DEFAULT_LAUNCH_SEED, DEFAULT_OFFSCREEN_DIM,
    DEFAULT_RUNNER_PLAYER_ID, DisplayBackendPreference, LaunchConfig, LaunchProfileKind,
    MAX_FRAME_CAP, MAX_WINDOW_HEIGHT, MAX_WINDOW_WIDTH, MIN_FRAME_CAP, MIN_WINDOW_HEIGHT,
    MIN_WINDOW_WIDTH, WindowResolution,
};
pub use runner::{
    DesktopWasmRunnerReport, ProfileRunReceipt, execute_launch_profile,
    run_desktop_wasm_runner_showcase, run_desktop_wasm_runner_showcase_json,
};
pub use validation::{
    CANONICAL_WASM_SUBPATH, MAX_CLI_ARGS, MAX_PLAYER_ID_LEN, MAX_SCRIPT_ACTIONS, RunnerError,
    parse_and_validate_args, validate_elysianfields_subpath, validate_launch_config,
};
