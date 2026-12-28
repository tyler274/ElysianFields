#![forbid(unsafe_code)]
//! Headless Bevy `0.20.1` ECS game shell uniting all Elysian Fields game modes.
//!
//! Runs strictly on `MinimalPlugins` + `StatesPlugin` with zero OS window,
//! rendering, or GPU backend dependencies, while exposing structured AccessKit
//! metadata and gating the clinical domain behind an inactive cartridge state.

pub mod plugin;
pub mod shell_panel_and_focus_bounds;
pub mod state;

pub use plugin::{ElysianGameShellPlugin, ShellRootNode, build_headless_shell_app};
pub use shell_panel_and_focus_bounds::{
    ALL_PANELS_MASK, DEFAULT_SHELL_FOCUS_CAP, DEFAULT_SHELL_TOAST_QUEUE_CAP, FocusStackState,
    MAX_SHELL_FOCUS_DEPTH, MAX_SHELL_TOAST_QUEUE_CAP, SHELL_BOUNDS_KANI_HARNESS_COUNT,
    ShellBoundsError, ShellOverlayState, ShellPanelSlot, admit_toasts_bounded_pure,
    clamp_focus_cap_pure, clamp_toast_queue_cap_pure, validate_panel_mask_pure,
};
pub use state::{
    ACT0_ENCOUNTER_ID, ActiveModeSummary, CurrencyWarsResource, DEFAULT_CURRENCY_WARS_INITIAL_GOLD,
    DEFAULT_ROGUELIKE_MAX_SQUAD_HP, DORMANT_CLINIC_STATUS_NOTE, GameModeState, HsrCatalogResource,
    PARLOR_POD_ENCOUNTER_ID, RoguelikeResource, RulesEngineResource, ShellCommand, ShellErrorLog,
    Stage3dActResource, StoryEncounterResource, TutorialDirectorResource, sanitize_ascii_ui_text,
};
