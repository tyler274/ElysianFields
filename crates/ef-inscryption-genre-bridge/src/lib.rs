//! Inscryption-style genre transition bridge uniting Tabletop Duel, Stage3D Play,
//! Roguelike Map, PvPvE Betrayal Lobby, Tutorial Coach, and the dormant isolated
//! Clinic minigame entrypoint.

#![forbid(unsafe_code)]

pub mod cross_genre_handoff_invariants;
pub mod error;
pub mod report;
pub mod router;

pub use cross_genre_handoff_invariants::{
    CrossGenreCarryoverState, HandoffInvariantReceipt, HandoffMode, HandoffPrivacySetting,
    HandoffRequest, apply_cross_genre_handoff, handoff_state_fnv1a,
};

pub use error::GenreBridgeError;
pub use report::{
    InscryptionGenreBridgeReport, run_inscryption_genre_bridge_showcase,
    run_inscryption_genre_bridge_showcase_json,
};
pub use router::{
    DEFAULT_BRIDGE_SEED, DormantCartridgeStatus, DormantIsolationAudit, FNV1A_64_OFFSET_BASIS,
    FNV1A_64_PRIME, GenreNode, GenreRouter, GenreSnapshot, GenreTransitionReceipt, RunContext,
    TransitionRule, base_transition_latency_ms, is_transition_legal, legal_targets_from,
    transition_matrix,
};
