//! Pure-integer Commercial replacement prompt coverage audit across `Art2D`,
//! `Model3D`, `MusicStem`, and `VoiceCast` asset classes.
//!
//! Fails closed whenever any placeholder asset lacks an original,
//! printable-ASCII, clean-room replacement prompt before Commercial release.
//! Zero floats, zero `unsafe`, zero `HashMap`/`HashSet`, zero `std::time`/`rand`,
//! Reuses `ef_core::digest::fnv1a_64`, `wasm32`-clean, and strictly pure ASCII.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ef_core::digest::fnv1a_64;
use ef_core::spoiler_norm::{SPOILER_BOOK_5A_INDEX, contains_gated_spoiler};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::generator::lint_text_clean_room;

/// Full coverage basis-point ceiling (`100.00%`).
pub const PARITY_COVERAGE_FULL_BPS: u16 = 10_000;

/// Maximum permitted replacement prompt length in ASCII bytes.
pub const MAX_PARITY_PROMPT_BYTES: usize = 512;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const PARITY_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Four top-level asset classes audited for Commercial replacement parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParityAssetClass {
    Art2D,
    Model3D,
    MusicStem,
    VoiceCast,
}

impl ParityAssetClass {
    /// Canonical ordered list of all audited asset classes.
    pub const ALL: [Self; 4] = [Self::Art2D, Self::Model3D, Self::MusicStem, Self::VoiceCast];

    /// Stable lowercase label used in deterministic digests.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Art2D => "art_2d",
            Self::Model3D => "model_3d",
            Self::MusicStem => "music_stem",
            Self::VoiceCast => "voice_cast",
        }
    }
}

/// Asset record submitted to [`audit_commercial_replacement_parity`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceholderParityRecord {
    /// Unique non-empty printable-ASCII asset identifier.
    pub asset_id: String,
    /// Top-level asset class.
    pub asset_class: ParityAssetClass,
    /// `true` when this slot currently holds a non-final placeholder asset.
    pub is_placeholder: bool,
    /// Original printable-ASCII replacement prompt required for placeholders.
    pub replacement_prompt: Option<String>,
    /// `true` when the underlying asset is restricted to non-commercial builds.
    pub non_commercial_only: bool,
}

/// Per-class integer coverage summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassParitySummary {
    pub asset_class: ParityAssetClass,
    pub total_assets: u32,
    pub placeholder_assets: u32,
    pub covered_placeholders: u32,
    pub missing_placeholders: u32,
    pub coverage_bps: u16,
}

/// Complete deterministic Commercial replacement parity audit report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommercialParityAuditReport {
    pub total_assets: u32,
    pub total_placeholders: u32,
    pub covered_placeholders: u32,
    pub overall_coverage_bps: u16,
    pub commercial_release_ready: bool,
    pub by_class: [ClassParitySummary; 4],
    pub digest_hex: String,
}

/// Fail-closed validation errors returned by [`audit_commercial_replacement_parity`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommercialParityError {
    #[error("asset record has an empty or non-ASCII asset_id")]
    InvalidAssetId,
    #[error("duplicate asset_id '{asset_id}' in commercial parity audit")]
    DuplicateAssetId { asset_id: String },
    #[error("placeholder asset '{asset_id}' ({asset_class:?}) lacks a replacement prompt")]
    MissingReplacementPrompt {
        asset_id: String,
        asset_class: ParityAssetClass,
    },
    #[error("replacement prompt for '{asset_id}' is invalid: {reason}")]
    InvalidReplacementPrompt {
        asset_id: String,
        reason: &'static str,
    },
    #[error("replacement prompt for '{asset_id}' failed clean-room lint ({count} violation(s))")]
    CleanRoomViolation { asset_id: String, count: usize },
    #[error("replacement prompt for '{asset_id}' triggered Book 1-4B spoiler gate")]
    SpoilerViolation { asset_id: String },
    #[error("asset '{asset_id}' remains tagged non_commercial_only before Commercial release")]
    NonCommercialOnlyRemaining { asset_id: String },
}

/// Pure-integer coverage percentage in basis points (`0..=10_000`).
#[must_use]
pub const fn compute_coverage_bps_pure(covered: u32, total: u32) -> u16 {
    if total == 0 {
        return PARITY_COVERAGE_FULL_BPS;
    }
    let clamped = if covered > total { total } else { covered };
    ((clamped as u64) * (PARITY_COVERAGE_FULL_BPS as u64) / (total as u64)) as u16
}

/// Pure fail-closed gate predicate for Commercial replacement parity readiness.
#[must_use]
pub const fn is_commercial_parity_ready_pure(
    covered: u32,
    total: u32,
    missing_prompts: u32,
) -> bool {
    missing_prompts == 0 && covered >= total
}

/// Validates that `text` is non-empty, within `MAX_PARITY_PROMPT_BYTES`, and
/// strictly printable ASCII (`0x20..=0x7e`).
pub fn validate_printable_ascii_prompt(text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty() {
        return Err("prompt must not be empty or whitespace-only");
    }
    if text.len() > MAX_PARITY_PROMPT_BYTES {
        return Err("prompt exceeds MAX_PARITY_PROMPT_BYTES (512)");
    }
    if !text.bytes().all(|b| (0x20..=0x7e).contains(&b)) {
        return Err("prompt must contain strictly printable ASCII bytes");
    }
    Ok(())
}

