//! Pure-integer split-pane ratio, highlighted diff-region cap, and zoom-factor bounds.

use core::fmt;

use serde::{Deserialize, Serialize};

use crate::snapshot::{GuiDiffEntry, GuiDiffReport};

/// Total basis points representing a full split-pane container width (100.00%).
pub const SPLIT_RATIO_TOTAL_BPS: u32 = 10_000;
/// Minimum allowed left or right split-pane width ratio in basis points (10.00%).
pub const MIN_SPLIT_RATIO_BPS: u32 = 1_000;
/// Maximum allowed left or right split-pane width ratio in basis points (90.00%).
pub const MAX_SPLIT_RATIO_BPS: u32 = 9_000;
/// Default balanced split-pane ratio in basis points (50.00%).
pub const DEFAULT_SPLIT_RATIO_BPS: u32 = 5_000;

/// Minimum allowed cap on simultaneously highlighted diff regions.
pub const MIN_DIFF_REGIONS_CAP: u32 = 1;
/// Maximum allowed cap on simultaneously highlighted diff regions.
pub const MAX_DIFF_REGIONS_CAP: u32 = 1_024;
/// Default cap on simultaneously highlighted diff regions.
pub const DEFAULT_DIFF_REGIONS_CAP: u32 = 128;

/// Minimum allowed diff viewport zoom factor in basis points (25.00%).
pub const MIN_ZOOM_FACTOR_BPS: u32 = 2_500;
/// Maximum allowed diff viewport zoom factor in basis points (400.00%).
pub const MAX_ZOOM_FACTOR_BPS: u32 = 40_000;
/// Default diff viewport zoom factor in basis points (100.00%).
pub const DEFAULT_ZOOM_FACTOR_BPS: u32 = 10_000;

/// Complementary basis-point widths for the baseline and candidate diff panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitPaneRatios {
    /// Baseline (left) pane width ratio in basis points.
    pub left_bps: u32,
    /// Candidate (right) pane width ratio in basis points.
    pub right_bps: u32,
}

impl Default for SplitPaneRatios {
    fn default() -> Self {
        compute_split_pane_ratios(DEFAULT_SPLIT_RATIO_BPS)
    }
}

/// Validated pure-integer configuration for split-pane layout, region highlighting, and zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffPaneBoundsConfig {
    /// Complementary left/right split-pane ratios in basis points.
    pub split_ratios: SplitPaneRatios,
    /// Upper bound on highlighted diff regions rendered in a single pass.
    pub max_highlighted_regions: u32,
    /// Viewport zoom scale in basis points (`10_000` equals 1.00x).
    pub zoom_factor_bps: u32,
}

impl Default for DiffPaneBoundsConfig {
    fn default() -> Self {
        Self {
            split_ratios: SplitPaneRatios::default(),
            max_highlighted_regions: DEFAULT_DIFF_REGIONS_CAP,
            zoom_factor_bps: DEFAULT_ZOOM_FACTOR_BPS,
        }
    }
}

/// Fail-closed validation errors for [`DiffPaneBoundsConfig`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffPaneBoundsError {
    /// Either pane ratio fell outside `[MIN_SPLIT_RATIO_BPS, MAX_SPLIT_RATIO_BPS]`.
    SplitRatioOutOfRange {
        /// Invalid ratio observed in basis points.
        requested_bps: u32,
        /// Inclusive lower bound in basis points.
        min_bps: u32,
        /// Inclusive upper bound in basis points.
        max_bps: u32,
    },
    /// The complementary split ratios did not sum to [`SPLIT_RATIO_TOTAL_BPS`].
    SplitRatioSumMismatch {
        /// Left pane ratio in basis points.
        left_bps: u32,
        /// Right pane ratio in basis points.
        right_bps: u32,
        /// Required sum in basis points.
        expected_total_bps: u32,
    },
    /// The highlighted diff-region cap fell outside `[MIN_DIFF_REGIONS_CAP, MAX_DIFF_REGIONS_CAP]`.
    DiffRegionCapOutOfRange {
        /// Invalid region cap observed.
        requested: u32,
        /// Inclusive lower bound.
        min: u32,
        /// Inclusive upper bound.
        max: u32,
    },
    /// The viewport zoom factor fell outside `[MIN_ZOOM_FACTOR_BPS, MAX_ZOOM_FACTOR_BPS]`.
    ZoomFactorOutOfRange {
        /// Invalid zoom factor observed in basis points.
        requested_bps: u32,
        /// Inclusive lower bound in basis points.
        min_bps: u32,
        /// Inclusive upper bound in basis points.
        max_bps: u32,
    },
}

