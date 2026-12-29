//! Fail-closed release readiness scorecard derived from [`ExtendedQaSoakReport`].

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::soak::{ExtendedQaSoakReport, SoakAxisKind};

/// Count of direct game subsystem crates wired directly into the extended QA soak harness.
pub const VERIFIED_GAME_CRATES_COUNT: usize = 14;

/// Aggregate playtest readiness scorecard emitted by [`compute_release_readiness_scorecard`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleaseReadinessScorecard {
    /// Count of direct game subsystem crates verified by this harness.
    pub game_crates_count: usize,
    /// Number of soak axes that passed cleanly with zero violations.
    pub soak_axes_passed: usize,
    /// Total soak axes evaluated (expected to match [`SoakAxisKind::ALL`]).
    pub soak_axes_total: usize,
    /// Percentage of passing soak axes (`0.0..=100.0`).
    pub overall_score_pct: f64,
    /// `true` only when all expected axes passed with zero violations and zero blocking issues.
    pub ready_for_playtest: bool,
    /// Human-readable blocking issues preventing playtest sign-off.
    pub blocking_issues: Vec<String>,
}

/// Computes a fail-closed [`ReleaseReadinessScorecard`] from an [`ExtendedQaSoakReport`].
#[must_use]
pub fn compute_release_readiness_scorecard(
    report: &ExtendedQaSoakReport,
) -> ReleaseReadinessScorecard {
    let mut blocking_issues = Vec::new();
    let expected_total = SoakAxisKind::ALL.len();

    if report.total_axes == 0 || report.results.is_empty() {
        blocking_issues.push("no soak axes executed".to_owned());
    }
    if report.results.len() != report.total_axes {
        blocking_issues.push(format!(
            "reported total_axes ({}) does not match results length ({})",
            report.total_axes,
            report.results.len()
        ));
    }
    if report.total_axes != expected_total {
        blocking_issues.push(format!(
            "expected {expected_total} canonical soak axes, got {}",
            report.total_axes
        ));
    }

    for expected_axis in SoakAxisKind::ALL {
        if !report.results.iter().any(|r| r.axis == expected_axis) {
            blocking_issues.push(format!("missing soak axis: {}", expected_axis.as_str()));
        }
    }

    let mut seen_axes = BTreeSet::new();
    let mut verified_passed = 0usize;
    let mut observed_violations = 0usize;
    for result in &report.results {
        if !seen_axes.insert(result.axis) {
            blocking_issues.push(format!("duplicate soak axis: {}", result.axis.as_str()));
        }
        observed_violations = observed_violations.saturating_add(result.violations);
        if result.checks_run == 0 {
            blocking_issues.push(format!(
                "axis {} executed zero checks: {}",
                result.axis.as_str(),
                result.detail
            ));
        } else if result.passed && result.violations == 0 {
            verified_passed = verified_passed.saturating_add(1);
        } else {
            blocking_issues.push(format!(
                "axis {} failed (passed={}, violations={}): {}",
                result.axis.as_str(),
                result.passed,
                result.violations,
                result.detail
            ));
        }
    }

    if report.passed_axes != verified_passed {
        blocking_issues.push(format!(
            "reported passed_axes ({}) does not match verified passing axes ({verified_passed})",
            report.passed_axes
        ));
    }
    if report.total_violations != observed_violations {
        blocking_issues.push(format!(
            "reported total_violations ({}) does not match summed violations ({observed_violations})",
            report.total_violations
        ));
    }
    if report.total_violations > 0 && blocking_issues.is_empty() {
        blocking_issues.push(format!(
            "report contains {} total violations",
            report.total_violations
        ));
    }
    if !report.all_passed && blocking_issues.is_empty() {
        blocking_issues.push("report flag all_passed is false".to_owned());
    }

    let soak_axes_total = report.total_axes.max(report.results.len());
    #[allow(clippy::cast_precision_loss)]
    let overall_score_pct = if soak_axes_total == 0 {
        0.0
    } else {
        (verified_passed as f64 / soak_axes_total as f64) * 100.0
    };

    let ready_for_playtest = blocking_issues.is_empty()
        && report.all_passed
        && report.total_violations == 0
        && soak_axes_total == expected_total
        && verified_passed == soak_axes_total;

    ReleaseReadinessScorecard {
        game_crates_count: VERIFIED_GAME_CRATES_COUNT,
        soak_axes_passed: verified_passed,
        soak_axes_total,
        overall_score_pct,
        ready_for_playtest,
        blocking_issues,
    }
}
