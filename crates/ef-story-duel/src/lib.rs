#![forbid(unsafe_code)]

//! Headless single-player story encounter catalog, 4-player Commander pod orchestrator,
//! and deterministic bot AI.
//!
//! Couples strictly to the headless `ef-mtg-rules` core kernel and `ef-stage3d-core`
//! interchange schema with zero rendering or windowing dependencies.

pub mod bot;
pub mod catalog;
pub mod encounter;
pub mod encounter_script_and_checkpoint_bounds;
pub mod pod;

pub use bot::{BotDecision, BotPersona, choose_bot_decision};
pub use catalog::{find_encounter, story_catalog};
pub use encounter::{
    DeckSeatSpec, EncounterMode, GuidanceTierHint, Stage3dCueHook, StoryAssistProfile,
    StoryBeatTrigger, StoryEncounterSpec,
};
pub use encounter_script_and_checkpoint_bounds::{
    EncounterCheckpoint, MAX_ENCOUNTER_SCRIPT_STEPS, MIN_ENCOUNTER_SCRIPT_STEPS,
    SPOILER_BOOK_5A_GATE, StoryDuelBoundsError, advance_script_step_pure,
    check_dialogue_line_allowed, compute_checkpoint_seal, is_book_5a_restricted_alias_allowed_pure,
    is_dialogue_gate_unlocked_pure, restore_encounter_checkpoint, save_encounter_checkpoint,
    validate_script_step_bounds_pure,
};
pub use pod::{
    MAX_SIMULATION_TURNS, PodError, PodScriptEvent, PodSimulationReport, run_pod_turn_loop,
    run_pod_turn_loop_with_events,
};
