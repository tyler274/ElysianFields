//! Headless gameplay and rules differential testing crate.
//!
//! Provides five independent differential oracles, recursive RFC 6901 JSON-pointer
//! [`StateDivergence`] tracing, server/client redaction parity verification, and
//! deterministic SplitMix64 differential fuzzing.

#![forbid(unsafe_code)]

pub mod fuzzer;
pub mod oracles;
pub mod privacy_oracles;
pub mod state_diff;
pub mod suite;

use thiserror::Error;

pub use fuzzer::{DiffFuzzConfig, DiffFuzzReport, run_differential_fuzz};
pub use oracles::{
    OracleResult, run_cross_seed_replay_oracle, run_direct_vs_rewind_oracle,
    run_layer_solver_vs_bruteforce_oracle, run_preview_vs_execution_oracle,
    run_server_vs_redacted_client_oracle,
};
pub use privacy_oracles::{
    AuthoritativeMatchSnapshot, AuthoritativeSeatState, COMMANDER_POD_SEATS, ClientMatchProjection,
    ClientSeatProjection, DecklistExposureMode, MAX_REPLAY_STEPS, MAX_SEAT_INDEX, OracleMismatch,
    OracleMismatchSeverity, OracleViewer, ParityGateVerdict, ReplayStabilityConfig,
    ReplayStabilityError, ReplayStabilityReport, SeatParityReport, bounded_replay_digest_pair,
    check_seed_replay_stability, classify_seat_redaction_leak, compare_seat_redacted_parity,
    digest_sorted_card_ids, evaluate_parity_gate, field_code, project_redacted_client_view,
};
pub use state_diff::{
    DivergenceSeverity, StateDivergence, diff_json_values, escape_json_pointer_token,
    fnv1a_json_hash,
};
pub use suite::{GameplayDiffSuiteReport, run_gameplay_diff_suite};

/// Typed error surface for gameplay differential testing operations.
#[derive(Debug, Error)]
pub enum DiffGameplayError {
    /// Failed to serialize or deserialize a game state snapshot.
    #[error("snapshot serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    /// A differential oracle reported one or more error divergences.
    #[error("oracle `{oracle}` failed with {divergence_count} divergence(s)")]
    OracleFailed {
        /// Name of the failing oracle.
        oracle: String,
        /// Number of recorded divergences.
        divergence_count: usize,
    },
    /// Failed to initialize a rules or simulation harness.
    #[error("simulation setup failed: {0}")]
    RulesSetup(String),
    /// Failed to execute a Penacony draft simulation replay.
    #[error("draft simulation failed: {0}")]
    DraftSimulation(String),
}
