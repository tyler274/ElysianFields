#![forbid(unsafe_code)]
//! Comprehensive Rules CR 613 / CR 614-616 / CR 727 audit harness with 112 deterministic
//! tournament and 4-6 player Commander stress fixtures.
//!
//! Pure-Rust, `serde`-serializable, deterministic (`BTreeMap`/`BTreeSet`), and `wasm32`-clean.

pub mod audit_rule_coverage_and_pass_bounds;
pub mod fixtures;
pub mod layers_and_replacements;
pub mod subgames;

pub use audit_rule_coverage_and_pass_bounds::{
    BPS_SCALE, DEFAULT_PASS_RATE_FLOOR_BPS, MIN_REQUIRED_AUDIT_FIXTURES,
    RULES_AUDIT_BOUNDS_KANI_HARNESS_COUNT, RuleAuditBoundsError, RuleAuditCounts, RuleAuditOutcome,
    clamp_bps, ratio_bps_u128_pure, record_rule_audit_outcome, validate_coverage_and_pass_floors,
    validate_fixture_suite_coverage, validate_rule_audit_counts,
};
pub use fixtures::{
    FixtureCategory, FixtureResult, FixtureSuiteReport, MIN_REQUIRED_FIXTURES, run_all_fixtures,
};
pub use layers_and_replacements::{
    LayerCaseResult, LayersAndReplacementsAuditReport, ReplacementCaseResult, base_creature,
    eval_blood_moon_urborg, eval_full_seven_layers, eval_humility_opalescence,
    run_layers_and_replacements_audit,
};
pub use subgames::{
    DEFAULT_AUDIT_MAX_DEPTH, LoopGuardOutcome, SubgameCaseResult, SubgamesAuditReport,
    evaluate_mandatory_loop_guard, run_subgames_audit,
};

