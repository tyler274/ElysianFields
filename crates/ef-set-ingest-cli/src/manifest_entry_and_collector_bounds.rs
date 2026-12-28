//! Bounded set-ingest manifest entry caps, collector-number range validation
//! (`1..=collector_total`), and duplicate-free ingestion accounting
//! (`accepted + rejected + skipped == total`).
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Hard ceiling for manifest entry count in a single set-ingestion batch.
pub const MAX_MANIFEST_ENTRIES_CAP: u32 = 10_000;

/// Default manifest entry cap for single-set ingestion runs.
pub const DEFAULT_MANIFEST_ENTRIES_CAP: u32 = 1_024;

/// Hard ceiling for a single set's collector total.
pub const MAX_SET_COLLECTOR_TOTAL: u32 = 2_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const SET_INGEST_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by set-ingest manifest and collector bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetIngestBoundsError {
    #[error("manifest entry cap must be at least 1")]
    ZeroEntryCap,
    #[error("manifest entry cap {cap} exceeds maximum {max}")]
    EntryCapTooLarge { cap: u32, max: u32 },
    #[error("collector total must be at least 1")]
    ZeroCollectorTotal,
    #[error("collector total {total} exceeds maximum {max}")]
    CollectorTotalTooLarge { total: u32, max: u32 },
    #[error("collector number {number} out of bounds for 1..={total}")]
    CollectorNumberOutOfRange { number: u32, total: u32 },
}

/// Clamps a requested manifest entry cap strictly inside `0..=max_cap`.
#[must_use]
pub const fn clamp_manifest_entry_cap_pure(requested: u32, max_cap: u32) -> u32 {
    if requested <= max_cap {
        requested
    } else {
        max_cap
    }
}

/// Validates that `collector_number` lies strictly inside `1..=collector_total`
/// with `collector_total` bounded by `MAX_SET_COLLECTOR_TOTAL`.
pub const fn validate_collector_number_pure(
    collector_number: u32,
    collector_total: u32,
) -> Result<(), SetIngestBoundsError> {
    if collector_total == 0 {
        return Err(SetIngestBoundsError::ZeroCollectorTotal);
    }
    if collector_total > MAX_SET_COLLECTOR_TOTAL {
        return Err(SetIngestBoundsError::CollectorTotalTooLarge {
            total: collector_total,
            max: MAX_SET_COLLECTOR_TOTAL,
        });
    }
    if collector_number == 0 || collector_number > collector_total {
        return Err(SetIngestBoundsError::CollectorNumberOutOfRange {
            number: collector_number,
            total: collector_total,
        });
    }
    Ok(())
}

/// Verifies exact ingestion accounting with overflow-checked `u64` arithmetic
/// (`accepted + rejected + skipped == total`).
#[must_use]
pub const fn check_ingest_accounting_pure(
    accepted: u64,
    rejected: u64,
    skipped: u64,
    total: u64,
) -> bool {
    let partial = match accepted.checked_add(rejected) {
        Some(sum) => sum,
        None => return false,
    };
    match partial.checked_add(skipped) {
        Some(sum) => sum == total,
        None => false,
    }
}

/// Single candidate manifest entry for bounded set ingestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestManifestEntry {
    pub collector_number: u32,
    pub card_id: String,
}

/// Conservation-verified outcome of processing a candidate manifest batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestManifestSummary {
    pub total_entries: u64,
    pub accepted: u64,
    pub rejected: u64,
    pub skipped_duplicates: u64,
    pub accounting_verified: bool,
}

/// Validates and accounts for `entries` against `collector_total` and `max_entries`,
/// deduplicating both `card_id` and `collector_number` via `BTreeSet`.
pub fn ingest_manifest_entries_bounded(
    entries: &[IngestManifestEntry],
    collector_total: u32,
    max_entries: u32,
) -> Result<IngestManifestSummary, SetIngestBoundsError> {
    if max_entries == 0 {
        return Err(SetIngestBoundsError::ZeroEntryCap);
    }
    if max_entries > MAX_MANIFEST_ENTRIES_CAP {
        return Err(SetIngestBoundsError::EntryCapTooLarge {
            cap: max_entries,
            max: MAX_MANIFEST_ENTRIES_CAP,
        });
    }
    if collector_total == 0 {
        return Err(SetIngestBoundsError::ZeroCollectorTotal);
    }
    if collector_total > MAX_SET_COLLECTOR_TOTAL {
        return Err(SetIngestBoundsError::CollectorTotalTooLarge {
            total: collector_total,
            max: MAX_SET_COLLECTOR_TOTAL,
        });
    }

    let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
    let mut seen_numbers: BTreeSet<u32> = BTreeSet::new();
    let mut accepted: u64 = 0;
    let mut rejected: u64 = 0;
    let mut skipped_duplicates: u64 = 0;
    let cap_u64 = u64::from(max_entries);

    for entry in entries {
        if entry.card_id.trim().is_empty()
            || validate_collector_number_pure(entry.collector_number, collector_total).is_err()
        {
            rejected = rejected.saturating_add(1);
            continue;
        }
        if seen_ids.contains(entry.card_id.as_str())
            || seen_numbers.contains(&entry.collector_number)
        {
            skipped_duplicates = skipped_duplicates.saturating_add(1);
            continue;
        }
        if accepted >= cap_u64 {
            rejected = rejected.saturating_add(1);
            continue;
        }
        let _ = seen_ids.insert(entry.card_id.as_str());
        let _ = seen_numbers.insert(entry.collector_number);
        accepted = accepted.saturating_add(1);
    }

    let total_entries = entries.len() as u64;
    let accounting_verified =
        check_ingest_accounting_pure(accepted, rejected, skipped_duplicates, total_entries);

    Ok(IngestManifestSummary {
        total_entries,
        accepted,
        rejected,
        skipped_duplicates,
        accounting_verified,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that manifest cap clamping stays within `max_cap` and
    /// collector-number validation strictly enforces `1..=collector_total <= MAX_SET_COLLECTOR_TOTAL`.
    #[kani::proof]
    fn proof_manifest_cap_and_collector_number_bounds() {
        let requested: u32 = kani::any();
        let max_cap: u32 = kani::any();
        let clamped = clamp_manifest_entry_cap_pure(requested, max_cap);
        assert!(clamped <= max_cap);
        assert!(clamped <= requested);

        let number: u32 = kani::any();
        let total: u32 = kani::any();
        let valid = validate_collector_number_pure(number, total).is_ok();
        let expected =
            total >= 1 && total <= MAX_SET_COLLECTOR_TOTAL && number >= 1 && number <= total;
        assert!(valid == expected);
    }

    /// Proves unconditionally that `check_ingest_accounting_pure` accepts if and only if
    /// `accepted + rejected + skipped == total` with zero `u64` overflow.
    #[kani::proof]
    fn proof_ingest_accounting_conservation_exact() {
        let accepted: u64 = kani::any();
        let rejected: u64 = kani::any();
        let skipped: u64 = kani::any();
        let total: u64 = kani::any();

        let ok = check_ingest_accounting_pure(accepted, rejected, skipped, total);
        let expected = accepted
            .checked_add(rejected)
            .and_then(|s| s.checked_add(skipped))
            == Some(total);
        assert!(ok == expected);
    }
}
