//! Headless single-player story encounter catalog, 4-player Commander pod orchestrator,
//! and deterministic bot AI.
//!
//! Couples strictly to the headless `ef-mtg-rules` core kernel and `ef-stage3d-core`
//! interchange schema with zero rendering or windowing dependencies.

pub mod bot;
pub mod catalog;
pub mod encounter;
pub mod pod;

pub use bot::{BotDecision, BotPersona, choose_bot_decision};
pub use catalog::{find_encounter, story_catalog};
pub use encounter::{
    DeckSeatSpec, EncounterMode, GuidanceTierHint, Stage3dCueHook, StoryAssistProfile,
    StoryBeatTrigger, StoryEncounterSpec,
};
pub use pod::{
    PodError, PodScriptEvent, PodSimulationReport, run_pod_turn_loop, run_pod_turn_loop_with_events,
};