/// Audits Commercial replacement prompt coverage across `Art2D`, `Model3D`,
/// `MusicStem`, and `VoiceCast`, failing closed on any missing, invalid,
/// non-ASCII, infringing, spoiler-leaking, or `non_commercial_only` asset.
///
/// # Errors
///
/// Returns [`CommercialParityError`] on the first violation encountered in
/// canonical sorted `asset_id` order.
pub fn audit_commercial_replacement_parity(
    records: &[PlaceholderParityRecord],
) -> Result<CommercialParityAuditReport, CommercialParityError> {
    let mut by_id: BTreeMap<&str, &PlaceholderParityRecord> = BTreeMap::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();

    for rec in records {
        if validate_printable_ascii_prompt(&rec.asset_id).is_err() {
            return Err(CommercialParityError::InvalidAssetId);
        }
        if !seen.insert(rec.asset_id.as_str()) {
            return Err(CommercialParityError::DuplicateAssetId {
                asset_id: rec.asset_id.clone(),
            });
        }
        by_id.insert(rec.asset_id.as_str(), rec);
    }

    let mut totals = [0_u32; 4];
    let mut placeholders = [0_u32; 4];
    let mut covered = [0_u32; 4];
    let mut digest_buf = String::from("COMMERCIAL-PARITY-V1|");
    let gate_book = SPOILER_BOOK_5A_INDEX.saturating_sub(1);

    for rec in by_id.values() {
        let idx = match rec.asset_class {
            ParityAssetClass::Art2D => 0,
            ParityAssetClass::Model3D => 1,
            ParityAssetClass::MusicStem => 2,
            ParityAssetClass::VoiceCast => 3,
        };
        totals[idx] = totals[idx].saturating_add(1);

        if rec.non_commercial_only {
            return Err(CommercialParityError::NonCommercialOnlyRemaining {
                asset_id: rec.asset_id.clone(),
            });
        }

        if rec.is_placeholder {
            placeholders[idx] = placeholders[idx].saturating_add(1);
            let Some(prompt) = rec.replacement_prompt.as_deref() else {
                return Err(CommercialParityError::MissingReplacementPrompt {
                    asset_id: rec.asset_id.clone(),
                    asset_class: rec.asset_class,
                });
            };
            if let Err(reason) = validate_printable_ascii_prompt(prompt) {
                return Err(CommercialParityError::InvalidReplacementPrompt {
                    asset_id: rec.asset_id.clone(),
                    reason,
                });
            }
            if contains_gated_spoiler(prompt, gate_book) {
                return Err(CommercialParityError::SpoilerViolation {
                    asset_id: rec.asset_id.clone(),
                });
            }
            let lint_hits = lint_text_clean_room(&rec.asset_id, prompt);
            if !lint_hits.is_empty() {
                return Err(CommercialParityError::CleanRoomViolation {
                    asset_id: rec.asset_id.clone(),
                    count: lint_hits.len(),
                });
            }
            covered[idx] = covered[idx].saturating_add(1);
            let _ = write!(
                digest_buf,
                "{}:{}:P:len={}:{prompt}|",
                rec.asset_id,
                rec.asset_class.as_str(),
                prompt.len(),
            );
        } else {
            let _ = write!(
                digest_buf,
                "{}:{}:F|",
                rec.asset_id,
                rec.asset_class.as_str()
            );
        }
    }

    let by_class = [0usize, 1, 2, 3].map(|i| ClassParitySummary {
        asset_class: ParityAssetClass::ALL[i],
        total_assets: totals[i],
        placeholder_assets: placeholders[i],
        covered_placeholders: covered[i],
        missing_placeholders: placeholders[i].saturating_sub(covered[i]),
        coverage_bps: compute_coverage_bps_pure(covered[i], placeholders[i]),
    });

    let total_assets: u32 = totals.iter().copied().fold(0_u32, u32::saturating_add);
    let total_placeholders: u32 = placeholders
        .iter()
        .copied()
        .fold(0_u32, u32::saturating_add);
    let covered_placeholders: u32 = covered.iter().copied().fold(0_u32, u32::saturating_add);
    let missing = total_placeholders.saturating_sub(covered_placeholders);
    let overall_coverage_bps = compute_coverage_bps_pure(covered_placeholders, total_placeholders);
    let commercial_release_ready =
        is_commercial_parity_ready_pure(covered_placeholders, total_placeholders, missing);

    let _ = write!(
        digest_buf,
        "sum={total_assets}:{total_placeholders}:{covered_placeholders}:{overall_coverage_bps}"
    );
    let digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    Ok(CommercialParityAuditReport {
        total_assets,
        total_placeholders,
        covered_placeholders,
        overall_coverage_bps,
        commercial_release_ready,
        by_class,
        digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// integer coverage BPS always stays in `0..=10_000` with exact endpoints.
    #[kani::proof]
    fn proof_coverage_bps_bounded_and_exact_endpoints() {
        let covered: u32 = kani::any();
        let total: u32 = kani::any();
        let bps = compute_coverage_bps_pure(covered, total);
        assert!(bps <= PARITY_COVERAGE_FULL_BPS);
        if total == 0 {
            assert!(bps == PARITY_COVERAGE_FULL_BPS);
        } else if covered == 0 {
            assert!(bps == 0);
        } else if covered >= total {
            assert!(bps == PARITY_COVERAGE_FULL_BPS);
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// Commercial parity readiness fails closed whenever any prompt is missing
    /// or covered placeholders fall short of total placeholders.
    #[kani::proof]
    fn proof_commercial_parity_gate_fails_closed() {
        let covered: u32 = kani::any();
        let total: u32 = kani::any();
        let missing_prompts: u32 = kani::any();
        let ready = is_commercial_parity_ready_pure(covered, total, missing_prompts);
        if missing_prompts > 0 || covered < total {
            assert!(!ready);
        } else {
            assert!(ready);
        }
    }
}