use ef_mtg_cr::CrError;
use ef_mtg_rules::TurnOrderError;
use ef_mtg_subgames::SubgameError;
use ef_mtg_tournament::TournamentError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Top-level typed error returned by `ef-mtg-full-rules-audit` operations.
#[derive(Debug, Error)]
pub enum RulesAuditError {
    /// Error from the Comprehensive Rules parser.
    #[error("comprehensive rules error: {0}")]
    Cr(#[from] CrError),
    /// Error from the core rules turn-order initializer.
    #[error("rules turn-order error: {0}")]
    TurnOrder(#[from] TurnOrderError),
    /// Error from the recursive subgame session stack.
    #[error("subgame error: {0}")]
    Subgame(#[from] SubgameError),
    /// Error from the tournament or Swiss pairing engine.
    #[error("tournament error: {0}")]
    Tournament(#[from] TournamentError),
    /// Deterministic JSON serialization/deserialization error.
    #[error("audit JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Complete deterministic report emitted by [`run_full_rules_audit_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FullRulesAuditReport {
    /// CR 613 layers & CR 614-616 replacement/prevention audit report.
    pub layers_and_replacements: LayersAndReplacementsAuditReport,
    /// CR 727 recursive subgames & CR 104.4b loop-guard audit report.
    pub subgames: SubgamesAuditReport,
    /// All 112 deterministic tournament and 4-6 player Commander stress fixtures.
    pub fixtures: FixtureSuiteReport,
    /// Total fixtures executed.
    pub total_fixtures: usize,
    /// Fixtures that passed.
    pub passed_fixtures: usize,
    /// `true` when every layer check, replacement check, subgame check, and fixture passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest covering the entire audit report.
    pub audit_checksum: u64,
}

/// Executes the full CR 613 / CR 614-616 / CR 727 audit showcase deterministically.
pub fn run_full_rules_audit_showcase() -> Result<FullRulesAuditReport, RulesAuditError> {
    let layers_and_replacements = run_layers_and_replacements_audit();
    let subgames = run_subgames_audit()?;
    let fixtures = run_all_fixtures()?;

    let total_fixtures = fixtures.total_fixtures;
    let passed_fixtures = fixtures.passed_fixtures;
    let all_passed =
        layers_and_replacements.all_passed && subgames.all_passed && fixtures.all_passed;

    let digest = format!(
        "LR:{:016x}|SG:{:016x}|FX:{:016x}|T:{total_fixtures}|P:{passed_fixtures}|OK:{all_passed}",
        layers_and_replacements.checksum, subgames.checksum, fixtures.suite_checksum
    );

    Ok(FullRulesAuditReport {
        layers_and_replacements,
        subgames,
        fixtures,
        total_fixtures,
        passed_fixtures,
        all_passed,
        audit_checksum: ef_core::digest::fnv1a_64(digest.as_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use ef_mtg_rules::ColorIdentity;

    #[test]
    fn showcase_runs_cleanly_and_passes_all() -> Result<(), RulesAuditError> {
        let report = run_full_rules_audit_showcase()?;
        assert!(report.layers_and_replacements.all_passed);
        assert!(report.subgames.all_passed);
        let failures: Vec<String> = report
            .fixtures
            .fixtures
            .iter()
            .filter(|f| !f.passed)
            .map(|f| {
                format!(
                    "{} (exp={}, act={})",
                    f.id, f.expected_summary, f.actual_summary
                )
            })
            .collect();
        assert!(report.fixtures.all_passed, "failing fixtures: {failures:?}");
        assert!(report.all_passed);
        assert!(report.total_fixtures >= MIN_REQUIRED_FIXTURES);
        assert_eq!(report.passed_fixtures, report.total_fixtures);
        Ok(())
    }

    #[test]
    fn showcase_is_strictly_deterministic() -> Result<(), RulesAuditError> {
        let a = run_full_rules_audit_showcase()?;
        let b = run_full_rules_audit_showcase()?;
        assert_eq!(a, b);
        assert_eq!(a.audit_checksum, b.audit_checksum);
        Ok(())
    }

    #[test]
    fn showcase_json_roundtrip_preserves_checksum() -> Result<(), RulesAuditError> {
        let report = run_full_rules_audit_showcase()?;
        let json = serde_json::to_string(&report)?;
        let decoded: FullRulesAuditReport = serde_json::from_str(&json)?;
        assert_eq!(decoded, report);
        Ok(())
    }

    #[test]
    fn fixture_count_meets_minimum_and_ids_unique() -> Result<(), RulesAuditError> {
        let suite = run_all_fixtures()?;
        assert_eq!(suite.total_fixtures, 112);
        assert!(suite.total_fixtures >= MIN_REQUIRED_FIXTURES);
        let unique: std::collections::BTreeSet<&str> =
            suite.fixtures.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(unique.len(), suite.total_fixtures);
        Ok(())
    }

    #[test]
    fn every_fixture_category_populated() -> Result<(), RulesAuditError> {
        let suite = run_all_fixtures()?;
        assert_eq!(suite.by_category.len(), 7);
        for (&_cat, &count) in &suite.by_category {
            assert_eq!(count, 16);
        }
        Ok(())
    }

    #[test]
    fn layers_1_to_7d_full_stack_verified() {
        let (rep, ok) = eval_full_seven_layers();
        assert!(ok);
        assert_eq!(rep.characteristics.name, "Cloned Angel");
        assert_eq!(
            rep.characteristics.colors,
            ColorIdentity::from_color(ef_mtg_rules::Color::Blue)
        );
        assert_eq!(rep.characteristics.power, 6);
        assert_eq!(rep.characteristics.toughness, 6);
        assert!(rep.detected_cycles.is_empty());
    }

    #[test]
    fn blood_moon_urborg_acyclic_both_timestamps() {
        let (r1, ok1) = eval_blood_moon_urborg(true);
        let (r2, ok2) = eval_blood_moon_urborg(false);
        assert!(ok1 && ok2);
        assert!(r1.detected_cycles.is_empty());
        assert!(r2.detected_cycles.is_empty());
        assert_eq!(r1.characteristics.types, vec!["Land", "Mountain"]);
        assert_eq!(r2.characteristics.types, vec!["Land", "Mountain"]);
    }

    #[test]
    fn humility_opalescence_cycle_fallback_humility_first() {
        let (rep, ok) = eval_humility_opalescence(true);
        assert!(ok);
        assert_eq!(rep.detected_cycles, vec![vec![302, 303]]);
        assert_eq!(
            (rep.characteristics.power, rep.characteristics.toughness),
            (4, 4)
        );
        assert!(rep.characteristics.keywords.is_empty());
    }

    #[test]
    fn humility_opalescence_cycle_fallback_opalescence_first() {
        let (rep, ok) = eval_humility_opalescence(false);
        assert!(ok);
        assert_eq!(rep.detected_cycles, vec![vec![302, 303]]);
        assert_eq!(
            (rep.characteristics.power, rep.characteristics.toughness),
            (1, 1)
        );
        assert!(rep.characteristics.keywords.is_empty());
    }

    #[test]
    fn layers_and_replacements_audit_all_pass() {
        let rep = run_layers_and_replacements_audit();
        assert!(rep.all_passed);
        assert_eq!(rep.passed_count, rep.total_count);
        assert!(rep.layer_cases.len() >= 7);
        assert!(rep.replacement_cases.len() >= 6);
    }

    #[test]
    fn subgames_audit_all_pass() -> Result<(), RulesAuditError> {
        let rep = run_subgames_audit()?;
        assert!(rep.all_passed);
        assert_eq!(rep.passed_count, rep.total_count);
        assert_eq!(rep.total_count, 10);
        Ok(())
    }

    #[test]
    fn loop_guard_detects_mandatory_draw() {
        let out = evaluate_mandatory_loop_guard(&[10, 20, 30, 20], false, 32);
        assert_eq!(
            out,
            LoopGuardOutcome::DrawByLoop {
                cycle_start: 1,
                repeat_at: 3
            }
        );
    }

    #[test]
    fn loop_guard_allows_optional_exit() {
        let out = evaluate_mandatory_loop_guard(&[10, 20, 10], true, 32);
        assert_eq!(
            out,
            LoopGuardOutcome::OptionalExitAvailable {
                cycle_start: 0,
                repeat_at: 2
            }
        );
    }

    #[test]
    fn loop_guard_enforces_step_cap() {
        let out = evaluate_mandatory_loop_guard(&[1, 2, 3, 4, 5], false, 3);
        assert_eq!(out, LoopGuardOutcome::StepCapExceeded { max_steps: 3 });
    }

    #[test]
    fn loop_guard_reports_no_loop_on_unique_trace() {
        let out = evaluate_mandatory_loop_guard(&[1, 2, 3], false, 10);
        assert_eq!(out, LoopGuardOutcome::NoLoopDetected { unique_states: 3 });
    }

    #[test]
    fn fnv1a_hash_is_stable_and_sensitive() {
        let h1 = ef_core::digest::fnv1a_64(b"ef-mtg-full-rules-audit");
        let h2 = ef_core::digest::fnv1a_64(b"ef-mtg-full-rules-audit");
        let h3 = ef_core::digest::fnv1a_64(b"ef-mtg-full-rules-audiT");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
    }

    #[test]
    fn replacement_self_before_general_case_present() {
        let rep = run_layers_and_replacements_audit();
        let found = rep
            .replacement_cases
            .iter()
            .find(|c| c.id == "cr614_self_replacement_first");
        assert!(found.is_some_and(|c| c.passed));
    }

    #[test]
    fn replacement_single_use_case_present() {
        let rep = run_layers_and_replacements_audit();
        let found = rep
            .replacement_cases
            .iter()
            .find(|c| c.id == "cr614_single_use_no_infinite_loop");
        assert!(found.is_some_and(|c| c.passed && c.single_use_triggered));
    }

    #[test]
    fn subgame_commander_preservation_case_present() -> Result<(), RulesAuditError> {
        let rep = run_subgames_audit()?;
        let found = rep
            .cases
            .iter()
            .find(|c| c.id == "cr727_commander_zone_and_tax_preservation");
        assert!(found.is_some_and(|c| c.passed));
        Ok(())
    }

    #[test]
    fn subgame_max_depth_cap_case_present() -> Result<(), RulesAuditError> {
        let rep = run_subgames_audit()?;
        let found = rep
            .cases
            .iter()
            .find(|c| c.id == "cr727_strict_max_depth_cap");
        assert!(found.is_some_and(|c| c.passed && c.max_depth_reached == 2));
        Ok(())
    }

    #[test]
    fn rules_audit_error_display_variants() {
        let err = RulesAuditError::Subgame(SubgameError::NoActiveSubgame);
        assert!(err.to_string().contains("no active subgame"));
    }

    #[test]
    fn report_checksums_nonzero() -> Result<(), RulesAuditError> {
        let rep = run_full_rules_audit_showcase()?;
        assert_ne!(rep.audit_checksum, 0);
        assert_ne!(rep.layers_and_replacements.checksum, 0);
        assert_ne!(rep.subgames.checksum, 0);
        assert_ne!(rep.fixtures.suite_checksum, 0);
        Ok(())
    }
}
