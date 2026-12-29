//! Fail-closed JSON differential regression ratchet comparing a candidate
//! [`PerfReportV1`] against an accepted baseline.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::metrics::{BenchMetric, HardwareClass, PerfReportV1, SCHEMA_VERSION};

/// Default maximum allowed percentile regression percentage before failing closed.
pub const DEFAULT_MAX_REGRESSION_PCT: f64 = 10.0;
/// Maximum allowed JSON payload size (16 MiB) for untrusted performance reports.
pub const MAX_REPORT_JSON_BYTES: usize = 16 * 1024 * 1024;

/// Single metric percentile regression record emitted on ratchet failure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricRegression {
    /// Benchmark metric identifier.
    pub name: String,
    /// Percentile field that regressed (`p50_ms`, `p95_ms`, or `p99_ms`).
    pub field: String,
    /// Accepted baseline value in milliseconds.
    pub baseline_ms: f64,
    /// Observed candidate value in milliseconds.
    pub candidate_ms: f64,
    /// Relative percentage change (`(candidate - baseline) / baseline * 100.0`).
    pub delta_pct: f64,
    /// Allowed maximum regression percentage.
    pub max_regression_pct: f64,
}

impl fmt::Display for MetricRegression {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{} regressed from {:.4} ms to {:.4} ms ({:+.2}% > {:.2}% cap)",
            self.name,
            self.field,
            self.baseline_ms,
            self.candidate_ms,
            self.delta_pct,
            self.max_regression_pct
        )
    }
}

/// Per-metric delta summary returned when a ratchet check passes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricDelta {
    /// Benchmark metric identifier.
    pub name: String,
    /// Relative percentage delta on `p50_ms`.
    pub p50_delta_pct: f64,
    /// Relative percentage delta on `p95_ms`.
    pub p95_delta_pct: f64,
    /// Relative percentage delta on `p99_ms`.
    pub p99_delta_pct: f64,
    /// Whether deterministic output digests matched exactly.
    pub digest_matched: bool,
}

/// Result summary of a passing differential ratchet comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RatchetReport {
    /// Execution class verified identical across baseline and candidate.
    pub hardware_class: HardwareClass,
    /// Maximum allowed regression percentage applied to `p50`/`p95`/`p99`.
    pub max_regression_pct: f64,
    /// Number of baseline metrics verified.
    pub metrics_checked: usize,
    /// Always `true` when returned via `Ok`.
    pub passed: bool,
    /// Per-metric percentage deltas.
    pub deltas: Vec<MetricDelta>,
}

/// Typed fail-closed errors emitted by [`compare_against_baseline`].
#[derive(Debug, Clone, PartialEq, Error)]
pub enum RatchetError {
    /// Report JSON failed to parse.
    #[error("failed to parse {side} performance report JSON: {reason}")]
    JsonParse { side: &'static str, reason: String },
    /// Report schema version does not match [`SCHEMA_VERSION`].
    #[error("schema version mismatch on {side}: expected '{expected}', got '{actual}'")]
    SchemaMismatch {
        side: &'static str,
        expected: String,
        actual: String,
    },
    /// Baseline and candidate came from different hardware classes.
    #[error(
        "hardware_class mismatch: baseline is '{baseline}', candidate is '{candidate}' (never compare across hardware classes)"
    )]
    HardwareClassMismatch {
        baseline: HardwareClass,
        candidate: HardwareClass,
    },
    /// Caller supplied a negative or non-finite regression threshold.
    #[error("max_regression_pct must be finite and non-negative, got {value}")]
    InvalidThreshold { value: f64 },
    /// Baseline contains zero metrics.
    #[error("baseline report contains zero metrics")]
    EmptyBaseline,
    /// Report contains duplicate metric entries for the same name.
    #[error("{side} report contains duplicate metric '{name}'")]
    DuplicateMetric { side: &'static str, name: String },
    /// Candidate is missing a metric present in baseline.
    #[error("candidate report is missing baseline metric '{name}'")]
    MissingMetric { name: String },
    /// Report metric contains a non-finite (`NaN`/`Inf`) or negative field.
    #[error("{side} metric '{name}.{field}' has invalid value {value}")]
    InvalidMetricValue {
        side: &'static str,
        name: String,
        field: &'static str,
        value: f64,
    },
    /// Report metric violates `0 <= p50 <= p95 <= p99 <= max` or `iterations >= 1`.
    #[error("{side} metric '{name}' violates valid percentile ordering or iteration count")]
    InvalidPercentileOrder { side: &'static str, name: String },
    /// Candidate output digest diverged from baseline deterministic digest.
    #[error(
        "deterministic digest mismatch for '{name}': baseline {baseline:#018x}, candidate {candidate:#018x}"
    )]
    DigestMismatch {
        name: String,
        baseline: u64,
        candidate: u64,
    },
    /// One or more metric percentiles regressed past `max_regression_pct`.
    #[error("regression ratchet failed with {count} violation(s): {summary}")]
    RegressionExceeded {
        count: usize,
        summary: String,
        violations: Vec<MetricRegression>,
    },
    /// One or more metrics exceeded an explicit absolute `p99_ms` budget cap.
    #[error("latency budget cap exceeded on {count} metric(s): {summary}")]
    BudgetExceeded { count: usize, summary: String },
}

