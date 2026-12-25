//! Headless Bevy `0.20.1` ECS game shell uniting all Elysian Fields game modes.
//!
//! Runs strictly on `MinimalPlugins` + `StatesPlugin` with zero OS window,
//! rendering, or GPU backend dependencies, while exposing structured AccessKit
//! metadata and gating the clinical domain behind an inactive cartridge state.

pub mod plugin;
pub mod state;

pub use plugin::{ElysianGameShellPlugin, ShellRootNode, build_headless_shell_app};
pub use state::{
    ACT0_ENCOUNTER_ID, ActiveModeSummary, CurrencyWarsResource, DEFAULT_CURRENCY_WARS_INITIAL_GOLD,
    DEFAULT_ROGUELIKE_MAX_SQUAD_HP, DORMANT_CLINIC_STATUS_NOTE, GameModeState, HsrCatalogResource,
    PARLOR_POD_ENCOUNTER_ID, RoguelikeResource, RulesEngineResource, ShellCommand, ShellErrorLog,
    Stage3dActResource, StoryEncounterResource, TutorialDirectorResource,
};