impl fmt::Display for DiffPaneBoundsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SplitRatioOutOfRange {
                requested_bps,
                min_bps,
                max_bps,
            } => write!(
                f,
                "split ratio {requested_bps} bps out of range [{min_bps}, {max_bps}]"
            ),
            Self::SplitRatioSumMismatch {
                left_bps,
                right_bps,
                expected_total_bps,
            } => write!(
                f,
                "split ratio sum {left_bps} + {right_bps} does not equal {expected_total_bps} bps"
            ),
            Self::DiffRegionCapOutOfRange {
                requested,
                min,
                max,
            } => write!(f, "diff region cap {requested} out of range [{min}, {max}]"),
            Self::ZoomFactorOutOfRange {
                requested_bps,
                min_bps,
                max_bps,
            } => write!(
                f,
                "zoom factor {requested_bps} bps out of range [{min_bps}, {max_bps}]"
            ),
        }
    }
}

impl std::error::Error for DiffPaneBoundsError {}

/// Clamps a single split-pane ratio into `[MIN_SPLIT_RATIO_BPS, MAX_SPLIT_RATIO_BPS]`.
#[must_use]
pub const fn clamp_split_ratio_bps(requested_bps: u32) -> u32 {
    if requested_bps < MIN_SPLIT_RATIO_BPS {
        MIN_SPLIT_RATIO_BPS
    } else if requested_bps > MAX_SPLIT_RATIO_BPS {
        MAX_SPLIT_RATIO_BPS
    } else {
        requested_bps
    }
}

/// Computes complementary left and right split-pane ratios satisfying `left + right == 10_000`.
#[must_use]
pub const fn compute_split_pane_ratios(requested_left_bps: u32) -> SplitPaneRatios {
    let left_bps = clamp_split_ratio_bps(requested_left_bps);
    let right_bps = SPLIT_RATIO_TOTAL_BPS - left_bps;
    SplitPaneRatios {
        left_bps,
        right_bps,
    }
}

/// Clamps a highlighted diff-region cap into `[MIN_DIFF_REGIONS_CAP, MAX_DIFF_REGIONS_CAP]`.
#[must_use]
pub const fn clamp_diff_region_cap(requested: u32) -> u32 {
    if requested < MIN_DIFF_REGIONS_CAP {
        MIN_DIFF_REGIONS_CAP
    } else if requested > MAX_DIFF_REGIONS_CAP {
        MAX_DIFF_REGIONS_CAP
    } else {
        requested
    }
}

/// Returns the bounded count of diff regions eligible for simultaneous highlighting.
#[must_use]
pub const fn clamp_visible_diff_regions(total_entries: usize, region_cap: u32) -> usize {
    let effective_cap = clamp_diff_region_cap(region_cap) as usize;
    if total_entries < effective_cap {
        total_entries
    } else {
        effective_cap
    }
}

/// Returns the bounded leading slice of highlighted entries from a [`GuiDiffReport`].
#[must_use]
pub fn bounded_diff_report_entries(report: &GuiDiffReport, region_cap: u32) -> &[GuiDiffEntry] {
    let visible = clamp_visible_diff_regions(report.entries.len(), region_cap);
    &report.entries[..visible]
}

/// Clamps a viewport zoom factor into `[MIN_ZOOM_FACTOR_BPS, MAX_ZOOM_FACTOR_BPS]`.
#[must_use]
pub const fn clamp_zoom_factor_bps(requested_bps: u32) -> u32 {
    if requested_bps < MIN_ZOOM_FACTOR_BPS {
        MIN_ZOOM_FACTOR_BPS
    } else if requested_bps > MAX_ZOOM_FACTOR_BPS {
        MAX_ZOOM_FACTOR_BPS
    } else {
        requested_bps
    }
}

/// Builds a clamped [`DiffPaneBoundsConfig`] guaranteed to satisfy [`validate_pane_bounds`].
#[must_use]
pub const fn build_clamped_pane_bounds(
    requested_left_bps: u32,
    requested_region_cap: u32,
    requested_zoom_bps: u32,
) -> DiffPaneBoundsConfig {
    DiffPaneBoundsConfig {
        split_ratios: compute_split_pane_ratios(requested_left_bps),
        max_highlighted_regions: clamp_diff_region_cap(requested_region_cap),
        zoom_factor_bps: clamp_zoom_factor_bps(requested_zoom_bps),
    }
}

