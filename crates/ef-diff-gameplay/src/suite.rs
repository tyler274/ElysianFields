//! Full gameplay differential testing suite runner aggregating all 5 oracles and fuzzing.

use serde::{Deserialize, Serialize};

use crate::fuzzer::{DiffFuzzConfig, DiffFuzzReport, run_differential_fuzz};
use crate::oracles::{
    OracleResult, run_cross_seed_replay_oracle, run_direct_vs_rewind_oracle,
    run_layer_solver_vs_bruteforce_oracle, run_preview_vs_execution_oracle,
    run_server_vs_redacted_client_oracle,
};
use crate::state_diff::Fnv1a;

/// Aggregated report produced by [`run_gameplay_diff_suite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameplayDiffSuiteReport {
    /// `true` when all 5 oracles and the differential fuzz campaign pass with zero error divergences.
    pub passed: bool,
    /// Results for all 5 independent differential gameplay oracles.
    pub oracles: Vec<OracleResult>,
    /// Deterministic SplitMix64 differential fuzz campaign result.
    pub fuzz: DiffFuzzReport,
    /// Sum of all divergences across every oracle and the fuzzer.
    pub total_divergences: usize,
    /// Deterministic canonical FNV-1a fingerprint covering every oracle digest and `fuzz_hash`.
    pub suite_hash: u64,
}

/// Runs all 5 independent differential gameplay oracles plus the deterministic fuzzer.
#[must_use]
pub fn run_gameplay_diff_suite(fuzz_cfg: &DiffFuzzConfig) -> GameplayDiffSuiteReport {
    let oracles = vec![
        run_direct_vs_rewind_oracle(fuzz_cfg.base_seed),
        run_server_vs_redacted_client_oracle(),
        run_layer_solver_vs_bruteforce_oracle(),
        run_preview_vs_execution_oracle(),
        run_cross_seed_replay_oracle(fuzz_cfg.base_seed),
    ];
    let fuzz = run_differential_fuzz(fuzz_cfg);

    let oracle_divs = oracles
        .iter()
        .fold(0usize, |acc, o| acc.saturating_add(o.divergences.len()));
    let total_divergences = oracle_divs.saturating_add(fuzz.divergences.len());
    let passed = oracles.iter().all(|o| o.passed) && fuzz.passed;

    let mut hasher = Fnv1a::new();
    for oracle in &oracles {
        hasher.write_bytes(oracle.name.as_bytes());
        hasher.write_u64(oracle.digest);
    }
    hasher.write_u64(fuzz.fuzz_hash);

    GameplayDiffSuiteReport {
        passed,
        oracles,
        fuzz,
        total_divergences,
        suite_hash: hasher.finish(),
    }
}