/// Hard per-metric `p99_ms` ceiling for fail-closed CI latency gating.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetCap {
    /// Canonical benchmark name.
    pub name: String,
    /// Maximum allowed `p99_ms` (must be finite and non-negative).
    pub max_p99_ms: f64,
}

/// Validates every [`BudgetCap`] entry against `report`, failing closed on
/// missing metrics, non-finite values, invalid percentile order, or `p99_ms > max_p99_ms`.
pub fn check_report_budgets(report: &PerfReportV1, caps: &[BudgetCap]) -> Result<(), RatchetError> {
    if report.schema_version != SCHEMA_VERSION {
        return Err(RatchetError::SchemaMismatch {
            side: "candidate",
            expected: SCHEMA_VERSION.to_owned(),
            actual: report.schema_version.clone(),
        });
    }
    validate_report_metrics("candidate", report)?;

    let mut breached = Vec::new();
    for cap in caps {
        if !cap.max_p99_ms.is_finite() || cap.max_p99_ms < 0.0 {
            return Err(RatchetError::InvalidThreshold {
                value: cap.max_p99_ms,
            });
        }
        let Some(metric) = report.metric(&cap.name) else {
            return Err(RatchetError::MissingMetric {
                name: cap.name.clone(),
            });
        };
        if metric.p99_ms > cap.max_p99_ms {
            breached.push(format!(
                "{}.p99_ms={:.4}ms > {:.4}ms cap",
                cap.name, metric.p99_ms, cap.max_p99_ms
            ));
        }
    }
    if !breached.is_empty() {
        return Err(RatchetError::BudgetExceeded {
            count: breached.len(),
            summary: breached.join("; "),
        });
    }
    Ok(())
}

/// Compares `candidate` against `baseline` under strict fail-closed invariants.
///
/// Rejects:
/// - non-finite or negative `max_regression_pct`,
/// - schema mismatches,
/// - mismatched `hardware_class`,
/// - empty baselines or duplicate metric names,
/// - missing metrics in `candidate`,
/// - `NaN`, `Inf`, negative values, or out-of-order percentiles on either side,
/// - deterministic digest mismatches,
/// - any `p50_ms`, `p95_ms`, or `p99_ms` regression strictly above `max_regression_pct`.
pub fn compare_against_baseline(
    baseline: &PerfReportV1,
    candidate: &PerfReportV1,
    max_regression_pct: f64,
) -> Result<RatchetReport, RatchetError> {
    if !max_regression_pct.is_finite() || max_regression_pct < 0.0 {
        return Err(RatchetError::InvalidThreshold {
            value: max_regression_pct,
        });
    }

    if baseline.schema_version != SCHEMA_VERSION {
        return Err(RatchetError::SchemaMismatch {
            side: "baseline",
            expected: SCHEMA_VERSION.to_owned(),
            actual: baseline.schema_version.clone(),
        });
    }
    if candidate.schema_version != SCHEMA_VERSION {
        return Err(RatchetError::SchemaMismatch {
            side: "candidate",
            expected: SCHEMA_VERSION.to_owned(),
            actual: candidate.schema_version.clone(),
        });
    }

    if baseline.hardware_class != candidate.hardware_class {
        return Err(RatchetError::HardwareClassMismatch {
            baseline: baseline.hardware_class,
            candidate: candidate.hardware_class,
        });
    }

    if baseline.metrics.is_empty() {
        return Err(RatchetError::EmptyBaseline);
    }

    validate_report_metrics("baseline", baseline)?;
    validate_report_metrics("candidate", candidate)?;

    let mut deltas = Vec::with_capacity(baseline.metrics.len());
    let mut violations = Vec::new();

    for base in &baseline.metrics {
        let Some(cand) = candidate.metric(&base.name) else {
            return Err(RatchetError::MissingMetric {
                name: base.name.clone(),
            });
        };

        if base.deterministic_digest != cand.deterministic_digest {
            return Err(RatchetError::DigestMismatch {
                name: base.name.clone(),
                baseline: base.deterministic_digest,
                candidate: cand.deterministic_digest,
            });
        }

        let p50_delta_pct = pct_delta(base.p50_ms, cand.p50_ms);
        let p95_delta_pct = pct_delta(base.p95_ms, cand.p95_ms);
        let p99_delta_pct = pct_delta(base.p99_ms, cand.p99_ms);

        check_field(
            &base.name,
            "p50_ms",
            base.p50_ms,
            cand.p50_ms,
            p50_delta_pct,
            max_regression_pct,
            &mut violations,
        );
        check_field(
            &base.name,
            "p95_ms",
            base.p95_ms,
            cand.p95_ms,
            p95_delta_pct,
            max_regression_pct,
            &mut violations,
        );
        check_field(
            &base.name,
            "p99_ms",
            base.p99_ms,
            cand.p99_ms,
            p99_delta_pct,
            max_regression_pct,
            &mut violations,
        );

        deltas.push(MetricDelta {
            name: base.name.clone(),
            p50_delta_pct,
            p95_delta_pct,
            p99_delta_pct,
            digest_matched: true,
        });
    }

    if !violations.is_empty() {
        let summary = violations
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(RatchetError::RegressionExceeded {
            count: violations.len(),
            summary,
            violations,
        });
    }

    Ok(RatchetReport {
        hardware_class: baseline.hardware_class,
        max_regression_pct,
        metrics_checked: deltas.len(),
        passed: true,
        deltas,
    })
}

