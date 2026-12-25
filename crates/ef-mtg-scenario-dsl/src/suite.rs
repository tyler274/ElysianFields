//! Suite runner and deterministic aggregate report for the 40 tournament & judge scenarios.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::dsl::{FNV1A_OFFSET_BASIS, ScenarioCategory, ScenarioOutcome, fnv1a_update};
use crate::tournament_scenarios::all_tournament_scenarios;

/// Aggregated execution report across tournament and judge scenarios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentScenarioSuiteReport {
    /// Total number of scenarios executed.
    pub total: usize,
    /// Number of scenarios that passed all assertions and conservation checks.
    pub passed_count: usize,
    /// Number of scenarios with at least one failure.
    pub failed_count: usize,
    /// Count of executed scenarios per [`ScenarioCategory`].
    pub by_category: BTreeMap<ScenarioCategory, usize>,
    /// Individual scenario outcomes in canonical `TS-01`..`TS-40` order.
    pub outcomes: Vec<ScenarioOutcome>,
    /// `true` when every executed scenario passed (`failed_count == 0`).
    pub passed: bool,
    /// Deterministic FNV-1a 64-bit aggregate hash over all executed scenario digests.
    pub suite_hash: u64,
}

/// Runs all 40 tournament & judge scenarios, optionally filtered to a single category.
#[must_use]
pub fn run_all_tournament_scenarios(
    category_filter: Option<ScenarioCategory>,
) -> TournamentScenarioSuiteReport {
    let entries = all_tournament_scenarios();
    let mut outcomes = Vec::new();
    let mut by_category: BTreeMap<ScenarioCategory, usize> = BTreeMap::new();
    let mut passed_count = 0usize;
    let mut failed_count = 0usize;
    let mut suite_hash = FNV1A_OFFSET_BASIS;

    for (category, runner) in entries {
        if let Some(filter) = category_filter
            && category != filter
        {
            continue;
        }
        let outcome = runner();
        let entry = by_category.entry(outcome.category).or_insert(0);
        *entry = entry.saturating_add(1);
        if outcome.passed {
            passed_count = passed_count.saturating_add(1);
        } else {
            failed_count = failed_count.saturating_add(1);
        }
        suite_hash = fnv1a_update(suite_hash, outcome.id.as_bytes());
        suite_hash = fnv1a_update(suite_hash, &outcome.digest.to_le_bytes());
        outcomes.push(outcome);
    }

    let total = outcomes.len();
    TournamentScenarioSuiteReport {
        total,
        passed_count,
        failed_count,
        by_category,
        outcomes,
        passed: failed_count == 0 && total > 0,
        suite_hash,
    }
}
