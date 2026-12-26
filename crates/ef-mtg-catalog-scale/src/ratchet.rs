//! Monotonic catalog coverage ratchet loaded from `formal/mtg-catalog-ratchet.json`.

use ef_mtg_bulk::CoverageRatchetBaseline;
use serde::{Deserialize, Serialize};

use crate::CatalogScaleError;

/// Committed monotonic coverage ratchet JSON embedded at compile time (`wasm32`-clean).
pub const COMMITTED_RATCHET_JSON: &str = include_str!("../../../formal/mtg-catalog-ratchet.json");

/// Monotonic basis-point scale (`10_000` bps = `100.00%`).
pub const BPS_SCALE: u32 = 10_000;

/// Monotonic coverage ratchet contract enforced fail-closed at the end of a scale audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogRatchet {
    /// Schema revision for forward-compatible ratchet evolution.
    pub schema_version: u32,
    /// Minimum number of cards audited in the full catalog run.
    pub total_cards_audited: usize,
    /// Minimum distinct official MTG layouts covered (`23`).
    pub layouts_covered: usize,
    /// Minimum distinct `ef-mtg-card-factory` mechanic families covered (`12`).
    pub families_covered: usize,
    /// Minimum clean-parse ratio in basis points (`0..=10_000`).
    pub min_clean_parse_bps: u32,
    /// Minimum synthesized (full or partial executable) ratio in basis points (`0..=10_000`).
    pub min_synthesized_bps: u32,
    /// Maximum allowed prioritized outlier group count emitted in the follow-up worklist.
    pub outlier_worklist_cap: usize,
}

/// Snapshot of audited metrics evaluated against [`CatalogRatchet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatchetMetrics {
    /// Total cards actually audited.
    pub total_cards_audited: usize,
    /// Distinct official layouts observed.
    pub layouts_covered: usize,
    /// Distinct mechanic families observed.
    pub families_covered: usize,
    /// Cleanly parsed cards ratio in basis points (`0..=10_000`).
    pub clean_parse_bps: u32,
    /// Synthesized cards ratio in basis points (`0..=10_000`).
    pub synthesized_bps: u32,
    /// Number of prioritized outlier groups emitted in the worklist.
    pub outlier_worklist_groups: usize,
}

/// Outcome of validating [`RatchetMetrics`] against [`CatalogRatchet`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatchetCheckResult {
    /// `true` iff every monotonic ratchet invariant passed with zero regressions.
    pub passed: bool,
    /// Ordered human-readable violations explaining why the ratchet failed closed.
    pub violations: Vec<String>,
}

/// Parses and validates a [`CatalogRatchet`] from JSON text.
pub fn parse_ratchet_json(raw: &str) -> Result<CatalogRatchet, CatalogScaleError> {
    let ratchet: CatalogRatchet = serde_json::from_str(raw)?;
    validate_ratchet(&ratchet)?;
    Ok(ratchet)
}

/// Loads the committed workspace ratchet (`formal/mtg-catalog-ratchet.json`).
pub fn load_committed_ratchet() -> Result<CatalogRatchet, CatalogScaleError> {
    parse_ratchet_json(COMMITTED_RATCHET_JSON)
}

/// Converts a [`CatalogRatchet`] into an [`ef_mtg_bulk::CoverageRatchetBaseline`].
#[must_use]
pub fn to_bulk_baseline(ratchet: &CatalogRatchet) -> CoverageRatchetBaseline {
    let min_pct = ratchet.min_synthesized_bps as f32 / 100.0;
    CoverageRatchetBaseline {
        min_avg_ir_coverage_pct: (ratchet.min_clean_parse_bps as f32 / 100.0).min(100.0),
        min_auto_synthesis_pct: min_pct.min(100.0),
        max_manual_swarm_pct: (100.0 - min_pct).clamp(0.0, 100.0),
    }
}

/// Computes basis points (`0..=10_000`) using integer floor division (fail-closed conservative).
#[must_use]
pub fn ratio_bps(numerator: usize, denominator: usize) -> u32 {
    if denominator == 0 {
        return 0;
    }
    let scaled = (numerator as u128).saturating_mul(u128::from(BPS_SCALE));
    let bps = scaled / (denominator as u128);
    bps.min(u128::from(BPS_SCALE)) as u32
}