/// Validates that a [`DiffPaneBoundsConfig`] obeys every ratio, sum, region-cap, and zoom bound.
///
/// # Errors
///
/// Returns [`DiffPaneBoundsError`] if any field is out of range or if the pane ratios are not
/// complementary.
pub const fn validate_pane_bounds(
    config: &DiffPaneBoundsConfig,
) -> Result<(), DiffPaneBoundsError> {
    let left_bps = config.split_ratios.left_bps;
    let right_bps = config.split_ratios.right_bps;

    if left_bps < MIN_SPLIT_RATIO_BPS || left_bps > MAX_SPLIT_RATIO_BPS {
        return Err(DiffPaneBoundsError::SplitRatioOutOfRange {
            requested_bps: left_bps,
            min_bps: MIN_SPLIT_RATIO_BPS,
            max_bps: MAX_SPLIT_RATIO_BPS,
        });
    }
    if right_bps < MIN_SPLIT_RATIO_BPS || right_bps > MAX_SPLIT_RATIO_BPS {
        return Err(DiffPaneBoundsError::SplitRatioOutOfRange {
            requested_bps: right_bps,
            min_bps: MIN_SPLIT_RATIO_BPS,
            max_bps: MAX_SPLIT_RATIO_BPS,
        });
    }
    let Some(sum_bps) = left_bps.checked_add(right_bps) else {
        return Err(DiffPaneBoundsError::SplitRatioSumMismatch {
            left_bps,
            right_bps,
            expected_total_bps: SPLIT_RATIO_TOTAL_BPS,
        });
    };
    if sum_bps != SPLIT_RATIO_TOTAL_BPS {
        return Err(DiffPaneBoundsError::SplitRatioSumMismatch {
            left_bps,
            right_bps,
            expected_total_bps: SPLIT_RATIO_TOTAL_BPS,
        });
    }
    if config.max_highlighted_regions < MIN_DIFF_REGIONS_CAP
        || config.max_highlighted_regions > MAX_DIFF_REGIONS_CAP
    {
        return Err(DiffPaneBoundsError::DiffRegionCapOutOfRange {
            requested: config.max_highlighted_regions,
            min: MIN_DIFF_REGIONS_CAP,
            max: MAX_DIFF_REGIONS_CAP,
        });
    }
    if config.zoom_factor_bps < MIN_ZOOM_FACTOR_BPS || config.zoom_factor_bps > MAX_ZOOM_FACTOR_BPS
    {
        return Err(DiffPaneBoundsError::ZoomFactorOutOfRange {
            requested_bps: config.zoom_factor_bps,
            min_bps: MIN_ZOOM_FACTOR_BPS,
            max_bps: MAX_ZOOM_FACTOR_BPS,
        });
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_split_pane_ratios_bounded_and_complementary() {
        let requested_left_bps: u32 = kani::any();
        let ratios = compute_split_pane_ratios(requested_left_bps);

        assert!(ratios.left_bps >= MIN_SPLIT_RATIO_BPS);
        assert!(ratios.left_bps <= MAX_SPLIT_RATIO_BPS);
        assert!(ratios.right_bps >= MIN_SPLIT_RATIO_BPS);
        assert!(ratios.right_bps <= MAX_SPLIT_RATIO_BPS);
        assert_eq!(ratios.left_bps + ratios.right_bps, SPLIT_RATIO_TOTAL_BPS);
    }

    #[kani::proof]
    fn kani_region_cap_and_zoom_bounds_valid() {
        let requested_left_bps: u32 = kani::any();
        let requested_region_cap: u32 = kani::any();
        let requested_zoom_bps: u32 = kani::any();
        let total_entries: usize = kani::any();

        let config =
            build_clamped_pane_bounds(requested_left_bps, requested_region_cap, requested_zoom_bps);
        assert!(validate_pane_bounds(&config).is_ok());
        assert!(config.max_highlighted_regions >= MIN_DIFF_REGIONS_CAP);
        assert!(config.max_highlighted_regions <= MAX_DIFF_REGIONS_CAP);
        assert!(config.zoom_factor_bps >= MIN_ZOOM_FACTOR_BPS);
        assert!(config.zoom_factor_bps <= MAX_ZOOM_FACTOR_BPS);

        let visible = clamp_visible_diff_regions(total_entries, requested_region_cap);
        assert!(visible <= total_entries);
        assert!(visible <= MAX_DIFF_REGIONS_CAP as usize);
    }
}
