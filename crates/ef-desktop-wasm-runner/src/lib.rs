#![forbid(unsafe_code)]
//! Unified Desktop (`x11`/`wayland`, AppKit, Win32) and WebAssembly (`/elysianfields`)
//! launch profile validator, argv/env parser, and deterministic smoke runner bridging
//! `ef-playable-shell`, `ef-interactive-duel`, and `ef-live-window-bridge`.

pub mod profile;
pub mod runner;
pub mod validation;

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