/// Parses two JSON strings as [`PerfReportV1`] documents and runs [`compare_against_baseline`].
pub fn compare_json_reports(
    baseline_json: &str,
    candidate_json: &str,
    max_regression_pct: f64,
) -> Result<RatchetReport, RatchetError> {
    if baseline_json.len() > MAX_REPORT_JSON_BYTES {
        return Err(RatchetError::JsonParse {
            side: "baseline",
            reason: format!(
                "payload size {} bytes exceeds maximum {MAX_REPORT_JSON_BYTES} bytes",
                baseline_json.len()
            ),
        });
    }
    if candidate_json.len() > MAX_REPORT_JSON_BYTES {
        return Err(RatchetError::JsonParse {
            side: "candidate",
            reason: format!(
                "payload size {} bytes exceeds maximum {MAX_REPORT_JSON_BYTES} bytes",
                candidate_json.len()
            ),
        });
    }
    let baseline: PerfReportV1 =
        serde_json::from_str(baseline_json).map_err(|err| RatchetError::JsonParse {
            side: "baseline",
            reason: err.to_string(),
        })?;
    let candidate: PerfReportV1 =
        serde_json::from_str(candidate_json).map_err(|err| RatchetError::JsonParse {
            side: "candidate",
            reason: err.to_string(),
        })?;
    compare_against_baseline(&baseline, &candidate, max_regression_pct)
}

fn validate_report_metrics(side: &'static str, report: &PerfReportV1) -> Result<(), RatchetError> {
    let mut seen = BTreeSet::new();
    for metric in &report.metrics {
        if !seen.insert(metric.name.as_str()) {
            return Err(RatchetError::DuplicateMetric {
                side,
                name: metric.name.clone(),
            });
        }
        validate_single_metric(side, metric)?;
    }
    Ok(())
}

fn validate_single_metric(side: &'static str, metric: &BenchMetric) -> Result<(), RatchetError> {
    for (field, value) in [
        ("p50_ms", metric.p50_ms),
        ("p95_ms", metric.p95_ms),
        ("p99_ms", metric.p99_ms),
        ("max_ms", metric.max_ms),
        ("ops_per_sec", metric.ops_per_sec),
    ] {
        if !value.is_finite() || value < 0.0 {
            return Err(RatchetError::InvalidMetricValue {
                side,
                name: metric.name.clone(),
                field,
                value,
            });
        }
    }
    if !metric.has_valid_stats() {
        return Err(RatchetError::InvalidPercentileOrder {
            side,
            name: metric.name.clone(),
        });
    }
    Ok(())
}

fn pct_delta(baseline: f64, candidate: f64) -> f64 {
    if baseline == 0.0 {
        if candidate == 0.0 { 0.0 } else { f64::INFINITY }
    } else {
        ((candidate - baseline) / baseline) * 100.0
    }
}

fn check_field(
    name: &str,
    field: &str,
    baseline_ms: f64,
    candidate_ms: f64,
    delta_pct: f64,
    max_regression_pct: f64,
    violations: &mut Vec<MetricRegression>,
) {
    if !delta_pct.is_finite() || delta_pct > max_regression_pct {
        violations.push(MetricRegression {
            name: name.to_owned(),
            field: field.to_owned(),
            baseline_ms,
            candidate_ms,
            delta_pct,
            max_regression_pct,
        });
    }
}