/// Evaluates `metrics` against `ratchet` without mutating state.
#[must_use]
pub fn evaluate_ratchet(ratchet: &CatalogRatchet, metrics: &RatchetMetrics) -> RatchetCheckResult {
    let mut violations = Vec::new();

    if ratchet.min_clean_parse_bps > BPS_SCALE {
        violations.push(format!(
            "invalid ratchet min_clean_parse_bps {} exceeds {}",
            ratchet.min_clean_parse_bps, BPS_SCALE
        ));
    }
    if ratchet.min_synthesized_bps > BPS_SCALE {
        violations.push(format!(
            "invalid ratchet min_synthesized_bps {} exceeds {}",
            ratchet.min_synthesized_bps, BPS_SCALE
        ));
    }
    if metrics.clean_parse_bps > BPS_SCALE {
        violations.push(format!(
            "invalid metric clean_parse_bps {} exceeds {}",
            metrics.clean_parse_bps, BPS_SCALE
        ));
    }
    if metrics.synthesized_bps > BPS_SCALE {
        violations.push(format!(
            "invalid metric synthesized_bps {} exceeds {}",
            metrics.synthesized_bps, BPS_SCALE
        ));
    }
    if metrics.total_cards_audited < ratchet.total_cards_audited {
        violations.push(format!(
            "total_cards_audited {} regressed below ratchet {}",
            metrics.total_cards_audited, ratchet.total_cards_audited
        ));
    }
    if metrics.layouts_covered < ratchet.layouts_covered {
        violations.push(format!(
            "layouts_covered {} regressed below ratchet {}",
            metrics.layouts_covered, ratchet.layouts_covered
        ));
    }
    if metrics.families_covered < ratchet.families_covered {
        violations.push(format!(
            "families_covered {} regressed below ratchet {}",
            metrics.families_covered, ratchet.families_covered
        ));
    }
    if metrics.clean_parse_bps < ratchet.min_clean_parse_bps {
        violations.push(format!(
            "clean_parse_bps {} regressed below ratchet {}",
            metrics.clean_parse_bps, ratchet.min_clean_parse_bps
        ));
    }
    if metrics.synthesized_bps < ratchet.min_synthesized_bps {
        violations.push(format!(
            "synthesized_bps {} regressed below ratchet {}",
            metrics.synthesized_bps, ratchet.min_synthesized_bps
        ));
    }
    if metrics.outlier_worklist_groups > ratchet.outlier_worklist_cap {
        violations.push(format!(
            "outlier_worklist_groups {} exceeded cap {}",
            metrics.outlier_worklist_groups, ratchet.outlier_worklist_cap
        ));
    }

    RatchetCheckResult {
        passed: violations.is_empty(),
        violations,
    }
}

/// Fail-closed helper turning any ratchet regression into [`CatalogScaleError::RatchetRegression`].
pub fn enforce_ratchet(
    ratchet: &CatalogRatchet,
    metrics: &RatchetMetrics,
) -> Result<RatchetCheckResult, CatalogScaleError> {
    let result = evaluate_ratchet(ratchet, metrics);
    if result.passed {
        Ok(result)
    } else {
        Err(CatalogScaleError::RatchetRegression {
            violations: result.violations,
        })
    }
}

fn validate_ratchet(ratchet: &CatalogRatchet) -> Result<(), CatalogScaleError> {
    if ratchet.schema_version == 0 {
        return Err(CatalogScaleError::InvalidRatchet {
            reason: "schema_version must be >= 1".to_owned(),
        });
    }
    if ratchet.min_clean_parse_bps > BPS_SCALE {
        return Err(CatalogScaleError::InvalidRatchet {
            reason: format!(
                "min_clean_parse_bps {} exceeds {BPS_SCALE}",
                ratchet.min_clean_parse_bps
            ),
        });
    }
    if ratchet.min_synthesized_bps > BPS_SCALE {
        return Err(CatalogScaleError::InvalidRatchet {
            reason: format!(
                "min_synthesized_bps {} exceeds {BPS_SCALE}",
                ratchet.min_synthesized_bps
            ),
        });
    }
    Ok(())
}
